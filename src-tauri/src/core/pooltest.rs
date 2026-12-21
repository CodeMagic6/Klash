use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};

use super::config;
use super::controller::Controller;
use super::engine;
use super::net;
use super::paths;
use super::probe;
use super::profile;
use super::settings::Settings;

/// 单个池的测速结果
pub struct Outcome {
    pub index: u8,
    pub label: String,
    pub result: Result<u64, String>,
}

/// 临时内核实例：Drop 时一定杀掉进程并清理临时目录（含提前 return / panic）
struct TempInstance {
    child: Option<Child>,
    dir: PathBuf,
}

impl Drop for TempInstance {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            engine::kill(&mut child);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn copy_assets(dir: &Path) {
    let core = paths::core_dir();
    for name in ["Country.mmdb", "GeoSite.dat"] {
        let src = core.join(name);
        if src.exists() {
            let _ = std::fs::copy(&src, dir.join(name));
        }
    }
}

/// 用独立的内核实例测一个池：不碰正在运行的主内核，也不改系统代理，
/// 所以多个池可以真正并发测。
pub async fn test_pool(index: u8, label: &str, base_settings: &Settings) -> Outcome {
    let result = run_pool(index, base_settings).await;
    Outcome {
        index,
        label: label.to_string(),
        result,
    }
}

async fn run_pool(index: u8, base: &Settings) -> Result<u64, String> {
    let profile = paths::profiles_dir().join(format!("cloud-ip{index}.yaml"));
    if !profile.exists() {
        profile::cloud_update(index).await?;
    }
    if !profile.exists() {
        return Err("本地没有该池配置".into());
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dir = paths::work_dir().join(format!("probe-{index}-{stamp}"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建测速目录失败：{e}"))?;
    let mut guard = TempInstance {
        child: None,
        dir: dir.clone(),
    };
    copy_assets(&dir);

    // 每个池用一段独立端口，避免并发抢端口
    let base_port = 20000u16.saturating_add(index as u16 * 20);
    let mixed = net::find_free_port(base_port, 10).ok_or("测速端口被占用")?;
    let ctl = net::find_free_port(mixed + 1, 10).ok_or("测速端口被占用")?;

    let mut settings = base.clone();
    settings.mixed_port = mixed;
    settings.controller_port = ctl;

    let text = config::build(&settings, &profile, false)?;
    let cfg = dir.join("config.yaml");
    std::fs::write(&cfg, text).map_err(|e| format!("写测速配置失败：{e}"))?;

    // 测速实例的日志单独收集，不灌进主界面日志
    let log: engine::LogBuf = Arc::new(Mutex::new(VecDeque::new()));
    let child = engine::spawn(&paths::core_exe(), &dir, &cfg, log)?;
    guard.child = Some(child);

    let ctl_client = Controller::from_settings(&settings);
    ctl_client
        .wait_ready(12_000)
        .await
        .map_err(|e| format!("实例启动失败：{e}"))?;

    // 控制器就绪时内核的分组/DNS 可能还没完全加载好，直接探会拿到 502，
    // 所以稍等再探，失败重试几次。
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    let mut last_err = String::from("探针未执行");
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        }
        match probe::through_proxy(mixed, &base.probe_url, 6000).await {
            Ok(delay) => return Ok(delay),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}
