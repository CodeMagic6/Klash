use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

/// 端口占用检测。
/// 仅用 bind 判断不够：Windows 下别的程序若监听 0.0.0.0:port，
/// 我们仍可能成功 bind 127.0.0.1:port，随后请求会被对方抢答。
/// 因此先尝试连接，再尝试绑定。
pub fn port_in_use(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
        return true;
    }
    TcpListener::bind(addr).is_err()
}

/// 从 start 开始寻找一个可用端口
pub fn find_free_port(start: u16, limit: u16) -> Option<u16> {
    let mut port = start;
    let end = start.saturating_add(limit).min(u16::MAX);
    while port < end {
        if !port_in_use(port) {
            return Some(port);
        }
        port += 1;
    }
    None
}
