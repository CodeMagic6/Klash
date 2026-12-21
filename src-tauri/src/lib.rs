mod core;
mod state;

use serde::Serialize;
use std::sync::MutexGuard;
use tauri::Manager;
use tauri::State;

use core::config;
use core::controller::Controller;
use core::engine;
use core::paths;
use core::probe::{self, CachedProbe};
use core::profile::{self, ProfileItem};
use core::settings::Settings;
use core::sources::Sources;
use core::sysproxy;
use core::traffic::{self, Traffic};
use core::tun;
use state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PathsDto {
    root: String,
    core: String,
    profiles: String,
    work: String,
}

/// 单个 IP 池的展示状态
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PoolStatus {
    index: u8,
    label: String,
    enabled: bool,
    /// 当前正在使用的池
    active: bool,
    tested: bool,
    healthy: bool,
    delay: u64,
    checked_at: u64,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    running: bool,
    /// stopped | proxy | tun
    mode: String,
    elevated: bool,
    core_found: bool,
    core_version: String,
    sysproxy_enabled: bool,
    sysproxy_server: String,
    profile: String,
    profiles: Vec<ProfileItem>,
    uptime: u64,
    settings: Settings,
    paths: PathsDto,
    log_tail: Vec<String>,
    app_version: String,
    /// 当前使用的 IP 池编号（cloud-ipN 时才有）
    current_pool: Option<u8>,
    pools: Vec<PoolStatus>,
    sources: Sources,
}

