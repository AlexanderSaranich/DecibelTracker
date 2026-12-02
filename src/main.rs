//! Decibel Tracker: live microphone sound level meter with a graded decibel
//! scale and an "About Decibels" reference.

mod audio;
mod levels;

use std::collections::VecDeque;
use std::time::Instant;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2,
};

use audio::{AudioInput, amplitude_to_dbfs, time_weight};
use levels::{EXAMPLES, GRADES, closest_example, grade_for, safe_exposure};

/// Lowest / highest value drawn on the graded scale.
const SCALE_MIN: f32 = 0.0;
const SCALE_MAX: f32 = 140.0;
/// Seconds of history kept for the graph.
const HISTORY_SECS: f64 = 30.0;
/// How long the peak marker holds before falling.
const PEAK_HOLD_SECS: f32 = 2.0;

#[derive(PartialEq, Clone, Copy)]
enum Response {
    Fast,
    Slow,
}

impl Response {
    fn tau(self) -> f32 {
        match self {
            Response::Fast => 0.125,
            Response::Slow => 1.0,
        }
    }
}

struct App {
    audio: Option<AudioInput>,
    audio_error: Option<String>,
    devices: Vec<String>,
    selected_device: Option<String>,

    /// Added to dBFS to estimate dB SPL. Depends on mic and gain.
    calibration: f32,
    response: Response,

    level_db: f32,
    peak_db: f32,
    peak_age: f32,
    min_db: f32,
    max_db: f32,
    energy_sum: f64,
    energy_secs: f64,

    history: VecDeque<(f64, f32)>,
    start: Instant,
    last_frame: Instant,

    show_about: bool,
    show_settings: bool,
}

impl App {
    fn new() -> Self {
        let now = Instant::now();
        let mut app = Self {
            audio: None,
            audio_error: None,
            devices: audio::list_input_devices(),
            selected_device: None,
            calibration: 100.0,
            response: Response::Fast,
            level_db: SCALE_MIN,
            peak_db: SCALE_MIN,
            peak_age: 0.0,
            min_db: f32::INFINITY,
            max_db: f32::NEG_INFINITY,
            energy_sum: 0.0,
            energy_secs: 0.0,
            history: VecDeque::new(),
            start: now,
            last_frame: now,
            show_about: std::env::args().any(|a| a == "--about"),
            show_settings: false,
        };
        app.open_device();
        app
    }

    fn open_device(&mut self) {
        self.audio = None;
        match AudioInput::open(self.selected_device.as_deref()) {
            Ok(a) => {
                self.audio = Some(a);
                self.audio_error = None;
            }
            Err(e) => self.audio_error = Some(e),
        }
        self.reset_stats();
    }

    fn reset_stats(&mut self) {
        self.min_db = f32::INFINITY;
        self.max_db = f32::NEG_INFINITY;
        self.energy_sum = 0.0;
        self.energy_secs = 0.0;
        self.peak_db = SCALE_MIN;
        self.history.clear();
    }

    /// Pulls new audio, updates the smoothed level and statistics.
    fn update_levels(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.5);
        self.last_frame = now;

        let Some(block) = self.audio.as_ref().and_then(|a| a.take_block()) else {
            return;
        };
        let instant_db = (amplitude_to_dbfs(block.rms) + self.calibration).max(SCALE_MIN);
        self.level_db = time_weight(self.level_db, instant_db, dt, self.response.tau());

        // Peak hold.
        self.peak_age += dt;
        if self.level_db >= self.peak_db {
            self.peak_db = self.level_db;
            self.peak_age = 0.0;
        } else if self.peak_age > PEAK_HOLD_SECS {
            self.peak_db = (self.peak_db - 20.0 * dt).max(self.level_db);
        }

        // Session statistics (average is energy-based, i.e. Leq).
        self.min_db = self.min_db.min(self.level_db);
        self.max_db = self.max_db.max(self.level_db);
        self.energy_sum += 10f64.powf(instant_db as f64 / 10.0) * dt as f64;
        self.energy_secs += dt as f64;

