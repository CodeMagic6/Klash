use std::path::Path;

/// 当前进程是否以管理员身份运行（TUN 模式必需）
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 以管理员身份重新启动自身（UAC 提权），成功后调用方应退出当前进程
pub fn relaunch_elevated(args: &[String]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败：{e}"))?;
    let work_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();

    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let verb = wide("runas");
        let file = wide(&exe.to_string_lossy());
        let params = wide(&args.join(" "));
        let dir = wide(&work_dir.to_string_lossy());

        let ret = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            dir.as_ptr(),
            SW_SHOWNORMAL,
        );
        if ret as isize <= 32 {
            return Err("提权被取消或失败（TUN 模式需要管理员权限）".into());
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (args, work_dir);
        return Err("当前平台不支持自动提权".into());
    }
    Ok(())
}

/// TUN 模块依赖检查：wintun.dll 必须存在，且需要管理员权限
pub fn preflight() -> Result<(), String> {
    let dll = super::paths::wintun_dll();
    if !dll.exists() {
        return Err(
            "TUN 模块缺少 wintun.dll，请将 wintun.dll 放入 runtime/core/ 目录".to_string(),
        );
    }
    if !is_elevated() {
        return Err("NEED_ELEVATION".into());
    }
    Ok(())
}

/// 虚拟网卡是否已经创建（mihomo 默认网卡名为 Meta）
pub fn adapter_exists() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("netsh")
            .args(["interface", "show", "interface"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).contains("Meta"),
            // 查询失败时不阻塞用户，交给后续日志判断
            Err(_) => true,
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// 等待虚拟网卡就绪（TUN 模式启动后网卡创建需要一点时间）
pub async fn wait_adapter(timeout_ms: u64) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed().as_millis() < timeout_ms as u128 {
        if adapter_exists() {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    false
}

/// 等待虚拟网卡释放（避免下次启动 TUN 时残留网卡导致创建失败）
pub async fn wait_adapter_gone(timeout_ms: u64) {
    let start = std::time::Instant::now();
    while start.elapsed().as_millis() < timeout_ms as u128 {
        if !adapter_exists() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}
