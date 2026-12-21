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

/// 结束内核进程（优雅 → 强杀）
pub fn kill(child: &mut Child) {
    #[cfg(windows)]
    {
        // mihomo 收到 taskkill 的 WM_CLOSE 会走 graceful shutdown（撤销 TUN 路由）
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn is_running(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}
