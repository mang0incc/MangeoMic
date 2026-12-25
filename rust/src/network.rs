use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::process::{Command, Stdio};
use std::io::Write;
use std::thread;
use rust_i18n::t;
use crate::state::AppState;

const DISCOVER_MSG: &[u8] = b"MANGEO_DISCOVER";
const HI_MSG: &[u8] = b"MANGEO_HI";
const OK_MSG: &[u8] = b"MANGEO_OK";
const DISCONNECT_MSG: &[u8] = b"MANGEO_BYE";

// Heartbeat protokol sabitleri
const HB_TAG_ANDROID: &[u8] = b"MANGOVAR"; // Android → PC
const HB_TAG_PC:      &[u8] = b"MANGOHI";  // PC → Android
const HB_LEN_FROM_ANDROID: usize = 16;     // 8 tag + 8 ts
const HB_LEN_FROM_PC:      usize = 15;     // 7 tag + 8 ts

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn start_pairing(state: Arc<Mutex<AppState>>) {
    let state_clone = state.clone();
    thread::spawn(move || {
        let socket = UdpSocket::bind("0.0.0.0:50004").unwrap();
        socket.set_broadcast(true).ok();
        socket.set_read_timeout(Some(Duration::from_millis(1000))).ok();

        loop {
            if !state_clone.lock().unwrap().pairing_active { break; }
            let _ = socket.send_to(DISCOVER_MSG, "255.255.255.255:50004");

            let mut buf = [0u8; 128];
            if let Ok((len, src)) = socket.recv_from(&mut buf) {
                if &buf[..len] == HI_MSG {
                    let _ = socket.send_to(OK_MSG, src);

                    {
                        let mut st = state_clone.lock().unwrap();
                        st.paired = true;
                        st.phone_ip = Some(src.ip().to_string());
                        st.pairing_active = false;
                        st.streaming = true;   // otomatik başlat
                        st.last_heartbeat = Instant::now();
                        let msg = t!("logs.paired", ip = src.ip().to_string());
                        st.add_log(&msg);
                    }

                    // Audio listener'ı otomatik başlat
                    start_audio_listener(state_clone.clone());
                    break;
                }
            }
            thread::sleep(Duration::from_millis(1000));
        }
    });
}

pub fn send_disconnect_to_phone(phone_ip: String) {
    let socket = UdpSocket::bind("0.0.0.0:0").ok();
    let _ = socket.map(|s| s.send_to(DISCONNECT_MSG, format!("{}:50006", phone_ip)));
}

pub fn start_audio_listener(state: Arc<Mutex<AppState>>) {
    let state_clone = state.clone();
    thread::spawn(move || {
        let _ = Command::new("pkill").args(["-f", "pacat.*mangeomic"]).status();

        // Bind retry — önceki thread'in socket'i bırakmasını bekle
        let socket = {
            let mut attempts = 0;
            loop {
                match UdpSocket::bind("0.0.0.0:50006") {
                    Ok(s) => break s,
                    Err(_) if attempts < 15 => {
                        attempts += 1;
                        thread::sleep(Duration::from_millis(150));
                    }
                    Err(e) => {
                        let mut st = state_clone.lock().unwrap();
                        let msg = t!("logs.port_busy", err = e.to_string());
                        st.add_log(&msg);
                        st.streaming = false;
                        st.paired = false;
                        return;
                    }
                }
            }
        };
        socket.set_read_timeout(Some(Duration::from_millis(100))).ok();

        let phone_addr = {
            let st = state_clone.lock().unwrap();
            format!("{}:50006", st.phone_ip.clone().unwrap_or_default())
        };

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
            .expect("Pacat fail");

        let mut stdin = child.stdin.take().unwrap();
        let mut buffer = [0u8; 4096];
        let mut last_hi_sent = Instant::now();

        {
            let mut st = state_clone.lock().unwrap();
            st.last_heartbeat = Instant::now();
            let msg = t!("logs.audio_listening");
            st.add_log(&msg);
        }

        // KARANLIK BU SOKAKLARDA SESİMİ DUYAN YOK
        loop {
            if !state_clone.lock().unwrap().streaming { break; }

            // Her 500ms'de bir MANGOVAR + 8B epoch-ms gönder
            if last_hi_sent.elapsed() > Duration::from_millis(500) {
                let ts = epoch_ms();
                let mut hb = Vec::with_capacity(HB_LEN_FROM_ANDROID);
                hb.extend_from_slice(HB_TAG_ANDROID);
                hb.extend_from_slice(&ts.to_le_bytes());
                let _ = socket.send_to(&hb, &phone_addr);
                last_hi_sent = Instant::now();
            }

            match socket.recv(&mut buffer) {
                Ok(len) if len > 0 => {
                    let data = &buffer[..len];
                    let mut st = state_clone.lock().unwrap();
                    st.last_heartbeat = Instant::now();

                    // Telefon bağlantıyı kesti
                    if data == DISCONNECT_MSG {
                        st.paired = false;
                        st.streaming = false;
                        let msg = t!("logs.phone_disconnected");
                        st.add_log(&msg);
                        break;
                    }
                    // Android heartbeat → aynı ts ile yankıla
                    else if data.len() == HB_LEN_FROM_ANDROID
                        && &data[..8] == HB_TAG_ANDROID
                    {
                        let ts = u64::from_le_bytes(data[8..16].try_into().unwrap());
                        let mut reply = Vec::with_capacity(HB_LEN_FROM_PC);
                        reply.extend_from_slice(HB_TAG_PC);
                        reply.extend_from_slice(&ts.to_le_bytes());
                        let _ = socket.send_to(&reply, &phone_addr);
                        continue;
                    }
                    // Kendi MANGOVAR'ımızın yankısı → gerçek RTT
                    else if data.len() == HB_LEN_FROM_PC
                        && &data[..7] == HB_TAG_PC
                    {
                        let ts = u64::from_le_bytes(data[7..15].try_into().unwrap());
                        let rtt = epoch_ms().saturating_sub(ts) as f64;
                        st.push_latency(rtt);
                        st.last_latency = Some(rtt as u32);
                        continue;
                    }
                    // Aksi halde ses paketi
                    else {
                        let _ = stdin.write_all(data);
                        st.packet_count += 1;
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    let st = state_clone.lock().unwrap();
                    if st.last_heartbeat.elapsed() > Duration::from_secs(5) {
                        drop(st);
                        let mut st_write = state_clone.lock().unwrap();
                        st_write.paired = false;
                        st_write.streaming = false;
                        st_write.pairing_active = false;
                        let msg = t!("logs.connection_lost");
                        st_write.add_log(&msg);
                        break;
                    }
                }
                _ => {}
            }
        }
        // ELİMDEN HİÇBİR ŞEY GELMEZ HİÇBİR ÇAREM YOK
        let _ = child.kill();
    });
}