use serde::{Deserialize, Serialize};
use std::path::Path;

use super::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// 混合端口（HTTP/SOCKS 同端口），原版 ChromeGo 为 7890
    pub mixed_port: u16,
    /// mihomo 外部控制器端口
    pub controller_port: u16,
    /// 控制器密钥
    pub secret: String,
    /// 局域网共享
    pub allow_lan: bool,
    /// 启动时自动拉起浏览器（保留原版一键开浏览器行为）
    pub launch_browser: bool,
    /// 浏览器首页
    pub browser_url: String,
    /// TUN 协议栈：gvisor | system
    pub tun_stack: String,
    /// TUN MTU
    pub tun_mtu: u32,
    /// 当前使用的配置文件（不带扩展名）
    pub current_profile: String,
    /// 分流模式：rule | global | direct
    pub mode: String,
    /// 关闭窗口时是否最小化（预留）
    pub close_to_tray: bool,
    /// IP 池失效时自动换池
    pub auto_failover: bool,
    /// 探针地址（经混合端口请求，能通即视为池健康）
    pub probe_url: String,
    /// 巡检间隔（秒）
    pub probe_interval: u64,
    /// 连续失败多少次判定该池失效
    pub fail_threshold: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mixed_port: 7890,
            controller_port: 9090,
            secret: random_secret(),
            allow_lan: false,
            launch_browser: true,
            browser_url: "https://www.google.com".into(),
            tun_stack: "gvisor".into(),
            tun_mtu: 1500,
            current_profile: "default".into(),
            mode: "rule".into(),
            close_to_tray: false,
            auto_failover: true,
            probe_url: "http://www.gstatic.com/generate_204".into(),
            probe_interval: 60,
            fail_threshold: 3,
        }
    }
}

fn random_secret() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut x = nanos ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = String::with_capacity(16);
    for _ in 0..16 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push(char::from_digit((x % 16) as u32, 16).unwrap());
    }
    out
}

impl Settings {
    pub fn load() -> Self {
        let file = paths::settings_file();
        match std::fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str::<Settings>(&text).unwrap_or_default(),
            Err(_) => {
                let s = Settings::default();
                s.save();
                s
            }
        }
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(paths::settings_file(), text);
        }
    }

    /// 当前配置文件的绝对路径；找不到时回退到 default
    pub fn profile_path(&self) -> std::path::PathBuf {
        let dir = paths::profiles_dir();
        let primary = dir.join(format!("{}.yaml", self.current_profile));
        if primary.exists() {
            return primary;
        }
        let fallback = dir.join("default.yaml");
        if fallback.exists() {
            return fallback;
        }
        // 最后兜底：目录里任意一个 yaml
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("yaml") {
                    return p;
                }
            }
        }
        primary
    }

    pub fn controller_base(&self) -> String {
        format!("http://127.0.0.1:{}", self.controller_port)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.mixed_port < 1024 {
            return Err("混合端口需大于 1024".into());
        }
        if self.controller_port < 1024 || self.controller_port == self.mixed_port {
            return Err("控制器端口无效或与混合端口冲突".into());
        }
        Ok(())
    }
}

/// 判断某个配置文件是否存在
pub fn profile_exists(name: &str) -> bool {
    Path::new(&paths::profiles_dir().join(format!("{name}.yaml"))).exists()
}