fn lock<T>(m: &std::sync::Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn log_tail(state: &AppState, n: usize) -> Vec<String> {
    let guard = lock(&state.log);
    guard
        .iter()
        .rev()
        .take(n)
        .rev()
        .cloned()
        .collect::<Vec<String>>()
}

/// 记录 Klash 自身的操作日志，便于排查启动流程卡在哪一步
fn app_log(state: &AppState, msg: &str) {
    let mut guard = lock(&state.log);
    guard.push_back(format!("[klash] {msg}"));
    while guard.len() > 600 {
        guard.pop_front();
    }
}

fn engine_running(state: &AppState) -> bool {
    let mut guard = lock(&state.engine);
    if let Some(child) = guard.as_mut() {
        if engine::is_running(child) {
            return true;
        }
        *guard = None;
    }
    false
}

async fn build_snapshot(state: &AppState) -> Snapshot {
    let settings = Settings::load();
    let running = engine_running(state);
    let mode = lock(&state.mode).clone();
    let core_found = paths::core_exe().exists();

    let mut core_version = String::new();
    if running {
        let ctl = Controller::from_settings(&settings);
        if let Ok(v) = ctl.version().await {
            core_version = v;
        }
    }

    let (sys_enabled, sys_server) = sysproxy::current_status();
    let uptime = lock(&state.started)
        .map(|t| t.elapsed().as_secs())
        .unwrap_or(0);
    let sources = Sources::load();
    let current_pool = current_pool_index(&settings);

    Snapshot {
        running,
        mode,
        elevated: tun::is_elevated(),
        core_found,
        core_version,
        sysproxy_enabled: sys_enabled,
        sysproxy_server: sys_server,
        profile: settings.current_profile.clone(),
        profiles: profile::list(),
        uptime,
        settings: settings.clone(),
        paths: PathsDto {
            root: paths::app_root().display().to_string(),
            core: paths::core_dir().display().to_string(),
            profiles: paths::profiles_dir().display().to_string(),
            work: paths::work_dir().display().to_string(),
        },
        log_tail: log_tail(state, 80),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        current_pool,
        pools: {
            let cache = lock(&state.pools);
            sources
                .pools
                .iter()
                .map(|p| {
                    let c = cache.get(&p.index).cloned().unwrap_or_default();
                    PoolStatus {
                        index: p.index,
                        label: p.label.clone(),
                        enabled: p.enabled,
                        active: current_pool == Some(p.index),
                        tested: c.tested,
                        healthy: c.healthy,
                        delay: c.delay,
                        checked_at: c.checked_at,
                        message: c.message,
                    }
                })
                .collect()
        },
        sources,
    }
}

fn current_pool_index(settings: &Settings) -> Option<u8> {
    settings
        .current_profile
        .strip_prefix("cloud-ip")
        .and_then(|s| s.parse::<u8>().ok())
}

fn record_probe(state: &AppState, index: u8, result: &Result<u64, String>) {
    let now = probe::unix_now();
    let probe = match result {
        Ok(delay) => CachedProbe {
            tested: true,
            healthy: true,
            delay: *delay,
            checked_at: now,
            message: String::new(),
        },
        Err(e) => CachedProbe {
            tested: true,
            healthy: false,
            delay: 0,
            checked_at: now,
            message: e.clone(),
        },
    };
    lock(&state.pools).insert(index, probe);
}

/// 经混合端口打一次探针，结果记入当前池；失败时累加连续失败计数
async fn probe_now(state: &AppState, settings: &Settings) -> Result<u64, String> {
    if !engine_running(state) {
        return Err("内核未运行，无法探测".into());
    }
    *lock(&state.last_probe) = Some(std::time::Instant::now());
    let result = probe::through_proxy(settings.mixed_port, &settings.probe_url, 6000).await;
    if let Some(index) = current_pool_index(settings) {
        record_probe(state, index, &result);
    }
    match &result {
        Ok(delay) => {
            *lock(&state.fail_streak) = 0;
            app_log(state, &format!("IP 池探测正常：{delay}ms"));
            Ok(*delay)
        }
        Err(e) => {
            let streak = {
                let mut g = lock(&state.fail_streak);
                *g += 1;
                *g
            };
            app_log(
                state,
                &format!("IP 池探测失败（{streak}/{}）：{e}", settings.fail_threshold.max(1)),
            );
            Err(e.clone())
        }
    }
}

/// 换池：跳过当前池，按源列表顺序下载 → 校验 → 热重启 → 复测。
/// 全部失败则回滚到原配置。
async fn failover(handle: &tauri::AppHandle, reason: &str) -> Result<u8, String> {
    let state = handle.state::<AppState>();
    if !engine_running(&state) {
        return Err("内核未运行，无法换池".into());
    }
    let settings = Settings::load();
    let original = settings.current_profile.clone();
    let current = current_pool_index(&settings);
    let sources = Sources::load();
    let order: Vec<u8> = sources.enabled_pools().iter().map(|p| p.index).collect();
    if order.len() < 2 {
        return Err("启用的 IP 池不足 2 个，无法切换".into());
    }
    let start = current
        .and_then(|c| order.iter().position(|&x| x == c))
        .map(|p| p + 1)
        .unwrap_or(0);
    let mode = lock(&state.mode).clone();

    for step in 0..order.len() {
        let index = order[(start + step) % order.len()];
        if current == Some(index) {
            continue;
        }
        let label = sources
            .pool(index)
            .map(|p| p.label.clone())
            .unwrap_or_else(|| format!("IP{index}"));
        app_log(&state, &format!("自动换池：尝试 {label}（{reason}）"));
        if let Err(e) = profile::cloud_update(index).await {
            app_log(&state, &format!("{label} 下载失败：{e}"));
            continue;
        }
        let mut s = Settings::load();
        s.current_profile = format!("cloud-ip{index}");
        s.save();
        stop_inner(&state).await;
        if let Err(e) = start_inner(&state, &mode).await {
            app_log(&state, &format!("{label} 启动失败：{e}"));
            continue;
        }
        let settings = Settings::load();
        let result = probe::through_proxy(settings.mixed_port, &settings.probe_url, 6000).await;
        record_probe(&state, index, &result);
        *lock(&state.last_probe) = Some(std::time::Instant::now());
        match result {
            Ok(delay) => {
                *lock(&state.fail_streak) = 0;
                app_log(&state, &format!("已切换到 {label}，复测正常：{delay}ms"));
                return Ok(index);
            }
            Err(e) => {
                app_log(&state, &format!("{label} 复测失败：{e}"));
            }
        }
    }

    // 全部失败：回滚到原配置
    app_log(&state, "所有启用的 IP 池均不可用，回滚到原配置");
    let mut s = Settings::load();
    s.current_profile = original;
    s.save();
    stop_inner(&state).await;
    let _ = start_inner(&state, &mode).await;
    Err("所有 IP 池均不可用，已回滚到原配置".into())
}

/// 一键测速：为每个池起一个临时内核实例**并发**测延迟（不影响正在用的连接），
/// 测完按设置决定是否切到延迟最低的池。返回一句人话总结，供前端直接 toast。
async fn run_test_all_pools(handle: &tauri::AppHandle) -> Result<String, String> {
    let state = handle.state::<AppState>();
    {
        let mut testing = lock(&state.testing);
        if *testing {
            return Err("正在测速中，请稍候".into());
        }
        *testing = true;
    }
    let result = test_all_pools_inner(&state).await;
    *lock(&state.testing) = false;
    result
}

async fn test_all_pools_inner(state: &AppState) -> Result<String, String> {
    let settings = Settings::load();
    let sources = Sources::load();
    let pools = sources.enabled_pools();
    if pools.is_empty() {
        return Err("没有启用的 IP 池，请到「配置 → IP 源与镜像」中启用".into());
    }

    app_log(
        state,
        &format!("开始并发测速 {} 个 IP 池（每池独立内核实例）", pools.len()),
    );

    // 并发：每个池一个任务，各自起临时内核、各自测，互不等待
    let mut tasks = Vec::new();
    for pool in pools.iter().cloned() {
        let s = settings.clone();
        tasks.push(tokio::spawn(async move {
            core::pooltest::test_pool(pool.index, &pool.label, &s).await
        }));
    }
    let mut results: Vec<core::pooltest::Outcome> = Vec::new();
    for task in tasks {
        if let Ok(outcome) = task.await {
            results.push(outcome);
        }
    }
    results.sort_by_key(|o| o.index);

    let mut ok_count = 0usize;
    let mut best: Option<(u8, String, u64)> = None;
    for outcome in &results {
        record_probe(state, outcome.index, &outcome.result);
        match &outcome.result {
            Ok(delay) => {
                ok_count += 1;
                app_log(state, &format!("{} 延迟 {delay}ms", outcome.label));
                if best.as_ref().map(|(_, _, b)| *delay < *b).unwrap_or(true) {
                    best = Some((outcome.index, outcome.label.clone(), *delay));
                }
            }
            Err(e) => app_log(state, &format!("{} 测速失败：{e}", outcome.label)),
        }
    }

    // 自动换池开启时，直接选延迟最低的可用池
    let mut switched = false;
    if settings.auto_failover {
        if let Some((index, label, delay)) = best.clone() {
            let current = current_pool_index(&Settings::load());
            if current != Some(index) {
                let mut s = Settings::load();
                s.current_profile = format!("cloud-ip{index}");
                s.save();
                let mode = lock(&state.mode).clone();
                if mode != "stopped" && engine_running(state) {
                    stop_inner(state).await;
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                    start_inner(state, &mode).await?;
                }
                switched = true;
                app_log(
                    state,
                    &format!("按最低延迟切换到 {label}（{delay}ms）"),
                );
            }
        }
    }
    *lock(&state.last_probe) = Some(std::time::Instant::now());
    *lock(&state.fail_streak) = 0;

    let summary = match best {
        Some((_, label, delay)) => {
            if !settings.auto_failover {
                format!(
                    "已并发测完 {} 个池，{} 个可通，最快：{label} {delay}ms（自动换池关闭，未切换）",
                    results.len(),
                    ok_count
                )
            } else if switched {
                format!(
                    "已并发测完 {} 个池，{} 个可通，已切到最低延迟的 {label}（{delay}ms）",
                    results.len(),
                    ok_count
                )
            } else {
                format!(
                    "已并发测完 {} 个池，{} 个可通，最低延迟就是当前池 {label}（{delay}ms）",
                    results.len(),
                    ok_count
                )
            }
        }
        None => format!("已并发测完 {} 个池，全部不通", results.len()),
    };
    app_log(state, &summary);
    Ok(summary)
}

/// 后台巡检：按间隔探测当前池，连续失败达到阈值后自动换池
fn spawn_watchdog(handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let settings = Settings::load();
            let state = handle.state::<AppState>();
            if !settings.auto_failover || !engine_running(&state) || *lock(&state.testing) {
                *lock(&state.fail_streak) = 0;
                continue;
            }
            let interval = settings.probe_interval.clamp(15, 3600);
            let due = lock(&state.last_probe)
                .map(|t| t.elapsed().as_secs() >= interval)
                .unwrap_or(true);
            if !due {
                continue;
            }
            if probe_now(&state, &settings).await.is_err() {
                let streak = *lock(&state.fail_streak);
                if streak >= settings.fail_threshold.max(1) {
                    *lock(&state.fail_streak) = 0;
                    app_log(&state, "连续探测失败，触发自动换池");
                    if let Err(e) = failover(&handle, "连续探测失败").await {
                        app_log(&state, &format!("自动换池未成功：{e}"));
                    }
                }
            }
        }
    });
}

