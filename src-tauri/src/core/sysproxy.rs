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

/// 用 WinINet 的「按连接」接口写入代理设置。
/// 只改 ProxyEnable/ProxyServer 两个注册表值，Windows 的「Internet 选项 → 连接 →
/// 局域网设置」以及一部分程序读的是 Connections\DefaultConnectionSettings 里的连接配置，
/// 所以必须再走一次 INTERNET_OPTION_PER_CONNECTION_OPTION 才算真正生效。
#[cfg(windows)]
fn apply_per_connection(enable: bool, server: &str, bypass: &str) {
    use windows_sys::Win32::Networking::WinInet::{
        InternetSetOptionW, INTERNET_OPTION_PER_CONNECTION_OPTION, INTERNET_PER_CONN_FLAGS,
        INTERNET_PER_CONN_OPTIONW, INTERNET_PER_CONN_OPTIONW_0, INTERNET_PER_CONN_OPTION_LISTW,
        INTERNET_PER_CONN_PROXY_BYPASS, INTERNET_PER_CONN_PROXY_SERVER, PROXY_TYPE_DIRECT,
        PROXY_TYPE_PROXY,
    };

    let mut server_w: Vec<u16> = server.encode_utf16().chain(std::iter::once(0)).collect();
    let mut bypass_w: Vec<u16> = bypass.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut options = [
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_FLAGS,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    dwValue: if enable {
                        PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY
                    } else {
                        PROXY_TYPE_DIRECT
                    },
                },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_PROXY_SERVER,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: server_w.as_mut_ptr(),
                },
            },
            INTERNET_PER_CONN_OPTIONW {
                dwOption: INTERNET_PER_CONN_PROXY_BYPASS,
                Value: INTERNET_PER_CONN_OPTIONW_0 {
                    pszValue: bypass_w.as_mut_ptr(),
                },
            },
        ];
        let mut list = INTERNET_PER_CONN_OPTION_LISTW {
            dwSize: std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
            // 空指针表示「默认连接」，即 Internet 选项里那组局域网设置
            pszConnection: std::ptr::null_mut(),
            dwOptionCount: options.len() as u32,
            dwOptionError: 0,
            pOptions: options.as_mut_ptr(),
        };
        InternetSetOptionW(
            std::ptr::null(),
            INTERNET_OPTION_PER_CONNECTION_OPTION,
            &mut list as *mut _ as *const std::ffi::c_void,
            std::mem::size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        );
    }
}

/// 开启系统代理
pub fn enable(port: u16) -> Result<(), String> {
    let backup = capture_backup();
    let key = open_key()?;
    key.set_value("ProxyEnable", &1u32)
        .map_err(|e| format!("设置 ProxyEnable 失败：{e}"))?;
    let server = format!("127.0.0.1:{port}");
    key.set_value("ProxyServer", &server)
        .map_err(|e| format!("设置 ProxyServer 失败：{e}"))?;
    key.set_value("ProxyOverride", &BYPASS.to_string())
        .map_err(|e| format!("设置 ProxyOverride 失败：{e}"))?;
    #[cfg(windows)]
    apply_per_connection(true, &server, BYPASS);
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
    let enable = backup.enable.unwrap_or(0) == 1;
    let server = backup.server.clone().unwrap_or_default();
    let bypass = backup.bypass.clone().unwrap_or_else(|| BYPASS.to_string());
    if let Ok(key) = open_key() {
        let _ = key.set_value("ProxyEnable", &backup.enable.unwrap_or(0));
        if let Some(server) = &backup.server {
            let _ = key.set_value("ProxyServer", server);
        }
        if let Some(bypass) = &backup.bypass {
            let _ = key.set_value("ProxyOverride", bypass);
        }
    }
    #[cfg(windows)]
    apply_per_connection(enable, &server, &bypass);
    notify_change();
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
