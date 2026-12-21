use std::collections::VecDeque;
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::core::traffic::TrafficShared;

pub struct AppState {
    pub engine: Mutex<Option<Child>>,
    pub log: Arc<Mutex<VecDeque<String>>>,
    pub traffic: TrafficShared,
    pub started: Mutex<Option<Instant>>,
    pub mode: Mutex<String>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            engine: Mutex::new(None),
            log: Arc::new(Mutex::new(VecDeque::new())),
            traffic: Arc::new(Mutex::new(crate::core::traffic::Traffic::default())),
            started: Mutex::new(None),
            mode: Mutex::new("stopped".to_string()),
        }
    }
}