/// 启动内核（内部实现，命令与配置切换共用）
async fn start_inner(state: &AppState, mode: &str) -> Result<(), String> {
    if engine_running(state) {
        return Err("内核已在运行，请先停止".into());
    }
    let mut settings = Settings::load();
    settings.validate()?;
    let tun_mode = mode == "tun";
    if tun_mode {
        // 校验 wintun.dll + 管理员权限（未提权时返回 NEED_ELEVATION）
        tun::preflight()?;
    }

    // 端口占用检查：混合端口冲突直接报错，控制器端口冲突则自动避让
    if core::net::port_in_use(settings.mixed_port) {
        return Err(format!(
            "混合端口 {} 已被其他程序占用，请到「设置」更换端口",
            settings.mixed_port
        ));
    }
    if core::net::port_in_use(settings.controller_port) {
        match core::net::find_free_port(settings.controller_port + 1, 30) {
            Some(free) => {
                settings.controller_port = free;
                settings.save();
            }
            None => return Err("找不到可用的控制器端口，请到「设置」中手动指定".into()),
        }
    }

    config::sync_core_assets()?;
    app_log(state, &format!("生成工作配置（TUN={tun_mode}）"));
    let cfg_path = config::write_work_config(&settings, tun_mode)?;

    let child = engine::spawn(
        &paths::core_exe(),
        &paths::work_dir(),
        &cfg_path,
        state.log.clone(),
    )?;
    *lock(&state.engine) = Some(child);
    app_log(state, "内核进程已创建，等待控制器就绪");

    let ctl = Controller::from_settings(&settings);
    if let Err(e) = ctl.wait_ready(15_000).await {
        let tail = log_tail(state, 15);
        if let Some(mut child) = lock(&state.engine).take() {
            engine::kill(&mut child);
        }
        app_log(state, &format!("内核启动失败：{e}"));
        return Err(format!(
            "内核启动失败：{e}\n--- 内核日志 ---\n{}",
            tail.join("\n")
        ));
    }
    app_log(state, &format!("控制器就绪：{}", ctl.base));

    if tun_mode {
        app_log(state, "等待 TUN 虚拟网卡创建...");
        if !tun::wait_adapter(20_000).await {
            let tail = log_tail(state, 12);
            if let Some(mut child) = lock(&state.engine).take() {
                engine::kill(&mut child);
            }
            app_log(state, "TUN 虚拟网卡创建失败");
            return Err(format!(
                "TUN 虚拟网卡未能创建：可能是上一次异常退出残留了 wintun 网卡，\n请重启网络适配器或重启电脑后再试。\n--- 内核日志 ---\n{}",
                tail.join("\n")
            ));
        }
        sysproxy::disable();
        app_log(state, "TUN 模式：虚拟网卡已就绪，系统代理已关闭");
    } else {
        app_log(state, &format!("正在写入系统代理 127.0.0.1:{}", settings.mixed_port));
        sysproxy::enable(settings.mixed_port)?;
        app_log(state, "系统代理已生效");
    }

    *lock(&state.mode) = mode.to_string();
    *lock(&state.started) = Some(std::time::Instant::now());
    app_log(state, &format!("内核已就绪，当前模式：{mode}"));

    let _ = ctl.set_mode(&settings.mode).await;

    Ok(())
}

