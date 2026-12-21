use std::time::{Duration, Instant};

/// 单次探针结果（缓存到内存，供 UI 展示）
#[derive(Debug, Clone, Default)]
pub struct CachedProbe {
    pub tested: bool,
    pub healthy: bool,
    pub delay: u64,
    pub checked_at: u64,
    pub message: String,
}

/// 经内核混合端口发一次 204 探针。
/// 走混合端口 = 走内核当前选中的节点，能真实反映「这个 IP 池还能不能上网」。
pub async fn through_proxy(port: u16, url: &str, timeout_ms: u64) -> Result<u64, String> {
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}"))
        .map_err(|e| format!("构造代理失败：{e}"))?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_millis(timeout_ms))
        .user_agent("Klash/0.1 (probe)")
        .build()
        .map_err(|e| format!("探测客户端创建失败：{e}"))?;

    let started = Instant::now();
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| short_err(&e))?;
    let status = resp.status();
    if status.is_success() {
        Ok(started.elapsed().as_millis().max(1) as u64)
    } else {
        Err(format!("探针返回 HTTP {status}"))
    }
}

fn short_err(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "探测超时".to_string()
    } else if e.is_connect() {
        "无法连接代理端口".to_string()
    } else if e.is_request() {
        format!("请求失败：{e}")
    } else {
        e.to_string()
    }
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