        let t = now.duration_since(self.start).as_secs_f64();
        self.history.push_back((t, self.level_db));
        while self.history.front().is_some_and(|(ht, _)| t - ht > HISTORY_SECS) {
            self.history.pop_front();
        }
    }

    fn leq(&self) -> Option<f32> {
        (self.energy_secs > 0.0)
            .then(|| (10.0 * (self.energy_sum / self.energy_secs).log10()) as f32)
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_levels();
        ctx.request_repaint();

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Reset statistics").clicked() {
                        self.reset_stats();
                        ui.close_menu();
                    }
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Settings", |ui| {
                    if ui.button("Microphone & calibration…").clicked() {
                        self.show_settings = true;
                        ui.close_menu();
                    }
                });
                ui.menu_button("About Decibels", |ui| {
                    if ui.button("Common decibel levels…").clicked() {
                        self.show_about = true;
                        ui.close_menu();
                    }
                });
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| match (&self.audio, &self.audio_error) {
                (Some(a), _) => {
                    ui.label(format!("🎤 {}  ·  {} Hz", a.device_name, a.sample_rate));
                    ui.separator();
                    ui.label(format!("Calibration offset: +{:.0} dB", self.calibration));
                }
                (None, Some(e)) => {
                    ui.colored_label(Color32::from_rgb(230, 80, 70), format!("⚠ {e}"));
                }
                _ => {
                    ui.label("No input");
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                draw_grade_scale(ui, self.level_db, self.peak_db);
                ui.add_space(16.0);
                ui.vertical(|ui| self.readout(ui));
            });
        });

        self.settings_window(ctx);
        about_window(ctx, &mut self.show_about);
    }
}

impl App {
    fn readout(&mut self, ui: &mut egui::Ui) {
        let grade = grade_for(self.level_db);
        ui.label(RichText::new("Current level").size(16.0).weak());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:.1}", self.level_db))
                    .size(72.0)
                    .strong()
                    .color(grade.color),
            );
            ui.label(RichText::new("dB").size(28.0).color(grade.color));
        });
        ui.label(RichText::new(grade.label).size(26.0).strong().color(grade.color));
        ui.label(grade.description);
        ui.add_space(6.0);

        let example = closest_example(self.level_db);
        ui.label(format!("Comparable to: {} (~{:.0} dB)", example.sound, example.db));
        if let Some(t) = safe_exposure(self.level_db) {
            ui.colored_label(
                Color32::from_rgb(245, 140, 40),
                format!("Recommended max daily exposure at this level: {t}"),
            );
        }
        ui.add_space(10.0);

        let fmt = |v: f32| if v.is_finite() { format!("{v:.1} dB") } else { "—".into() };
        egui::Grid::new("stats").num_columns(4).spacing([24.0, 4.0]).show(ui, |ui| {
            ui.label(RichText::new("Peak").weak());
            ui.label(RichText::new("Min").weak());
            ui.label(RichText::new("Max").weak());
            ui.label(RichText::new("Average (Leq)").weak());
            ui.end_row();
            ui.strong(fmt(self.peak_db));
            ui.strong(fmt(self.min_db));
            ui.strong(fmt(self.max_db));
            ui.strong(fmt(self.leq().unwrap_or(f32::NAN)));
            ui.end_row();
        });
        if ui.small_button("Reset statistics").clicked() {
            self.reset_stats();
        }
        ui.add_space(10.0);

        ui.label(RichText::new(format!("Last {HISTORY_SECS:.0} seconds")).weak());
        draw_history(ui, &self.history);
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        let mut reopen = false;
        egui::Window::new("Settings")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("Microphone");
                let current = self
                    .selected_device
                    .clone()
                    .unwrap_or_else(|| "System default".into());
                egui::ComboBox::from_id_salt("device")
                    .selected_text(current)
                    .width(320.0)
                    .show_ui(ui, |ui| {
                        reopen |= ui
                            .selectable_value(&mut self.selected_device, None, "System default")
                            .clicked();
                        for d in self.devices.clone() {
                            reopen |= ui
                                .selectable_value(&mut self.selected_device, Some(d.clone()), d)
                                .clicked();
                        }
                    });
                if ui.button("Refresh device list").clicked() {
                    self.devices = audio::list_input_devices();
                }

                ui.separator();
                ui.heading("Response");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.response, Response::Fast, "Fast (125 ms)");
                    ui.radio_value(&mut self.response, Response::Slow, "Slow (1 s)");
                });

                ui.separator();
                ui.heading("Calibration");
                ui.add(
                    egui::Slider::new(&mut self.calibration, 60.0..=140.0)
                        .text("dB offset")
                        .step_by(0.5),
                );
                ui.label(
                    "Microphones report levels relative to their own maximum (dBFS), \
                     not true sound pressure. The offset converts that into an estimated \
                     dB SPL. To calibrate, compare against a real sound level meter (or a \
                     known source) and adjust until both read the same.",
                );
            });
        self.show_settings = open;
        if reopen {
            self.open_device();
        }
    }
}