async fn stop_inner(state: &AppState) {
    let was_tun = lock(&state.mode).clone() == "tun";
    if let Some(mut child) = lock(&state.engine).take() {
        engine::kill(&mut child);
    }
    sysproxy::disable();
    *lock(&state.mode) = "stopped".into();
    *lock(&state.started) = None;
    *lock(&state.last_probe) = None;
    *lock(&state.fail_streak) = 0;
    app_log(state, "已停止内核并还原系统代理");
    if was_tun {
        // 等虚拟网卡彻底释放，避免下次启动 TUN 时残留导致创建失败
        tun::wait_adapter_gone(6_000).await;
        app_log(state, "虚拟网卡已释放");
    }
}

#[tauri::command]
async fn get_snapshot(state: State<'_, AppState>) -> Result<Snapshot, String> {
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn start_engine(state: State<'_, AppState>, mode: String) -> Result<Snapshot, String> {
    start_inner(&state, &mode).await?;
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn stop_engine(state: State<'_, AppState>) -> Result<Snapshot, String> {
    stop_inner(&state).await;
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn set_clash_mode(state: State<'_, AppState>, mode: String) -> Result<Snapshot, String> {
    if !["rule", "global", "direct"].contains(&mode.as_str()) {
        return Err("未知模式".into());
    }
    let mut settings = Settings::load();
    settings.mode = mode.clone();
    settings.save();
    if engine_running(&state) {
        let ctl = Controller::from_settings(&settings);
        ctl.set_mode(&mode).await?;
    }
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn get_proxies(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let settings = Settings::load();
    if !engine_running(&state) {
        return Err("内核未运行".into());
    }
    Controller::from_settings(&settings).proxies().await
}

#[tauri::command]
async fn test_delay(
    state: State<'_, AppState>,
    name: String,
    url: Option<String>,
) -> Result<u64, String> {
    let settings = Settings::load();
    if !engine_running(&state) {
        return Err("内核未运行".into());
    }
    let target = url.unwrap_or_else(|| "http://www.gstatic.com/generate_204".to_string());
    Controller::from_settings(&settings)
        .delay(&name, &target, 5000)
        .await
}

#[tauri::command]
async fn select_proxy(
    state: State<'_, AppState>,
    group: String,
    name: String,
) -> Result<(), String> {
    let settings = Settings::load();
    if !engine_running(&state) {
        return Err("内核未运行".into());
    }
    Controller::from_settings(&settings).select(&group, &name).await
}

#[tauri::command]
async fn list_profiles() -> Result<Vec<ProfileItem>, String> {
    Ok(profile::list())
}

#[tauri::command]
async fn import_profile_url(url: String, name: Option<String>) -> Result<Vec<ProfileItem>, String> {
    profile::import_url(&url, name.as_deref()).await?;
    Ok(profile::list())
}

#[tauri::command]
async fn update_profile(name: String) -> Result<Vec<ProfileItem>, String> {
    let items = profile::list();
    let item = items
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| "配置不存在".to_string())?;
    let url = item
        .source
        .clone()
        .ok_or_else(|| "该配置不是订阅，无法自动更新".to_string())?;
    profile::import_url(&url, Some(&name)).await?;
    Ok(profile::list())
}

#[tauri::command]
async fn delete_profile(state: State<'_, AppState>, name: String) -> Result<Snapshot, String> {
    let settings = Settings::load();
    if settings.current_profile == name {
        return Err("正在使用该配置，请先切换到其他配置".into());
    }
    profile::delete(&name)?;
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn use_profile(state: State<'_, AppState>, name: String) -> Result<Snapshot, String> {
    if !core::settings::profile_exists(&name) {
        return Err("配置不存在".into());
    }
    let mut settings = Settings::load();
    settings.current_profile = name;
    settings.save();

    // 运行中则热重启内核以应用新配置
    let mode = lock(&state.mode).clone();
    if engine_running(&state) && mode != "stopped" {
        stop_inner(&state).await;
        start_inner(&state, &mode).await?;
    }
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn cloud_update(state: State<'_, AppState>, index: u8) -> Result<Snapshot, String> {
    profile::cloud_update(index).await?;
    let mut settings = Settings::load();
    settings.current_profile = format!("cloud-ip{index}");
    settings.save();

    // 运行中则热重启内核并立刻复测这个池
    let mode = lock(&state.mode).clone();
    if engine_running(&state) && mode != "stopped" {
        stop_inner(&state).await;
        start_inner(&state, &mode).await?;
        let settings = Settings::load();
        let _ = probe_now(&state, &settings).await;
    }
    Ok(build_snapshot(&state).await)
}

/// 手动探测当前 IP 池
#[tauri::command]
async fn probe_pool(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let settings = Settings::load();
    probe_now(&state, &settings).await?;
    Ok(build_snapshot(&state).await)
}

/// 立即换池（跳过当前池，逐个尝试）
#[tauri::command]
async fn auto_failover_now(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Snapshot, String> {
    failover(&app, "手动触发").await?;
    Ok(build_snapshot(&state).await)
}

/// 一键测速：逐个池切换并测延迟，结束后恢复原配置
#[tauri::command]
async fn test_all_pools(app: tauri::AppHandle) -> Result<String, String> {
    run_test_all_pools(&app).await
}

#[tauri::command]
async fn list_sources() -> Result<Sources, String> {
    Ok(Sources::load())
}

#[tauri::command]
async fn save_sources(state: State<'_, AppState>, mut sources: Sources) -> Result<Snapshot, String> {
    sources.normalize();
    if sources.pools.is_empty() {
        return Err("至少要保留一个 IP 池".into());
    }
    sources.save();
    app_log(
        &state,
        &format!(
            "源列表已更新：{} 个池 / {} 个镜像",
            sources.pools.len(),
            sources.mirrors.len()
        ),
    );
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<Snapshot, String> {
    settings.validate()?;
    settings.save();
    if engine_running(&state) {
        let ctl = Controller::from_settings(&settings);
        let _ = ctl.set_mode(&settings.mode).await;
    }
    Ok(build_snapshot(&state).await)
}

#[tauri::command]
async fn get_traffic(state: State<'_, AppState>) -> Result<Traffic, String> {
    let mut t = *lock(&state.traffic);
    let settings = Settings::load();
    if engine_running(&state) {
        let ctl = Controller::from_settings(&settings);
        if let Ok(count) = ctl.connections().await {
            t.connections = count;
            traffic::set_connections(&state.traffic, count);
        }
    }
    Ok(t)
}

#[tauri::command]
async fn clear_log(state: State<'_, AppState>) -> Result<(), String> {
    lock(&state.log).clear();
    Ok(())
}

#[tauri::command]
async fn relaunch_elevated(mode: Option<String>) -> Result<(), String> {
    let mut args = vec!["--elevated".to_string()];
    if mode.as_deref() == Some("tun") {
        // 提权重启后自动开启 TUN，避免用户还要再点一次
        args.push("--autotun".to_string());
    }
    tun::relaunch_elevated(&args)
}

#[tauri::command]
async fn open_browser_cmd() -> Result<(), String> {
    let settings = Settings::load();
    launch_browser(&settings)
}

#[tauri::command]
async fn open_url(url: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("当前平台不支持".into())
    }
}

/// 保留原版 ChromeGo 的浏览器启动方式：优先使用内置 Browser/chrome.exe
fn launch_browser(settings: &Settings) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let proxy_arg = format!("--proxy-server=127.0.0.1:{}", settings.mixed_port);
        let user_data = format!(
            "--user-data-dir={}",
            paths::app_root().join("chrome-user-data").display()
        );
        let bundled = paths::browser_dir().join("chrome.exe");
        let mut cmd = if bundled.exists() {
            let mut c = std::process::Command::new(&bundled);
            c.arg(&user_data);
            c
        } else {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", "start", "chrome.exe", user_data.as_str()]);
            c
        };
        cmd.arg(proxy_arg);
        cmd.arg(&settings.browser_url);
        cmd.creation_flags(0x0800_0000);
        cmd.spawn().map_err(|e| format!("启动浏览器失败：{e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = settings;
        Err("当前平台不支持".into())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::new())
        .setup(|app| {
            let state = app.state::<AppState>();
            traffic::spawn(state.traffic.clone());
            let _ = config::sync_core_assets();
            // 上次异常退出（崩溃/被强杀）可能留下内核进程占着 7890，先按路径精确清理掉
            #[cfg(windows)]
            engine::kill_stale(&paths::core_exe());
            sysproxy::cleanup_stale();

            // IP 池巡检：探测失效时自动换池
            spawn_watchdog(app.handle().clone());

            // 由 UAC 提权重启时带 --autotun，直接拉起 TUN
            if std::env::args().any(|a| a == "--autotun") {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                    let state = handle.state::<AppState>();
                    if let Err(e) = start_inner(&state, "tun").await {
                        app_log(&state, &format!("自动开启 TUN 失败：{e}"));
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            start_engine,
            stop_engine,
            set_clash_mode,
            get_proxies,
            test_delay,
            select_proxy,
            list_profiles,
            import_profile_url,
            update_profile,
            delete_profile,
            use_profile,
            cloud_update,
            probe_pool,
            auto_failover_now,
            test_all_pools,
            list_sources,
            save_sources,
            save_settings,
            get_traffic,
            clear_log,
            relaunch_elevated,
            open_browser_cmd,
            open_url
        ])
        .build(tauri::generate_context!())
        .expect("Klash 启动失败")
        .run(|app_handle, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                let state = app_handle.state::<AppState>();
                tauri::async_runtime::block_on(stop_inner(&state));
            }
        });
}
