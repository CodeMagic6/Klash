use serde_json::Value;

use super::settings::Settings;

/// mihomo 外部控制器（REST）客户端
#[derive(Clone)]
pub struct Controller {
    pub base: String,
    pub secret: String,
    client: reqwest::Client,
}

impl Controller {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            base: settings.controller_base(),
            secret: settings.secret.clone(),
            client: reqwest::Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap_or_default(),
        }
    }

    fn req(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.client
            .request(method, format!("{}{}", self.base, path))
            .bearer_auth(&self.secret)
    }

    pub async fn version(&self) -> Result<String, String> {
        let resp = self
            .req(reqwest::Method::GET, "/version")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("内核未就绪（HTTP {}）", resp.status()));
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        Ok(body
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string())
    }

    /// 等待内核控制器可用（最多 timeout_ms）
    pub async fn wait_ready(&self, timeout_ms: u64) -> Result<String, String> {
        let start = std::time::Instant::now();
        let mut last_err = String::from("内核启动超时");
        while start.elapsed().as_millis() < timeout_ms as u128 {
            match self.version().await {
                Ok(v) => return Ok(v),
                Err(e) => last_err = e,
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        Err(last_err)
    }

    /// 代理组 / 节点列表（含当前选择与历史延迟）
    pub async fn proxies(&self) -> Result<Value, String> {
        let resp = self
            .req(reqwest::Method::GET, "/proxies")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        resp.json::<Value>().await.map_err(|e| e.to_string())
    }

    /// 单节点延迟测试（返回毫秒）
    pub async fn delay(&self, name: &str, url: &str, timeout_ms: u32) -> Result<u64, String> {
        let path = format!(
            "/proxies/{}/delay?timeout={}&url={}",
            urlencode(name),
            timeout_ms,
            urlencode(url)
        );
        let resp = self
            .req(reqwest::Method::GET, &path)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let msg = body
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("测速失败");
            return Err(msg.to_string());
        }
        body.get("delay")
            .and_then(Value::as_u64)
            .ok_or_else(|| "测速无返回".to_string())
    }

    /// 切换代理组选中的节点
    pub async fn select(&self, group: &str, name: &str) -> Result<(), String> {
        let path = format!("/proxies/{}", urlencode(group));
        let resp = self
            .req(reqwest::Method::PUT, &path)
            .json(&serde_json::json!({ "name": name }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(format!("切换节点失败（HTTP {}）", resp.status()))
        }
    }

    /// 当前活动连接数
    pub async fn connections(&self) -> Result<u32, String> {
        let resp = self
            .req(reqwest::Method::GET, "/connections")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        Ok(body
            .get("connections")
            .and_then(Value::as_array)
            .map(|a| a.len() as u32)
            .unwrap_or(0))
    }

    /// 切换分流模式：rule / global / direct
    pub async fn set_mode(&self, mode: &str) -> Result<(), String> {
        let resp = self
            .req(reqwest::Method::PATCH, "/configs")
            .json(&serde_json::json!({ "mode": mode }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(format!("切换模式失败（HTTP {}）", resp.status()))
        }
    }
}

fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
