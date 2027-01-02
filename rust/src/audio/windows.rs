use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

const VBCABLE_INPUT: &str = "CABLE Input";
const SOURCE_RATE: u32 = 44100;

// ---------- Sanal mikrofon (VB-Cable) ----------

fn has_vbcable() -> bool {
    let host = cpal::default_host();
    match host.output_devices() {
        Ok(mut it) => it.any(|d| {
            d.name()
                .map(|n| n.contains(VBCABLE_INPUT))
                .unwrap_or(false)
        }),
        Err(_) => false,
    }
}

pub fn ensure_virtual_mic() -> bool {
    if has_vbcable() {
        println!("VB-Cable (CABLE Input) bulundu.");
        true
    } else {
        println!("VB-Cable kurulu değil.");
        println!("İndir: https://vb-audio.com/Cable/");
        println!("Kur, yeniden başlat, sonra uygulamayı tekrar aç.");
        false
    }
}

pub fn check_virtual_mic() -> bool {
    has_vbcable()
}

// ---------- Telefondan gelen sesi PC'de çalma (cpal → CABLE Input) ----------

pub struct PhonePlayer {
    tx: mpsc::Sender<f32>,
    stop: Arc<AtomicBool>,
    target_rate: u32,
    // Resampler state
    last_in_sample: f32,
    frac_pos: f32,
}

impl PhonePlayer {
    pub fn new() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<f32>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();

