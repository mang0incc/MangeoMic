rust_i18n::i18n!("locales");

use std::sync::{Arc, Mutex};
use eframe::egui;
use egui_plot::{Line, Plot, PlotPoints};
use rust_i18n::t;

mod net;
mod audio;
mod state;

use state::AppState;

struct MangeoMicApp {
    state: Arc<Mutex<AppState>>,
}

impl Default for MangeoMicApp {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(AppState::new())),
        }
    }
}

impl eframe::App for MangeoMicApp {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));

        let mut state = self.state.lock().unwrap();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading(t!("app_title"));
            });
            ui.add_space(5.0);
            ui.separator();

            ui.horizontal(|ui| {
                let (status_text, status_color) = if state.paired && state.streaming {
                    (t!("status.live").to_string(), egui::Color32::GREEN)
                } else if state.paired {
                    (t!("status.connected").to_string(), egui::Color32::from_rgb(100, 200, 255))
                } else if state.pairing_active {
                    (t!("status.searching").to_string(), egui::Color32::YELLOW)
                } else {
                    (t!("status.ready").to_string(), egui::Color32::GRAY)
                };

                ui.colored_label(status_color, "●");
                ui.strong(status_text);

                if let Some(ip) = &state.phone_ip {
                    ui.add_space(10.0);
                    ui.label(t!("labels.ip", ip = ip.clone()));
                }
            });

            ui.add_space(10.0);

            if !state.paired {
                // IP giriş alanı (sadece arama başlamamışken düzenlenebilir)
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Phone IP (192.168.1.");
                    let editable = !state.pairing_active;
                    let mut octet = state.phone_ip_last_octet.clone();
                    let resp = ui.add_enabled(
                        editable,
                        egui::TextEdit::singleline(&mut octet)
                            .desired_width(60.0)
                            .hint_text("108"),
                    );
                    if resp.changed() {
                        let filtered: String = octet.chars().filter(|c| c.is_ascii_digit()).take(3).collect();
                        if filtered != state.phone_ip_last_octet {
                            state.phone_ip_last_octet = filtered.clone();
                            crate::state::save_last_octet(&filtered);
                        }
                    }
                    ui.label(")");
                });
                ui.add_space(6.0);
                let button_text = if state.pairing_active {
                    t!("buttons.stop_search").to_string()
                } else {
                    t!("buttons.find_phone").to_string()
                };
                let color = if state.pairing_active {
                    egui::Color32::from_rgb(200, 50, 50)
                } else {
                    egui::Color32::from_rgb(50, 100, 200)
                };

                if ui.add(
                    egui::Button::new(button_text)
                        .fill(color)
                        .min_size(egui::Vec2::new(ui.available_width(), 40.0))
                ).clicked() {
                    state.pairing_active = !state.pairing_active;
                    if state.pairing_active {
                        net::start_pairing(self.state.clone());
                        let msg = t!("logs.search_started");
                        state.add_log(&msg);
                    }
                }
            } else {
                if ui.add(
                    egui::Button::new(t!("buttons.disconnect").to_string())
                        .fill(egui::Color32::from_rgb(200, 50, 50))
                        .min_size(egui::Vec2::new(ui.available_width(), 40.0))
                ).clicked() {
                    if let Some(ip) = &state.phone_ip {
                        net::send_disconnect_to_phone(ip.clone());
                    }
                    state.paired = false;
                    state.streaming = false;
                    state.pairing_active = false;
                    let msg = t!("logs.disconnected");
                    state.add_log(&msg);
                }
            }

            ui.add_space(10.0);
            ui.separator();

            ui.label(t!("labels.quality"));

            let points: PlotPoints = state.latency_history.iter().enumerate()
                .map(|(i, &lat)| [i as f64, lat])
                .collect();

            let last_lat = state.last_latency.unwrap_or(0);
            let line_color = if last_lat > 80 {
                egui::Color32::from_rgb(255, 100, 100)
            } else {
                egui::Color32::from_rgb(100, 200, 100)
            };

            Plot::new("latency_plot")
                .view_aspect(2.5)
                .include_y(0.0)
                .include_y(100.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new(points).color(line_color).width(2.0));
                });

            ui.add_space(5.0);

            ui.horizontal(|ui| {
                ui.label(t!("labels.latency", ms = last_lat));

                ui.add_space(20.0);

                ui.label(t!("labels.microphone"));
                let mic_ready = audio::check_virtual_mic();
                ui.colored_label(
                    if mic_ready { egui::Color32::GREEN } else { egui::Color32::RED },
                    if mic_ready {
                        t!("labels.mic_ready").to_string()
                    } else {
                        t!("labels.mic_error").to_string()
                    }
                );
            });

            ui.separator();
            ui.label(t!("labels.logs"));

            let mut full_log = state.logs.join("\n");
            egui::ScrollArea::vertical()
                .max_height(100.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut full_log)
                            .desired_width(ui.available_width())
                            .font(egui::TextStyle::Monospace)
                            .interactive(false)
                    );
                });
        });
    }
}

fn main() -> eframe::Result<()> {
    let locale = sys_locale::get_locale().unwrap_or_else(|| "en".to_string());
    let lang = locale.split('-').next().unwrap_or("en");
    rust_i18n::set_locale(lang);
    println!("UI language: {}", lang);

    let _ = audio::ensure_virtual_mic();

    let app = MangeoMicApp::default();
    {
        let mut st = app.state.lock().unwrap();
        let msg = t!("logs.ready");
        st.add_log(&msg);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([450.0, 600.0])
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "MangeoMic Desktop",
        options,
        Box::new(|_cc| Box::new(app)),
    )
}       