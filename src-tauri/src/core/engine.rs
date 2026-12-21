use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

const MAX_LOG_LINES: usize = 800;
pub type LogBuf = Arc<Mutex<VecDeque<String>>>;

fn push_line(log: &LogBuf, line: &str) {
    let mut guard = log.lock().unwrap();
    guard.push_back(line.to_string());
    while guard.len() > MAX_LOG_LINES {
        guard.pop_front();
    }
}

/// 启动内核进程（隐藏窗口），并把 stdout/stderr 同时写入内存日志与文件。
pub fn spawn(
    core_exe: &Path,
    work_dir: &Path,
    config: &Path,
    log: LogBuf,
) -> Result<Child, String> {
    if !core_exe.exists() {
        return Err(format!(
            "未找到内核 {}，请先执行 scripts/fetch-runtime.ps1 或从 ChromeGo 复制",
            core_exe.display()
        ));
    }
    push_line(&log, "[klash] 正在启动内核 ...");

    let mut cmd = Command::new(core_exe);
    cmd.current_dir(work_dir)
        .arg("-d")
        .arg(work_dir)
        .arg("-f")
        .arg(config)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动内核失败：{e}（可能被杀毒软件拦截）"))?;

    // 把内核挂进 Job 对象：Klash 无论正常退出、崩溃还是被强杀，内核都会被一起回收，
    // 避免下次启动时端口 7890 仍被上一个内核占用。
    #[cfg(windows)]
    guard_with_job(child.id());

    let log_path = work_dir.join("core.log");
    let mut streams: Vec<Box<dyn BufRead + Send>> = Vec::new();
    if let Some(out) = child.stdout.take() {
        streams.push(Box::new(BufReader::new(out)));
    }
    if let Some(err) = child.stderr.take() {
        streams.push(Box::new(BufReader::new(err)));
    }
    for stream in streams {
        let log_clone = log.clone();
        let path_clone: PathBuf = log_path.clone();
        std::thread::spawn(move || {
            for line in stream.lines().map_while(Result::ok) {
                push_line(&log_clone, &line);
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path_clone)
                {
                    use std::io::Write;
                    let _ = writeln!(f, "{line}");
                }
            }
        });
    }

    Ok(child)
}

/// 后台执行 taskkill，带 CREATE_NO_WINDOW，避免每次杀进程闪一下黑框
#[cfg(windows)]
fn taskkill(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("taskkill");
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.status();
}

/// 结束内核进程（优雅 → 强杀）
pub fn kill(child: &mut Child) {
    #[cfg(windows)]
    {
        // mihomo 收到 taskkill 会走 graceful shutdown（撤销 TUN 路由）
        taskkill(child.id());
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn is_running(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

/// 创建带 KILL_ON_JOB_CLOSE 的作业对象，并把内核进程挂进去。
/// Job 句柄故意 Leak（进程存活期间一直有效），Klash 一退出内核就被系统回收。
#[cfg(windows)]
fn guard_with_job(pid: u32) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    static JOB: OnceLock<isize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return 0;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            CloseHandle(job);
            return 0;
        }
        job as isize
    });
    if job == 0 {
        return;
    }
    unsafe {
        let proc = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
        if proc.is_null() {
            return;
        }
        let _ = AssignProcessToJobObject(job as *mut std::ffi::c_void, proc);
        CloseHandle(proc);
    }
}

/// 清理上一次异常退出留下的内核进程（按可执行文件全路径精确匹配，不会误杀别的 mihomo）
#[cfg(windows)]
pub fn kill_stale(core_exe: &Path) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let target = core_exe.to_string_lossy().to_lowercase();
    let self_pid = std::process::id();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let pid = entry.th32ProcessID;
            if pid != 0 && pid != self_pid {
                let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !proc.is_null() {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len) != 0 {
                        let path = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
                        if path == target {
                            taskkill(pid);
                        }
                    }
                    CloseHandle(proc);
                }
            }
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }
}
