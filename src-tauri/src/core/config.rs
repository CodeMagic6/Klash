use serde_yaml::{Mapping, Value};
use std::path::Path;

use super::settings::Settings;

fn v_str(s: &str) -> Value {
    Value::String(s.to_string())
}

fn v_list(items: &[&str]) -> Value {
    Value::Sequence(items.iter().map(|s| v_str(s)).collect())
}

fn default_dns() -> Value {
    let mut dns = Mapping::new();
    dns.insert(v_str("enable"), Value::Bool(true));
    dns.insert(v_str("ipv6"), Value::Bool(false));
    dns.insert(v_str("enhanced-mode"), v_str("fake-ip"));
    dns.insert(v_str("fake-ip-range"), v_str("198.18.0.1/16"));
    dns.insert(
        v_str("fake-ip-filter"),
        v_list(&[
            "*.lan",
            "*.local",
            "*.localdomain",
            "localhost.ptlogin2.qq.com",
            "+.msftconnecttest.com",
            "+.msftncsi.com",
        ]),
    );
    dns.insert(
        v_str("default-nameserver"),
        v_list(&["223.5.5.5", "119.29.29.29"]),
    );
    dns.insert(
        v_str("nameserver"),
        v_list(&[
            "https://doh.pub/dns-query",
            "https://dns.alidns.com/dns-query",
        ]),
    );
    dns.insert(
        v_str("proxy-server-nameserver"),
        v_list(&["https://doh.pub/dns-query", "https://dns.alidns.com/dns-query"]),
    );
    Value::Mapping(dns)
}

fn tun_section(settings: &Settings, enabled: bool) -> Value {
    let mut tun = Mapping::new();
    tun.insert(v_str("enable"), Value::Bool(enabled));
    tun.insert(v_str("stack"), v_str(&settings.tun_stack));
    tun.insert(v_str("mtu"), Value::from(settings.tun_mtu));
    tun.insert(v_str("auto-route"), Value::Bool(true));
    tun.insert(v_str("auto-detect-interface"), Value::Bool(true));
    tun.insert(v_str("strict-route"), Value::Bool(false));
    tun.insert(
        v_str("dns-hijack"),
        v_list(&["any:53", "tcp://any:53"]),
    );
    Value::Mapping(tun)
}

fn sniffer_section() -> Value {
    let text = r#"
enable: true
override-destination: false
sniff:
  TLS:
    ports: [443, 8443]
  HTTP:
    ports: [80, 8080-8880]
  QUIC:
    ports: [443, 8443]
"#;
    serde_yaml::from_str::<Value>(text).unwrap_or(Value::Null)
}

/// 以用户配置文件为基底，注入 Klash 的运行时设置（端口/控制器/TUN/DNS），
/// 生成内核可以直接使用的 config.yaml。
pub fn build(settings: &Settings, profile: &Path, tun_enabled: bool) -> Result<String, String> {
    let text = std::fs::read_to_string(profile)
        .map_err(|e| format!("读取配置文件失败（{}）：{e}", profile.display()))?;

    let mut root: Mapping = match serde_yaml::from_str::<Value>(&text) {
        Ok(Value::Mapping(m)) => m,
        _ => return Err("配置文件不是有效的 Clash/Mihomo YAML".into()),
    };

    if !root.contains_key(Value::from("proxies")) {
        return Err("配置文件缺少 proxies 字段，无法作为节点配置使用".into());
    }

    root.insert(v_str("mixed-port"), Value::from(settings.mixed_port));
    root.insert(
        v_str("external-controller"),
        v_str(&format!("127.0.0.1:{}", settings.controller_port)),
    );
    root.insert(v_str("secret"), v_str(&settings.secret));
    root.insert(v_str("allow-lan"), Value::Bool(settings.allow_lan));
    root.insert(v_str("mode"), v_str(&settings.mode));
    root.insert(v_str("log-level"), v_str("info"));
    root.insert(v_str("ipv6"), Value::Bool(false));
    root.insert(v_str("unified-delay"), Value::Bool(true));
    root.insert(v_str("tcp-concurrent"), Value::Bool(true));
    root.insert(v_str("find-process-mode"), v_str("off"));
    root.insert(v_str("external-ui"), v_str(""));
    root.insert(v_str("geodata-mode"), Value::Bool(false));

    let mut prof = Mapping::new();
    prof.insert(v_str("store-selected"), Value::Bool(true));
    prof.insert(v_str("store-fake-ip"), Value::Bool(true));
    root.insert(v_str("profile"), Value::Mapping(prof));

    // DNS：保留用户自定义，但强制启用；缺失时注入 Klash 默认值
    match root.get_mut(Value::from("dns")) {
        Some(Value::Mapping(dns)) => {
            dns.insert(v_str("enable"), Value::Bool(true));
            dns.remove(Value::from("enabled"));
            dns.remove(Value::from("ipv6"));
        }
        _ => {
            root.insert(v_str("dns"), default_dns());
        }
    }

    root.insert(v_str("tun"), tun_section(settings, tun_enabled));
    if root.get(Value::from("sniffer")).is_none() {
        root.insert(v_str("sniffer"), sniffer_section());
    }

    // 兜底：必须存在出站
    if !root.contains_key(Value::from("proxy-groups")) && !root.contains_key(Value::from("rules"))
    {
        root.insert(
            v_str("rules"),
            v_list(&["MATCH,DIRECT"]),
        );
    }

    serde_yaml::to_string(&Value::Mapping(root)).map_err(|e| format!("生成配置失败：{e}"))
}

/// 写入工作目录并返回路径
pub fn write_work_config(settings: &Settings, tun_enabled: bool) -> Result<std::path::PathBuf, String> {
    let profile = settings.profile_path();
    let text = build(settings, &profile, tun_enabled)?;
    let target = super::paths::work_config();
    std::fs::write(&target, text).map_err(|e| format!("写入工作配置失败：{e}"))?;
    Ok(target)
}

/// 把内核依赖（geo 数据 / wintun）同步到工作目录，确保内核能加载
pub fn sync_core_assets() -> Result<(), String> {
    let core = super::paths::core_dir();
    let work = super::paths::work_dir();
    for name in ["Country.mmdb", "GeoSite.dat", "wintun.dll"] {
        let src = core.join(name);
        if src.exists() {
            let dst = work.join(name);
            let need = match (std::fs::metadata(&src), std::fs::metadata(&dst)) {
                (Ok(a), Ok(b)) => a.len() != b.len(),
                (Ok(_), Err(_)) => true,
                _ => false,
            };
            if need {
                let _ = std::fs::copy(&src, &dst);
            }
        }
    }
    Ok(())
}

/// TUN 模式前置检查
pub fn check_tun_ready() -> Result<(), String> {
    if !super::paths::wintun_dll().exists() {
        return Err("缺少 wintun.dll（TUN 模块依赖），请把 wintun.dll 放到 runtime/core/ 下".into());
    }
    Ok(())
}
