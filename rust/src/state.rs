use std::time::Instant;
use std::fs;
use std::path::PathBuf;

pub struct AppState {
    pub pairing_active: bool,
    pub paired: bool,
    pub streaming: bool,
    pub speaker_active: bool,
    pub phone_ip: Option<String>,
    pub phone_ip_last_octet: String,
    pub logs: Vec<String>,
    pub last_latency: Option<u32>,
    pub last_heartbeat: Instant,
    pub packet_count: u64,
    pub latency_history: Vec<f64>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            pairing_active: false,
            paired: false,
            streaming: false,
            speaker_active: false,
            phone_ip: None,
            phone_ip_last_octet: load_last_octet().unwrap_or_default(),
            logs: vec![],
            last_latency: None,
            last_heartbeat: Instant::now(),
            packet_count: 0,
            latency_history: vec![0.0; 50],
        }
    }

    pub fn add_log(&mut self, msg: &str) {
        let timestamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.logs.push(format!("[{}] {}", timestamp, msg));
        if self.logs.len() > 50 { self.logs.remove(0); }
    }

    pub fn push_latency(&mut self, lat: f64) {
        self.latency_history.push(lat);
        if self.latency_history.len() > 50 {
            self.latency_history.remove(0);
        }
    }
}

fn config_path() -> PathBuf {
    let base = std::env::var("HOME")
        .or_else(|_| std::env::var("APPDATA"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join(".config").join("mangeomic").join("config.txt")
}

pub fn load_last_octet() -> Option<String> {
    let content = fs::read_to_string(config_path()).ok()?;
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("last_octet=") {
            let v = v.trim().to_string();
            if !v.is_empty() { return Some(v); }
        }
    }
    None
}

pub fn save_last_octet(octet: &str) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&path, format!("last_octet={}\n", octet.trim()));
}