/// Vertical meter with coloured grade bands, ticks, the live level and a
/// peak-hold marker.
fn draw_grade_scale(ui: &mut egui::Ui, level: f32, peak: f32) {
    let height = ui.available_height().max(300.0);
    let (resp, painter) = ui.allocate_painter(Vec2::new(250.0, height), Sense::hover());
    let r = resp.rect.shrink2(Vec2::new(4.0, 20.0));
    let visuals = ui.visuals();
    let text_color = visuals.text_color();

    let bar = Rect::from_min_max(
        Pos2::new(r.left() + 40.0, r.top()),
        Pos2::new(r.left() + 90.0, r.bottom()),
    );
    let y_of = |db: f32| {
        let t = ((db - SCALE_MIN) / (SCALE_MAX - SCALE_MIN)).clamp(0.0, 1.0);
        bar.bottom() - t * bar.height()
    };

    painter.rect_filled(bar, 6.0, visuals.extreme_bg_color);

    // Bands: dim background, bright fill up to the current level.
    for (i, g) in GRADES.iter().enumerate() {
        let hi = GRADES.get(i + 1).map_or(SCALE_MAX, |n| n.min_db);
        let band = Rect::from_x_y_ranges(bar.x_range(), y_of(hi)..=y_of(g.min_db));
        painter.rect_filled(band, 0.0, g.color.gamma_multiply(0.22));
        if level > g.min_db {
            let filled = Rect::from_x_y_ranges(bar.x_range(), y_of(hi.min(level))..=y_of(g.min_db));
            painter.rect_filled(filled, 0.0, g.color);
        }
        // Band label to the right of the bar.
        let mid = (y_of(hi) + y_of(g.min_db)) / 2.0;
        painter.text(
            Pos2::new(bar.right() + 32.0, mid),
            Align2::LEFT_CENTER,
            g.label,
            FontId::proportional(14.0),
            if level >= g.min_db && level < hi { g.color } else { text_color },
        );
        painter.line_segment(
            [Pos2::new(bar.right() + 26.0, y_of(hi)), Pos2::new(bar.right() + 26.0, y_of(g.min_db))],
            stroke(3.0, g.color),
        );
    }

    // Ticks every 10 dB.
    let mut db = SCALE_MIN;
    while db <= SCALE_MAX {
        let y = y_of(db);
        painter.line_segment(
            [Pos2::new(bar.left() - 8.0, y), Pos2::new(bar.left(), y)],
            stroke(1.0, text_color),
        );
        painter.text(
            Pos2::new(bar.left() - 11.0, y),
            Align2::RIGHT_CENTER,
            format!("{db:.0}"),
            FontId::monospace(12.0),
            text_color,
        );
        db += 10.0;
    }

    // Current level pointer.
    let y = y_of(level);
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(bar.right() + 2.0, y),
            Pos2::new(bar.right() + 14.0, y - 7.0),
            Pos2::new(bar.right() + 14.0, y + 7.0),
        ],
        grade_for(level).color,
        stroke(1.0, text_color),
    ));
    // Peak hold line.
    let py = y_of(peak);
    painter.line_segment(
        [Pos2::new(bar.left(), py), Pos2::new(bar.right(), py)],
        stroke(2.0, text_color),
    );
    painter.rect_stroke(bar, 6.0, stroke(1.0, visuals.widgets.noninteractive.bg_stroke.color));
    painter.text(
        Pos2::new(bar.center().x, r.top() - 2.0),
        Align2::CENTER_BOTTOM,
        "dB",
        FontId::proportional(12.0),
        text_color,
    );
}

