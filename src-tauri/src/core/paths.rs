use std::path::PathBuf;

/// Klash 的根目录。
/// - 开发模式：src-tauri 的上一级（即工程根目录 Klash/）
/// - 发布模式：可执行文件所在目录（绿色版布局：Klash.exe 与 runtime/ 同级）
pub fn app_root() -> PathBuf {
    #[cfg(debug_assertions)]
    {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(not(debug_assertions))]
    {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

fn ensure(dir: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 内核与依赖（mihomo.exe / wintun.dll / Country.mmdb / GeoSite.dat）
pub fn core_dir() -> PathBuf {
    ensure(app_root().join("runtime").join("core"))
}

/// 运行时工作目录（生成的 config.yaml、日志、代理备份）
pub fn work_dir() -> PathBuf {
    ensure(app_root().join("runtime").join("work"))
}

/// 配置文件目录
pub fn profiles_dir() -> PathBuf {
    ensure(app_root().join("profiles"))
}

/// 内核可执行文件
pub fn core_exe() -> PathBuf {
    core_dir().join("mihomo.exe")
}

/// wintun 驱动（TUN 模式必需）
pub fn wintun_dll() -> PathBuf {
    core_dir().join("wintun.dll")
}

/// 桌面版内置浏览器目录（原 ChromeGo 的 Browser/）
pub fn browser_dir() -> PathBuf {
    app_root().join("Browser")
}

/// 生成的工作配置
pub fn work_config() -> PathBuf {
    work_dir().join("config.yaml")
}

/// 内核日志（持久化）
pub fn core_log() -> PathBuf {
    work_dir().join("core.log")
}

/// 应用设置
pub fn settings_file() -> PathBuf {
    work_dir().join("settings.json")
}

/// 系统代理原始状态备份（异常退出后可恢复）
pub fn proxy_backup_file() -> PathBuf {
    work_dir().join("proxy_backup.json")
}
