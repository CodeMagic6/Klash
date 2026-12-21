use serde::Serialize;
use std::path::PathBuf;

use super::paths;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileItem {
    pub name: String,
    pub file_name: String,
    pub size: u64,
    pub updated: u64,
    /// 订阅来源 URL（存在 sidecar 时）
    pub source: Option<String>,
    /// 节点数量
    pub proxies: usize,
}

fn sidecar(name: &str) -> PathBuf {
    paths::profiles_dir().join(format!("{name}.url"))
}

fn count_proxies(text: &str) -> usize {
    match serde_yaml::from_str::<serde_yaml::Value>(text) {
        Ok(serde_yaml::Value::Mapping(map)) => map
            .get(serde_yaml::Value::from("proxies"))
            .and_then(|v| v.as_sequence())
            .map(|s| s.len())
            .unwrap_or(0),
        _ => 0,
    }
}

pub fn list() -> Vec<ProfileItem> {
    let dir = paths::profiles_dir();
    let mut items = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return items;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();
        let meta = entry.metadata().ok();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let source = std::fs::read_to_string(sidecar(&name))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        items.push(ProfileItem {
            name: name.clone(),
            file_name: format!("{name}.yaml"),
            size: meta.map(|m| m.len()).unwrap_or(0),
            updated,
            source,
            proxies: count_proxies(&text),
        });
    }
    items.sort_by(|a, b| b.updated.cmp(&a.updated));
    items
}

pub fn save_text(name: &str, text: &str, source: Option<&str>) -> Result<String, String> {
    if !text.contains("proxies") {
        return Err("内容不是 Clash/Mihomo 配置（缺少 proxies）".into());
    }
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    if safe.is_empty() {
        return Err("配置名称不能为空".into());
    }
    let path = paths::profiles_dir().join(format!("{safe}.yaml"));
    std::fs::write(&path, text).map_err(|e| format!("保存配置失败：{e}"))?;
    // 校验 YAML 合法性
    if serde_yaml::from_str::<serde_yaml::Value>(text).is_err() {
        let _ = std::fs::remove_file(&path);
        return Err("配置文件不是有效 YAML".into());
    }
    match source {
        Some(url) => {
            let _ = std::fs::write(sidecar(&safe), url);
        }
        None => {
            let _ = std::fs::remove_file(sidecar(&safe));
        }
    }
    Ok(safe)
}

pub fn delete(name: &str) -> Result<(), String> {
    if name == "default" {
        return Err("默认配置不允许删除".into());
    }
    let path = paths::profiles_dir().join(format!("{name}.yaml"));
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("删除失败：{e}"))?;
    }
    let _ = std::fs::remove_file(sidecar(name));
    Ok(())
}

/// 云端 IP 更新（默认沿用原版 ChromeGo 的 ip_1~ip_6 更新源，
/// 具体镜像与池可在「配置 → IP 源与镜像」里增删启停）
pub async fn cloud_update(index: u8) -> Result<ProfileItem, String> {
    if !(1..=99).contains(&index) {
        return Err("IP 池编号无效".into());
    }
    let sources = super::sources::Sources::load();
    match sources.pool(index) {
        Some(pool) if !pool.enabled => {
            return Err(format!("{} 已停用，请先在「配置」页启用", pool.label))
        }
        None => return Err(format!("IP{index} 不在源列表中，请到「配置」页添加")),
        _ => {}
    }
    let urls = sources.urls_for(index);
    if urls.is_empty() {
        return Err("没有可用的下载镜像，请到「配置 → IP 源与镜像」中添加或启用镜像".into());
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Klash/0.1")
        .build()
        .map_err(|e| e.to_string())?;

    let mut last_err = String::from("云端配置更新失败");
    for url in urls {
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(text) if text.contains("proxies") => {
                    let name = format!("cloud-ip{index}");
                    save_text(&name, &text, Some(&url))?;
                    return Ok(list()
                        .into_iter()
                        .find(|p| p.name == name)
                        .unwrap_or(ProfileItem {
                            name,
                            file_name: String::new(),
                            size: text.len() as u64,
                            updated: 0,
                            source: Some(url),
                            proxies: 0,
                        }));
                }
                Ok(_) => last_err = format!("{url} 返回内容不是 Clash 配置"),
                Err(e) => last_err = format!("{url} 读取失败：{e}"),
            },
            Ok(resp) => last_err = format!("{url} 返回 HTTP {}", resp.status()),
            Err(e) => last_err = format!("{url} 请求失败：{e}"),
        }
    }
    Err(last_err)
}

/// 通过订阅 URL 导入 / 更新配置
pub async fn import_url(url: &str, name: Option<&str>) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("clash-verge/v2.0 Klash/0.1")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("下载订阅失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("订阅返回 HTTP {}", resp.status()));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let text = maybe_decode_base64(&text, &content_type);
    if !text.contains("proxies") {
        return Err("订阅内容不是 Clash/Mihomo 格式（可尝试 Clash 订阅链接）".into());
    }
    let default_name = format!(
        "sub-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    save_text(name.unwrap_or(&default_name), &text, Some(url))
}

fn maybe_decode_base64(text: &str, content_type: &str) -> String {
    if content_type.contains("yaml") || content_type.contains("text/plain") {
        return text.to_string();
    }
    text.trim().to_string()
}