/// Scrolling line graph of recent levels, coloured by grade.
fn draw_history(ui: &mut egui::Ui, history: &VecDeque<(f64, f32)>) {
    let width = ui.available_width().max(200.0);
    let height = ui.available_height().clamp(120.0, 260.0);
    let (resp, painter) = ui.allocate_painter(Vec2::new(width, height), Sense::hover());
    let r = resp.rect;
    let visuals = ui.visuals();
    painter.rect_filled(r, 4.0, visuals.extreme_bg_color);

    let lo = 20.0f32;
    let hi = 130.0f32;
    let y_of = |db: f32| r.bottom() - ((db - lo) / (hi - lo)).clamp(0.0, 1.0) * r.height();

    for g in GRADES.iter().filter(|g| g.min_db > lo) {
        let y = y_of(g.min_db);
        painter.line_segment(
            [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
            stroke(1.0, g.color.gamma_multiply(0.4)),
        );
        painter.text(
            Pos2::new(r.left() + 4.0, y - 1.0),
            Align2::LEFT_BOTTOM,
            format!("{:.0}", g.min_db),
            FontId::monospace(10.0),
            g.color.gamma_multiply(0.8),
        );
    }

    let Some(&(t_end, _)) = history.back() else { return };
    let x_of = |t: f64| r.right() - ((t_end - t) / HISTORY_SECS) as f32 * r.width();
    let pts: Vec<(Pos2, f32)> = history.iter().map(|&(t, db)| (Pos2::new(x_of(t), y_of(db)), db)).collect();
    for w in pts.windows(2) {
        painter.line_segment([w[0].0, w[1].0], stroke(2.0, grade_for(w[1].1).color));
    }
}

fn about_window(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new("About Decibels")
        .open(open)
        .default_width(560.0)
        .default_height(520.0)
        .vscroll(true)
        .show(ctx, |ui| {
            ui.heading("What is a decibel?");
            ui.label(
                "The decibel (dB) measures sound intensity on a logarithmic scale. \
                 Every +10 dB means ten times more sound energy, and is heard as roughly \
                 twice as loud. A +3 dB change doubles the energy, which is just noticeable.",
            );
            ui.label(
                "Because the scale is logarithmic, 80 dB is not \"a bit louder\" than 60 dB: \
                 it carries 100 times the energy and sounds about four times as loud.",
            );
            ui.add_space(8.0);

            ui.heading("Common sounds");
            egui::Grid::new("examples")
                .striped(true)
                .num_columns(3)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    ui.strong("Level");
                    ui.strong("Everyday sound");
                    ui.strong("Notes");
                    ui.end_row();
                    for e in EXAMPLES {
                        let g = grade_for(e.db);
                        ui.label(RichText::new(format!("{:>3.0} dB", e.db)).monospace().strong().color(g.color));
                        ui.label(e.sound);
                        ui.label(RichText::new(e.note).weak());
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);

            ui.heading("Safe listening time");
            ui.label(
                "Recommended daily limits (NIOSH). Each +3 dB halves the safe time.",
            );
            egui::Grid::new("exposure").striped(true).num_columns(2).show(ui, |ui| {
                for db in [85.0, 88.0, 91.0, 94.0, 97.0, 100.0, 103.0, 106.0, 110.0] {
                    ui.label(RichText::new(format!("{db:.0} dB")).monospace().color(grade_for(db).color));
                    ui.label(safe_exposure(db).unwrap_or_default());
                    ui.end_row();
                }
            });
            ui.add_space(8.0);

            ui.heading("The grade scale in this app");
            for (i, g) in GRADES.iter().enumerate() {
                let range = match GRADES.get(i + 1) {
                    Some(n) => format!("{:.0}–{:.0} dB", g.min_db, n.min_db),
                    None => format!("{:.0}+ dB", g.min_db),
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("■").color(g.color));
                    ui.strong(format!("{} ({range})", g.label));
                    ui.label(g.description);
                });
            }
            ui.add_space(8.0);

            ui.heading("About this meter");
            ui.label(
                "Consumer microphones are not calibrated measurement instruments, and \
                 this app measures unweighted levels. Treat readings as estimates, typically \
                 within a few dB once calibrated (Settings → Microphone & calibration).",
            );
        });
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Decibel Tracker")
            .with_inner_size([900.0, 620.0])
            .with_min_inner_size([640.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Decibel Tracker",
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}

fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}
