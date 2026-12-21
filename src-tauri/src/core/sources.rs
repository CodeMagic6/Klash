use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use super::paths;

/// 下载镜像前缀（对应原版 ip_N.bat 里的主站 / 备用站）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Mirror {
    pub url: String,
    pub enabled: bool,
}

/// 一个 IP 池 = 一份云端配置，{index} 为池编号
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourcePool {
    pub index: u8,
    pub label: String,
    /// 相对路径模板，{index} 会被替换成池编号
    pub path: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sources {
    pub mirrors: Vec<Mirror>,
    pub pools: Vec<SourcePool>,
}

pub const DEFAULT_PATH: &str = "/backup/img/1/2/ipp/clash.meta2/{index}/config.yaml";
const DEFAULT_POOL_COUNT: u8 = 6;

fn file() -> PathBuf {
    paths::work_dir().join("sources.json")
}

fn default_mirrors() -> Vec<Mirror> {
    vec![
        Mirror {
            url: "https://gitlab.com/free9999/ipupdate/-/raw/master".into(),
            enabled: true,
        },
        Mirror {
            url: "https://www.67867867.xyz/Alvin9999/PAC/refs/heads/master".into(),
            enabled: true,
        },
    ]
}

fn default_pools() -> Vec<SourcePool> {
    (1..=DEFAULT_POOL_COUNT)
        .map(|index| SourcePool {
            index,
            label: format!("IP{index}"),
            path: DEFAULT_PATH.to_string(),
            enabled: true,
        })
        .collect()
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            mirrors: default_mirrors(),
            pools: default_pools(),
        }
    }
}

impl Sources {
    pub fn load() -> Self {
        match std::fs::read_to_string(file()) {
            Ok(text) => serde_json::from_str::<Sources>(&text)
                .map(|mut s| {
                    s.normalize();
                    s
                })
                .unwrap_or_default(),
            Err(_) => {
                let s = Sources::default();
                s.save();
                s
            }
        }
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(file(), text);
        }
    }

    /// 清理空白项、去重、按编号排序，避免前端随手输入把源搞坏
    pub fn normalize(&mut self) {
        let mut mirrors: Vec<Mirror> = Vec::new();
        for mut m in self.mirrors.drain(..) {
            m.url = m.url.trim().trim_end_matches('/').to_string();
            if m.url.is_empty() {
                continue;
            }
            if mirrors.iter().any(|x| x.url == m.url) {
                continue;
            }
            mirrors.push(m);
        }
        self.mirrors = mirrors;

        let mut pools: Vec<SourcePool> = Vec::new();
        for mut p in self.pools.drain(..) {
            if p.index == 0 || p.index > 99 {
                continue;
            }
            p.label = p.label.trim().to_string();
            if p.label.is_empty() {
                p.label = format!("IP{}", p.index);
            }
            p.path = p.path.trim().to_string();
            if p.path.is_empty() {
                p.path = DEFAULT_PATH.to_string();
            }
            if pools.iter().any(|x| x.index == p.index) {
                continue;
            }
            pools.push(p);
        }
        pools.sort_by_key(|p| p.index);
        self.pools = pools;
    }

    pub fn pool(&self, index: u8) -> Option<&SourcePool> {
        self.pools.iter().find(|p| p.index == index)
    }

    pub fn enabled_pools(&self) -> Vec<SourcePool> {
        self.pools.iter().filter(|p| p.enabled).cloned().collect()
    }

    /// 某个池按镜像顺序展开后的候选地址（已启用镜像才参与）
    pub fn urls_for(&self, index: u8) -> Vec<String> {
        let path = self
            .pool(index)
            .map(|p| p.path.clone())
            .unwrap_or_else(|| DEFAULT_PATH.to_string())
            .replace("{index}", &index.to_string());
        let mut out: Vec<String> = Vec::new();
        for m in self.mirrors.iter().filter(|m| m.enabled) {
            let base = m.url.trim().trim_end_matches('/');
            if base.is_empty() {
                continue;
            }
            let url = if path.starts_with('/') {
                format!("{base}{path}")
            } else {
                format!("{base}/{path}")
            };
            if !out.contains(&url) {
                out.push(url);
            }
        }
        out
    }
}
