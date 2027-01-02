use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

// ---------- Sanal mikrofon ----------

pub fn ensure_virtual_mic() -> bool {
    println!("Sanal mikrofon otomatik hazırlanıyor...");

    if check_virtual_mic() {
        println!("Sanal mikrofon zaten mevcut.");
        return true;
    }

    cleanup_old_modules();
    thread::sleep(Duration::from_millis(200));

    let sink_cmd = Command::new("pactl")
        .args([
            "load-module", "module-null-sink",
            "sink_name=mangeomic_sink",
            "sink_properties=device.description='MangeoMic_Backend'",
        ])
        .output();

    if sink_cmd.is_err() { return false; }

    thread::sleep(Duration::from_millis(500));

    let source_cmd = Command::new("pactl")
        .args([
            "load-module", "module-remap-source",
            "master=mangeomic_sink.monitor",
            "source_name=mangeomic_mic",
            "source_properties=device.description='MangeoMic_Virtual_Mic'",
        ])
        .output();

    if source_cmd.is_err() { return false; }

    thread::sleep(Duration::from_millis(500));

    if check_virtual_mic() {
        println!("Sanal mikrofon başarıyla sisteme kaydedildi.");
        let _ = Command::new("pactl")
            .args(["set-default-source", "mangeomic_mic"]).status();
        true
    } else {
        println!("Cihaz oluşturuldu ama listede henüz görünmüyor.");
        false
    }
}

pub fn check_virtual_mic() -> bool {
    let output = Command::new("pactl")
        .args(["list", "sources", "short"])
        .output();

    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_lowercase();
            stdout.contains("mangeomic_mic") || stdout.contains("mangeomic_virtual_mic")
        }
        Err(_) => false,
    }
}

fn cleanup_old_modules() {
    let output = Command::new("pactl")
        .args(["list", "short", "modules"])
        .output();

    if let Ok(out) = output {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 3 && parts[2].contains("mangeomic") {
                let _ = Command::new("pactl")
                    .args(["unload-module", parts[0]])
                    .status();
            }
        }
    }
}

// ---------- Telefondan gelen sesi PC'de çalma (pacat) ----------

pub struct PhonePlayer {
    child: Child,
    stdin: ChildStdin,
}

impl PhonePlayer {
    pub fn new() -> Result<Self, String> {
        // Önceki pacat varsa temizle
        let _ = Command::new("pkill").args(["-f", "pacat.*mangeomic"]).status();

        let mut child = Command::new("pacat")
            .args([
                "--playback",
                "--format=s16le",
                "--rate=44100",
                "--channels=1",
                "--device=mangeomic_sink",
                "--latency-msec=20",
            ])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("pacat başlatılamadı: {}", e))?;

        let stdin = child.stdin.take()
            .ok_or_else(|| "pacat stdin alınamadı".to_string())?;

        Ok(Self { child, stdin })
    }

    pub fn write_pcm(&mut self, data: &[u8]) {
        let _ = self.stdin.write_all(data);
    }

    pub fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---------- PC'nin sesini yakalama (parec) ----------

pub struct SpeakerCapture {
    stop: Arc<AtomicBool>,
}

impl SpeakerCapture {
    pub fn start<F: Fn(&[u8]) + Send + 'static>(callback: F) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

        thread::spawn(move || {
            let _ = Command::new("pkill").args(["-f", "parec.*mangeomic"]).status();

            // Varsayılan çıkış cihazının monitor'ını bul
            let sink_name = Command::new("pactl")
                .args(["get-default-sink"])
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "mangeomic_sink".to_string());

            let monitor = format!("{}.monitor", sink_name);

            let mut child = match Command::new("parec")
                .args([
                    &format!("--device={}", monitor),
                    "--format=s16le",
                    "--rate=44100",
                    "--channels=2",
                    "--latency-msec=10",
                ])
                .stdout(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("parec başlatılamadı: {}", e)));
                    return;
                }
            };

            let mut stdout = child.stdout.take().unwrap();
            let _ = ready_tx.send(Ok(()));

            let mut buffer = [0u8; 4096];
            loop {
                if stop_clone.load(Ordering::Relaxed) { break; }
                match stdout.read_exact(&mut buffer) {
                    Ok(_) => callback(&buffer),
                    Err(_) => break,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        });

        ready_rx.recv().map_err(|e| e.to_string())??;
        Ok(Self { stop })
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = Command::new("pkill").args(["-f", "parec.*mangeomic"]).status();
    }
}