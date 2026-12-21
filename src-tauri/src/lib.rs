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
use core::profile::{self, ProfileItem};
use core::settings::Settings;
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
        settings,
        paths: PathsDto {
            root: paths::app_root().display().to_string(),
            core: paths::core_dir().display().to_string(),
            profiles: paths::profiles_dir().display().to_string(),
            work: paths::work_dir().display().to_string(),
        },
        log_tail: log_tail(state, 80),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// 启动内核（内部实现，命令与配置切换共用）
async fn start_inner(state: &AppState, mode: &str) -> Result<(), String> {
    if engine_running(state) {
        return Err("内核已在运行，请先停止".into());
    }
    let settings = Settings::load();
    settings.validate()?;
    let tun_mode = mode == "tun";
    if tun_mode {
        if !tun::is_elevated() {
            return Err("NEED_ELEVATION".into());
        }
        config::check_tun_ready()?;
    }
    config::sync_core_assets()?;
    let cfg_path = config::write_work_config(&settings, tun_mode)?;

    let child = engine::spawn(
        &paths::core_exe(),
        &paths::work_dir(),
        &cfg_path,
        state.log.clone(),
    )?;
    *lock(&state.engine) = Some(child);

    let ctl = Controller::from_settings(&settings);
    if let Err(e) = ctl.wait_ready(15_000).await {
        let tail = log_tail(state, 15);
        if let Some(mut child) = lock(&state.engine).take() {
            engine::kill(&mut child);
        }
        return Err(format!(
            "内核启动失败：{e}\n--- 内核日志 ---\n{}",
            tail.join("\n")
        ));
    }

    if tun_mode {
        sysproxy::disable();
    } else {
        sysproxy::enable(settings.mixed_port)?;
    }

    *lock(&state.mode) = mode.to_string();
    *lock(&state.started) = Some(std::time::Instant::now());

    let _ = ctl.set_mode(&settings.mode).await;

    if settings.launch_browser {
        let _ = launch_browser(&settings);
    }
    Ok(())
}

fn stop_inner(state: &AppState) {
    if let Some(mut child) = lock(&state.engine).take() {
        engine::kill(&mut child);
    }
    sysproxy::disable();
    *lock(&state.mode) = "stopped".into();
    *lock(&state.started) = None;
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
    stop_inner(&state);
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
        stop_inner(&state);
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
async fn relaunch_elevated() -> Result<(), String> {
    tun::relaunch_elevated(&["--elevated".to_string()])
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
            let settings = Settings::load();
            traffic::spawn(
                settings.controller_port,
                settings.secret.clone(),
                state.traffic.clone(),
            );
            let _ = config::sync_core_assets();
            sysproxy::cleanup_stale();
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
                stop_inner(&state);
            }
        });
}
