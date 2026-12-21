use serde::{Deserialize, Serialize};
use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS};
use winreg::RegKey;

use super::paths;

const INTERNET_SETTINGS: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

const BYPASS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProxyBackup {
    pub enable: Option<u32>,
    pub server: Option<String>,
    pub bypass: Option<String>,
    pub applied: bool,
}

fn open_key() -> Result<RegKey, String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(INTERNET_SETTINGS, KEY_ALL_ACCESS)
        .map_err(|e| format!("打开系统代理注册表失败：{e}"))
}

/// 通知 WinINet 设置已变更，让资源管理器/Chromium 立即感知
fn notify_change() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Networking::WinInet::{
            InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
        };
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_SETTINGS_CHANGED as u32,
            std::ptr::null(),
            0,
        );
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_REFRESH as u32,
            std::ptr::null(),
            0,
        );
    }
}

/// 备份当前系统代理状态（仅在第一次开启时备份）
pub fn capture_backup() -> ProxyBackup {
    if let Ok(text) = std::fs::read_to_string(paths::proxy_backup_file()) {
        if let Ok(saved) = serde_json::from_str::<ProxyBackup>(&text) {
            if saved.applied {
                return saved;
            }
        }
    }
    let key = match open_key() {
        Ok(k) => k,
        Err(_) => return ProxyBackup::default(),
    };
    let backup = ProxyBackup {
        enable: key.get_value("ProxyEnable").ok(),
        server: key.get_value("ProxyServer").ok(),
        bypass: key.get_value("ProxyOverride").ok(),
        applied: false,
    };
    if let Ok(text) = serde_json::to_string_pretty(&backup) {
        let _ = std::fs::write(paths::proxy_backup_file(), text);
    }
    backup
}

/// 开启系统代理
pub fn enable(port: u16) -> Result<(), String> {
    let backup = capture_backup();
    let key = open_key()?;
    key.set_value("ProxyEnable", &1u32)
        .map_err(|e| format!("设置 ProxyEnable 失败：{e}"))?;
    key.set_value("ProxyServer", &format!("127.0.0.1:{port}"))
        .map_err(|e| format!("设置 ProxyServer 失败：{e}"))?;
    key.set_value("ProxyOverride", &BYPASS.to_string())
        .map_err(|e| format!("设置 ProxyOverride 失败：{e}"))?;
    notify_change();

    let mut saved = backup;
    saved.applied = true;
    if let Ok(text) = serde_json::to_string_pretty(&saved) {
        let _ = std::fs::write(paths::proxy_backup_file(), text);
    }
    Ok(())
}

/// 还原系统代理
pub fn restore(backup: &ProxyBackup) {
    if let Ok(key) = open_key() {
        let enable = backup.enable.unwrap_or(0);
        let _ = key.set_value("ProxyEnable", &enable);
        if let Some(server) = &backup.server {
            let _ = key.set_value("ProxyServer", server);
        }
        if let Some(bypass) = &backup.bypass {
            let _ = key.set_value("ProxyOverride", bypass);
        }
        notify_change();
    }
    if let Ok(mut saved) = serde_json::from_str::<ProxyBackup>(
        &std::fs::read_to_string(paths::proxy_backup_file()).unwrap_or_default(),
    ) {
        saved.applied = false;
        if let Ok(text) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::write(paths::proxy_backup_file(), text);
        }
    }
}

/// 关闭系统代理（还原到 Klash 接管前的状态）
pub fn disable() {
    let backup = std::fs::read_to_string(paths::proxy_backup_file())
        .ok()
        .and_then(|t| serde_json::from_str::<ProxyBackup>(&t).ok())
        .unwrap_or_default();
    restore(&backup);
}

/// 当前系统代理是否指向 Klash
pub fn current_status() -> (bool, String) {
    if let Ok(key) = open_key() {
        let enable: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let server: String = key.get_value("ProxyServer").unwrap_or_default();
        return (enable == 1, server);
    }
    (false, String::new())
}

/// 上次异常退出会留下指向 Klash 端口的系统代理（此时内核并未运行，等于断网），
/// 启动时若检测到这种残留就直接还原。
pub fn cleanup_stale() {
    let backup_text = match std::fs::read_to_string(paths::proxy_backup_file()) {
        Ok(t) => t,
        Err(_) => return,
    };
    let backup: ProxyBackup = match serde_json::from_str(&backup_text) {
        Ok(b) => b,
        Err(_) => return,
    };
    if !backup.applied {
        return;
    }
    let (enabled, server) = current_status();
    if enabled && server.contains("127.0.0.1:") {
        restore(&backup);
    }
}