        thread::spawn(move || {
            let host = cpal::default_host();

            let device = match host.output_devices() {
                Ok(mut devices) => match devices.find(|d| {
                    d.name()
                        .map(|n| n.contains(VBCABLE_INPUT))
                        .unwrap_or(false)
                }) {
                    Some(d) => d,
                    None => {
                        let _ = ready_tx.send(Err("CABLE Input bulunamadı".into()));
                        return;
                    }
                },
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("Cihaz listesi: {}", e)));
                    return;
                }
            };

            // Cihazın desteklediği 2 kanal + F32/I16/U16 config'lerinden,
            // sample rate olarak 44100 ya da 48000 olanı seç (44100 öncelikli)
            let pick_rate = |cfgs: &mut dyn Iterator<Item = cpal::SupportedStreamConfigRange>,
                             fmt: cpal::SampleFormat,
                             target: u32|
             -> Option<cpal::SupportedStreamConfigRange> {
                // Önce tam target, sonra 48000
                let mut found_target = None;
                let mut found_48000 = None;
                for c in cfgs {
                    if c.channels() == 2 && c.sample_format() == fmt {
                        if c.min_sample_rate().0 <= target && c.max_sample_rate().0 >= target {
                            found_target = Some(c);
                            break;
                        }
                        if c.min_sample_rate().0 <= 48000 && c.max_sample_rate().0 >= 48000 {
                            found_48000 = Some(c);
                        }
                    }
                }
                found_target.or(found_48000)
            };

            // Öncelik: F32@44100, F32@48000, I16@44100, I16@48000, U16@44100, U16@48000
            let mut chosen: Option<(cpal::SupportedStreamConfigRange, u32, cpal::SampleFormat)> = None;

            for fmt in [
                cpal::SampleFormat::F32,
                cpal::SampleFormat::I16,
                cpal::SampleFormat::U16,
            ] {
                for target in [44100u32, 48000u32] {
                    if let Ok(cfgs) = device.supported_output_configs() {
                        let mut it = cfgs.into_iter();
                        while let Some(c) = it.next() {
                            if c.channels() == 2
                                && c.sample_format() == fmt
                                && c.min_sample_rate().0 <= target
                                && c.max_sample_rate().0 >= target
                            {
                                chosen = Some((c, target, fmt));
                                break;
                            }
                        }
                    }
                    if chosen.is_some() { break; }
                }
                if chosen.is_some() { break; }
            }

            let (cfg_range, rate, fmt) = match chosen {
                Some(x) => x,
                None => {
                    if let Ok(cfgs) = device.supported_output_configs() {
                        for c in cfgs {
                            eprintln!(
                                "  desteklenen: {}ch {}-{}Hz {}",
                                c.channels(),
                                c.min_sample_rate().0,
                                c.max_sample_rate().0,
                                c.sample_format()
                            );
                        }
                    }
                    let _ = ready_tx
                        .send(Err("Uygun stereo config bulunamadı".into()));
                    return;
                }
            };

            let config: cpal::StreamConfig = cfg_range
                .with_sample_rate(cpal::SampleRate(rate))
                .config();

            let rx = Mutex::new(rx);

            let stream: cpal::Stream = match fmt {
                cpal::SampleFormat::F32 => match device.build_output_stream(
                    &config,
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        let mut g = rx.lock().unwrap();
                        for s in data.iter_mut() {
                            *s = g.try_recv().unwrap_or(0.0);
                        }
                    },
                    |e: cpal::StreamError| eprintln!("cpal: {}", e),
                    None,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Stream F32: {}", e)));
                        return;
                    }
                },
                cpal::SampleFormat::I16 => match device.build_output_stream(
                    &config,
                    move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                        let mut g = rx.lock().unwrap();
                        for s in data.iter_mut() {
                            let f = g.try_recv().unwrap_or(0.0);
                            *s = (f.clamp(-1.0, 1.0) * 32767.0) as i16;
                        }
                    },
                    |e: cpal::StreamError| eprintln!("cpal: {}", e),
                    None,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Stream I16: {}", e)));
                        return;
                    }
                },
                cpal::SampleFormat::U16 => match device.build_output_stream(
                    &config,
                    move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                        let mut g = rx.lock().unwrap();
                        for s in data.iter_mut() {
                            let f = g.try_recv().unwrap_or(0.0);
                            *s = ((f.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0) as u16;
                        }
                    },
                    |e: cpal::StreamError| eprintln!("cpal: {}", e),
                    None,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("Stream U16: {}", e)));
                        return;
                    }
                },
                _ => {
                    let _ = ready_tx.send(Err("Desteklenmeyen sample format".into()));
                    return;
                }
            };

            if let Err(e) = stream.play() {
                let _ = ready_tx.send(Err(format!("Play: {}", e)));
                return;
            }

            let _ = ready_tx.send(Ok(rate));

            while !stop_clone.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(100));
            }
        });

        let target_rate = ready_rx.recv().map_err(|e| e.to_string())??;
        println!("PhonePlayer açıldı: {} Hz", target_rate);

        Ok(Self {
            tx,
            stop,
            target_rate,
            last_in_sample: 0.0,
            frac_pos: 0.0,
        })
    }

    pub fn write_pcm(&mut self, data: &[u8]) {
        // Android'den mono 44100 s16le geliyor.
        // Hedef: stereo <target_rate> f32.
        // Önce mono örnekleri f32'ye çevir, sonra linear resample yap.
        let mut samples: Vec<f32> = Vec::with_capacity(data.len() / 2);
        for chunk in data.chunks(2) {
            if chunk.len() == 2 {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]);
                samples.push(s as f32 / 32768.0);
            }
        }

        if samples.is_empty() { return; }

        // Resample oranı: target / source
        let ratio = self.target_rate as f32 / SOURCE_RATE as f32;

        if (ratio - 1.0).abs() < 0.001 {
            // Aynı hız — direkt yolla
            for s in samples {
                let _ = self.tx.send(s);
                let _ = self.tx.send(s);
            }
            return;
        }

        // Linear interpolation
        // frac_pos: bir sonraki çıkış örneği için girdi örnekleri arasındaki konum
        let mut i = 0usize;
        loop {
            // Konum: frac_pos (0..1 arası) + i
            let idx = self.frac_pos as usize;
            let frac = self.frac_pos - idx as f32;

            if idx >= samples.len() { break; }

            let s0 = samples[idx];
            let s1 = if idx + 1 < samples.len() {
                samples[idx + 1]
            } else {
                s0
            };
            let v = s0 + (s1 - s0) * frac;
            let _ = self.tx.send(v);
            let _ = self.tx.send(v);

            self.frac_pos += 1.0 / ratio;
            i += 1;
            if self.frac_pos >= samples.len() as f32 { break; }
        }

        // Kalan kısım bir sonraki pakete taşınır — fractional pos sample sınırına göre ayarla
        let consumed = self.frac_pos.floor() as usize;
        if consumed >= samples.len() {
            self.frac_pos -= samples.len() as f32;
        } else {
            // Not: basit yaklaşım — her paket bağımsız resample
            // frac_pos sıfırlama yerine mod al
            self.frac_pos = self.frac_pos - consumed as f32;
        }
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

// ---------- PC'nin sesini yakalama (WASAPI loopback — TODO) ----------

pub struct SpeakerCapture {
    stop: Arc<AtomicBool>,
}

impl SpeakerCapture {
    pub fn start<F: Fn(&[u8]) + Send + 'static>(_callback: F) -> Result<Self, String> {
        Err("Windows speaker (PC→telefon) henüz desteklenmiyor".into())
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}