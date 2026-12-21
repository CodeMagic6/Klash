use std::collections::{HashMap, VecDeque};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::core::probe::CachedProbe;
use crate::core::traffic::TrafficShared;

pub struct AppState {
    pub engine: Mutex<Option<Child>>,
    pub log: Arc<Mutex<VecDeque<String>>>,
    pub traffic: TrafficShared,
    pub started: Mutex<Option<Instant>>,
    pub mode: Mutex<String>,
    /// IP 池探针结果缓存：池编号 -> 最近一次探测
    pub pools: Mutex<HashMap<u8, CachedProbe>>,
    /// 连续探测失败次数
    pub fail_streak: Mutex<u32>,
    /// 最近一次探测时间（巡检节流用）
    pub last_probe: Mutex<Option<Instant>>,
    /// 是否正在跑「全部池测速」（测速期间暂停自动巡检/换池）
    pub testing: Mutex<bool>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            engine: Mutex::new(None),
            log: Arc::new(Mutex::new(VecDeque::new())),
            traffic: Arc::new(Mutex::new(crate::core::traffic::Traffic::default())),
            started: Mutex::new(None),
            mode: Mutex::new("stopped".to_string()),
            pools: Mutex::new(HashMap::new()),
            fail_streak: Mutex::new(0),
            last_probe: Mutex::new(None),
            testing: Mutex::new(false),
        }
    }
}
