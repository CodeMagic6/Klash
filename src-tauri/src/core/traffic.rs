use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use serde::Serialize;
use tokio_tungstenite::connect_async;

#[derive(Debug, Clone, Copy, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Traffic {
    /// 上行字节/秒
    pub up: u64,
    /// 下行字节/秒
    pub down: u64,
    /// 累计上行
    pub total_up: u64,
    /// 累计下行
    pub total_down: u64,
    /// 活动连接数
    pub connections: u32,
}

pub type TrafficShared = Arc<Mutex<Traffic>>;

/// 订阅 mihomo /traffic WebSocket，把实时速率写入共享状态
pub fn spawn(shared: TrafficShared) {
    tauri::async_runtime::spawn(async move {
        loop {
            // 每次重连都读取最新设置，兼容控制器端口自动避让
            let settings = crate::core::settings::Settings::load();
            let url = format!(
                "ws://127.0.0.1:{}/traffic?token={}",
                settings.controller_port, settings.secret
            );
            match connect_async(&url).await {
                Ok((mut ws, _)) => {
                    while let Some(Ok(msg)) = ws.next().await {
                        let Ok(text) = msg.to_text() else { continue };
                        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
                            continue;
                        };
                        let up = value.get("up").and_then(|v| v.as_u64()).unwrap_or(0);
                        let down = value.get("down").and_then(|v| v.as_u64()).unwrap_or(0);
                        if let Ok(mut t) = shared.lock() {
                            t.up = up;
                            t.down = down;
                            t.total_up = t.total_up.saturating_add(up);
                            t.total_down = t.total_down.saturating_add(down);
                        }
                    }
                }
                Err(_) => {}
            }
            if let Ok(mut t) = shared.lock() {
                t.up = 0;
                t.down = 0;
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
}

/// 统计当前活动连接数
pub fn set_connections(shared: &TrafficShared, count: u32) {
    if let Ok(mut t) = shared.lock() {
        t.connections = count;
    }
}
