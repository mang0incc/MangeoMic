use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::thread;
use rust_i18n::t;
use crate::audio;
use crate::state::AppState;

const DISCOVER_MSG: &[u8] = b"MANGEO_DISCOVER";
const HI_MSG: &[u8] = b"MANGEO_HI";
const OK_MSG: &[u8] = b"MANGEO_OK";
const DISCONNECT_MSG: &[u8] = b"MANGEO_BYE";

const HB_TAG_ANDROID: &[u8] = b"MANGOVAR";
const HB_TAG_PC:      &[u8] = b"MANGOHI";
const HB_LEN_FROM_ANDROID: usize = 16;
const HB_LEN_FROM_PC:      usize = 15;

fn all_broadcast_addrs() -> Vec<Ipv4Addr> {
    let mut addrs: Vec<Ipv4Addr> = Vec::new();
    addrs.push(Ipv4Addr::new(255, 255, 255, 255));

    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = std::process::Command::new("ipconfig").output() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut current_ip: Option<Ipv4Addr> = None;
            let mut current_mask: Option<Ipv4Addr> = None;

            for line in text.lines() {
                let trimmed = line.trim();

                if trimmed.contains("IPv4") || trimmed.contains("IP Address") || trimmed.contains("IP Adresi") {
                    if let Some(ip_str) = trimmed.split(':').last() {
                        let ip_str = ip_str.trim().trim_end_matches("(Preferred)").trim();
                        if let Ok(ip) = ip_str.parse::<Ipv4Addr>() {
                            current_ip = Some(ip);
                        }
                    }
                } else if trimmed.contains("Subnet Mask") || trimmed.contains("Alt Ağ Maskesi") {
                    if let Some(mask_str) = trimmed.split(':').last() {
                        if let Ok(mask) = mask_str.trim().parse::<Ipv4Addr>() {
                            current_mask = Some(mask);
                        }
                    }
                }

                if let (Some(ip), Some(mask)) = (current_ip, current_mask) {
                    let ip_u32 = u32::from(ip);
                    let mask_u32 = u32::from(mask);
                    let bcast = Ipv4Addr::from(ip_u32 | !mask_u32);
                    if !addrs.contains(&bcast) {
                        addrs.push(bcast);
                    }
                    current_ip = None;
                    current_mask = None;
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(out) = std::process::Command::new("ip").args(["-4", "-o", "addr", "show"]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(brd_idx) = line.find("brd ") {
                    let after = &line[brd_idx + 4..];
                    if let Some(brd_str) = after.split_whitespace().next() {
                        if let Ok(bcast) = brd_str.parse::<Ipv4Addr>() {
                            if !addrs.contains(&bcast) {
                                addrs.push(bcast);
                            }
                        }
                    }
                }
            }
        }
    }

    addrs
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn start_pairing(state: Arc<Mutex<AppState>>) {
    let state_clone = state.clone();
    thread::spawn(move || {
        let socket = UdpSocket::bind("0.0.0.0:3169").unwrap();
        socket.set_broadcast(true).ok();
        socket.set_read_timeout(Some(Duration::from_millis(1000))).ok();

        // Kullanıcı IP girdiyse unicast, girmediyse broadcast
        let last_octet = state_clone.lock().unwrap().phone_ip_last_octet.clone();
        let unicast: Option<String> = if !last_octet.is_empty() {
            Some(format!("192.168.1.{}:3169", last_octet))
        } else {
            None
        };

        {
            let mut st = state_clone.lock().unwrap();
            match &unicast {
                Some(t) => st.add_log(&format!("Hedef: {}", t)),
                None => st.add_log("Broadcast modu"),
            }
        }

        loop {
            if !state_clone.lock().unwrap().pairing_active { break; }

            match &unicast {
                Some(target) => {
                    let _ = socket.send_to(DISCOVER_MSG, target);
                }
                None => {
                    for bcast in all_broadcast_addrs() {
                        let _ = socket.send_to(DISCOVER_MSG, format!("{}:3169", bcast));
                    }
                }
            }

            let mut buf = [0u8; 128];
            if let Ok((len, src)) = socket.recv_from(&mut buf) {
                if &buf[..len] == HI_MSG {
                    let _ = socket.send_to(OK_MSG, src);

                    {
                        let mut st = state_clone.lock().unwrap();
                        st.paired = true;
                        st.phone_ip = Some(src.ip().to_string());
                        st.pairing_active = false;
                        st.streaming = true;
                        st.last_heartbeat = Instant::now();
                        let msg = t!("logs.paired", ip = src.ip().to_string());
                        st.add_log(&msg);
                    }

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

        // Platform-bağımsız oynatıcı (Linux: pacat, Windows: cpal → VB-Cable)
        let mut player = match audio::PhonePlayer::new() {
            Ok(p) => p,
            Err(e) => {
                let mut st = state_clone.lock().unwrap();
                let msg = format!("Ses oynatıcı: {}", e);
                st.add_log(&msg);
                st.streaming = false;
                st.paired = false;
                return;
            }
        };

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
                        drop(st);
                        player.write_pcm(data);
                        state_clone.lock().unwrap().packet_count += 1;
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
        player.stop();
    });
}

// ---------- PC → Telefon (speaker) akışı ----------

pub fn start_speaker_stream(state: Arc<Mutex<AppState>>) {
    let state_clone = state.clone();
    thread::spawn(move || {
        let phone_ip = {
            let st = state_clone.lock().unwrap();
            st.phone_ip.clone()
        };
        let Some(phone_ip) = phone_ip else {
            let mut st = state_clone.lock().unwrap();
            let msg = t!("logs.speaker_no_phone");
            st.add_log(&msg);
            st.speaker_active = false;
            return;
        };
        let phone_addr = format!("{}:{}", phone_ip, 50008);

        let socket = match UdpSocket::bind("0.0.0.0:0") {
            Ok(s) => s,
            Err(e) => {
                let mut st = state_clone.lock().unwrap();
                let msg = format!("Speaker socket: {}", e);
                st.add_log(&msg);
                st.speaker_active = false;
                return;
            }
        };

        let sock_arc = Arc::new(socket);
        let sock_cb = sock_arc.clone();

        // Platform-bağımsız yakalayıcı (Linux: parec, Windows: WASAPI loopback — TODO)
        let capture = audio::SpeakerCapture::start(move |chunk| {
            let _ = sock_cb.send_to(chunk, &phone_addr);
        });

        match capture {
            Ok(cap) => {
                {
                    let mut st = state_clone.lock().unwrap();
                    let msg = t!("logs.speaker_started");
                    st.add_log(&msg);
                }
                // state.speaker_active false olana kadar bekle
                while state_clone.lock().unwrap().speaker_active {
                    thread::sleep(Duration::from_millis(200));
                }
                cap.stop();

                {
                    let mut st = state_clone.lock().unwrap();
                    let msg = t!("logs.speaker_stopped");
                    st.add_log(&msg);
                }
            }
            Err(e) => {
                let mut st = state_clone.lock().unwrap();
                let msg = format!("Speaker: {}", e);
                st.add_log(&msg);
                st.speaker_active = false;
            }
        }
    });
}
