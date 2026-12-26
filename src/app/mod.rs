//! The window: the rail, the top bar and which page shows.

pub mod map;
pub mod net;
pub mod overlay;
pub mod pages;
pub mod race;
pub mod settings;
pub mod sound;
pub mod study;
pub mod theme;
pub mod tracks;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use crate::engine::Engine;
use crate::lap::{self, Lap};
use crate::track;
use net::Shared;
use settings::Settings;
use theme::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Live,
    Map,
    Race,
    Laps,
    Corners,
    Tyres,
    Tracks,
    Engineer,
    Setup,
    Overlay,
    Connect,
    Settings,
}

const PAGES: [(Page, &str); 12] = [
    (Page::Live, "Live"), (Page::Map, "Map"), (Page::Race, "Race"), (Page::Laps, "Laps"), (Page::Corners, "Corners"), (Page::Tyres, "Tyres"), (Page::Tracks, "Tracks"),
    (Page::Engineer, "Engineer"), (Page::Setup, "Setup"), (Page::Overlay, "Overlay"), (Page::Connect, "Connect"), (Page::Settings, "Settings"),
];

/// A lap, whatever its place in the list becomes.
pub type Key = (u64, u8);

pub fn key(lap: &Lap) -> Key {
    (lap.meta.session, lap.meta.lap)
}

pub struct App {
    pub shared: Arc<Shared>,
    pub dir: PathBuf,
    pub page: Page,
    /// The saved lap playing on the Map and Overlay pages while nobody drives.
    pub played: Option<Key>,
    pub ms: f32,
    pub playing: bool,
    /// The two laps on the Laps page, None for the newest and the best.
    pub a: Option<Key>,
    pub b: Option<Key>,
    /// The session on the Race page, None for the newest.
    pub session: Option<u64>,
    pub charts: usize,
    /// The stretch the charts show, in metres.
    pub range: Option<(f32, f32)>,
    pub cursor: Option<f32>,
    pub corner: usize,
    pub map_view: map::Look,
    /// Line to drive, best lap, rival, own line, friend.
    pub layers: [bool; 5],
    pub wheel: usize,
    pub measure: usize,
    /// A file dialog or an import running on its own thread, and what it last said.
    pub said: Arc<Mutex<(String, bool)>>,
    /// What was shown last at the bottom of the window, and since when.
    shown: (String, Option<Instant>),
    pub busy: Arc<std::sync::atomic::AtomicBool>,
    pub sure: Option<Key>,
    /// A file job finished: read maps and laps again.
    pub reload: Arc<std::sync::atomic::AtomicBool>,
    /// Maps already read, for the Settings page.
    /// Every lap's headline, as of this version of the open track.
    history: (u64, Vec<lap::Meta>),
    maps: std::cell::RefCell<std::collections::HashMap<i32, Option<Arc<track::Shape>>>>,
    port: String,
    saved: Settings,
    last_save: Instant,
    shots: Option<Shots>,
}

/// Test runs only: goes through the pages, keeps a picture of each and closes.
struct Shots {
    folder: PathBuf,
    list: Vec<Page>,
    frames: u32,
    asked: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, shared: Arc<Shared>, dir: PathBuf) -> Self {
        fonts(&cc.egui_ctx);
        style(&cc.egui_ctx);
        let saved = shared.settings.lock().unwrap().clone();
        let shots = std::env::var_os("TELEMETRALISE_SHOTS").map(|folder| {
            let only = std::env::var("TELEMETRALISE_PAGES").unwrap_or_default().to_lowercase();
            Shots { folder: folder.into(), list: PAGES.iter().filter(|(_, n)| only.is_empty() || only.contains(&n.to_lowercase())).map(|p| p.0).collect(), frames: 0, asked: false }
        });
        Self {
            shared, dir, page: shots.as_ref().map_or(Page::Live, |s| s.list[0]), played: None, ms: if shots.is_some() { 22_000.0 } else { 0.0 }, playing: false, a: None, b: None, session: None, charts: 0, range: None, cursor: None,
            corner: 0, map_view: map::Look::Behind, layers: [true; 5], wheel: 2, measure: 0, said: Arc::default(), shown: Default::default(), busy: Arc::default(), sure: None, reload: Arc::default(), maps: Default::default(), history: Default::default(),
            port: saved.port.to_string(), saved, last_save: Instant::now(), shots,
        }
    }

    pub fn tell(&self, words: impl Into<String>, good: bool) {
        *self.said.lock().unwrap() = (words.into(), good);
    }

    fn map_of(&self, id: i32) -> Option<Arc<track::Shape>> {
        self.maps.borrow_mut().entry(id).or_insert_with(|| track::load(&self.dir, id).map(Arc::new)).clone()
    }

    /// The lap to play back: the chosen one, else the newest.
    pub fn play_lap<'a>(&self, e: &'a Engine) -> Option<&'a Lap> {
        self.played.and_then(|k| e.study.laps.iter().find(|l| key(l) == k)).or(e.study.laps.last())
    }

    /// Play, the position in the lap, and which lap.
    pub fn play_bar(&mut self, ui: &mut Ui, rect: Rect, e: &Engine) {
        let Some(lap) = self.play_lap(e) else { return };
        let (total, now) = (lap.meta.ms as f32, key(lap));
        if self.playing {
            self.ms += ui.input(|i| i.stable_dt).min(0.1) * 1000.0;
            if self.ms >= total { self.ms = 0.0; }
            ui.ctx().request_repaint();
        }
        card(ui, rect, "", |ui| {
            ui.horizontal_centered(|ui| {
                if chip(ui, if self.playing { "Pause" } else { "Play" }, false) { self.playing = !self.playing; }
                egui::ComboBox::from_id_salt("played").selected_text(lap_label(lap)).width(210.0).show_ui(ui, |ui| {
                    for l in e.study.laps.iter().rev().take(60) {
                        if ui.selectable_label(key(l) == now, lap_label(l)).clicked() { self.played = Some(key(l)); }
                    }
                });
                ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(80.0);
                ui.add(egui::Slider::new(&mut self.ms, 0.0..=total).show_value(false).trailing_fill(true));
                ui.label(egui::RichText::new(clock(self.ms)).font(bold(13.5)));
            });
        });
    }

    fn rail(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        ui.painter().rect_filled(r, 0.0, RAIL);
        ui.painter().line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, LINE));
        let logo = Rect::from_center_size(Pos2::new(r.center().x, r.top() + 32.0), Vec2::splat(40.0));
        // The same mark as tools/make_icon.py, without its tile: the rail is already near-black.
        let at = |x: f32, y: f32| logo.center() + Vec2::new(x - 51.5, y - 52.0) * 0.5;
        let pulse = [(15.0, 56.0), (31.0, 56.0), (42.0, 26.0), (55.0, 78.0), (64.0, 56.0), (66.0, 56.0)].map(|(x, y)| at(x, y));
        ui.painter().add(Shape::line(pulse.to_vec(), Stroke::new(5.0, Color32::WHITE)));
        for p in [pulse[0], pulse[5]] { ui.painter().circle_filled(p, 2.5, Color32::WHITE); }
        ui.painter().circle_filled(at(84.0, 56.0), 4.25, Color32::from_rgb(200, 245, 60));
        let step = ((r.height() - 90.0) / 12.6).clamp(40.0, 60.0);
        for (i, (page, name)) in PAGES.iter().enumerate() {
            let y = if i >= 10 { r.bottom() - step * (12 - i) as f32 - 6.0 } else { r.top() + 68.0 + step * i as f32 + if i >= 7 { 12.0 } else { 0.0 } };
            if i == 7 {
                ui.painter().line_segment([Pos2::new(r.left() + 20.0, y - 6.0), Pos2::new(r.right() - 20.0, y - 6.0)], Stroke::new(1.0, LINE));
            }
            let b = Rect::from_min_size(Pos2::new(r.left() + 6.0, y), Vec2::new(r.width() - 12.0, step - 4.0));
            let response = ui.interact(b, ui.id().with(name), Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, self.page == *page, *name));
            let on = self.page == *page;
            let ink = if on { GOOD } else if response.hovered() || response.has_focus() { INK } else { DIM };
            if on || response.hovered() {
                ui.painter().rect_filled(b, 10.0, if on { RAISE } else { PANEL });
            }
            if on {
                ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left(), b.top() + 9.0), Vec2::new(3.0, b.height() - 18.0)), CornerRadius::same(2), GOOD);
            }
            icon(ui, b.center() - Vec2::new(0.0, 8.0), *page, ink);
            ui.painter().text(Pos2::new(b.center().x, b.bottom() - 5.0), Align2::CENTER_BOTTOM, *name, bold(12.0), ink);
            if response.clicked() { self.page = *page; }
        }
    }

    fn top(&mut self, ui: &mut Ui, e: &mut Engine) {
        let r = ui.max_rect();
        ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, LINE));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(16.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let ui = &mut inner;
        ui.label(egui::RichText::new(PAGES.iter().find(|p| p.0 == self.page).unwrap().1).font(head(21.0)));
        ui.add_space(6.0);
        // Any track with laps can be looked at while nobody drives.
        let name = e.track.map_or("No track yet".into(), track::name);
        if e.driving() {
            ui.label(egui::RichText::new(name).font(bold(14.0)).color(DIM));
        } else {
            egui::ComboBox::from_id_salt("track").selected_text(name).width(170.0).show_ui(ui, |ui| {
                for t in lap::tracks(&self.dir) {
                    if ui.selectable_label(e.track == Some(t), track::name(t)).clicked() {
                        self.look_at(e, t);
                    }
                }
            });
        }
        let tag = |ui: &mut Ui, words: String, ink: Color32| {
            let galley = ui.painter().layout_no_wrap(words, bold(13.0), ink);
            let (r, _) = ui.allocate_exact_size(galley.size() + Vec2::new(20.0, 12.0), Sense::hover());
            ui.painter().rect_filled(r, 9.0, RAISE);
            ui.painter().galley(r.min + Vec2::new(10.0, 6.0), galley, ink);
        };
        if let Some(l) = e.lap.as_ref().filter(|_| e.driving()) {
            tag(ui, if e.session.total_laps > 1 { format!("Lap {} / {}", l.lap, e.session.total_laps) } else { format!("Lap {}", l.lap) }, INK);
        }
        if let Some(best) = e.study.best_lap() {
            tag(ui, format!("Best {}", clock(best.meta.ms as f32)), OTHER);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (words, ink) = if e.connected() { ("Connected", GOOD) } else { ("Waiting for the game", DIM) };
            tag(ui, words.into(), ink);
        });
    }

    /// Opens another track's laps. While driving, the game says which one it is.
    pub fn look_at(&mut self, e: &mut Engine, track: i32) {
        if !e.driving() && e.track != Some(track) {
            e.open_track(track);
            (self.a, self.b, self.session, self.played, self.range, self.cursor, self.corner) = (None, None, None, None, None, None, 0);
        }
    }

    /// The outcome of a file job, at the bottom of whatever page is open, for 8 seconds.
    fn message(&mut self, ctx: &egui::Context) {
        let (words, good) = self.said.lock().unwrap().clone();
        if words != self.shown.0 {
            self.shown = (words, Some(Instant::now()));
        }
        if self.page == Page::Settings || self.shown.0.is_empty() || self.shown.1.is_none_or(|t| t.elapsed().as_secs() >= 8) { return }
        egui::Area::new("message".into()).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -24.0]).order(egui::Order::Foreground).interactable(false).show(ctx, |ui| {
            egui::Frame::new().fill(RAIL).stroke(Stroke::new(1.0, if good { GOOD } else { BAD })).corner_radius(10).inner_margin(14).show(ui, |ui| {
                ui.set_max_width(620.0);
                ui.label(egui::RichText::new(&self.shown.0).font(bold(14.0)).color(INK));
            });
        });
    }

    fn take_shots(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.shots else { return };
        // TELEMETRALISE_WAIT: seconds before the first picture, for the live page.
        let wait = std::env::var("TELEMETRALISE_WAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        if ctx.input(|i| i.time) < wait { return }
        ctx.request_repaint();
        s.frames += 1;
        let taken = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(image) = taken {
            let [w, h] = image.size;
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            out.extend(image.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]));
            let _ = std::fs::create_dir_all(&s.folder);
            let _ = std::fs::write(s.folder.join(format!("{:?}.ppm", s.list[0])), out);
            s.list.remove(0);
            (s.frames, s.asked) = (0, false);
            match s.list.first() {
                Some(next) => self.page = *next,
                None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        } else if s.frames > 6 && !s.asked {
            s.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let shared = self.shared.clone();
        let before = shared.settings.lock().unwrap().clone();
        let mut s = before.clone();
        {
            let mut engine = shared.engine.lock().unwrap();
            let e = &mut *engine;
            self.take_changes(e);
            egui::Panel::left("rail").exact_size(82.0).resizable(false).frame(egui::Frame::NONE).show(ui, |ui| self.rail(ui));
            egui::Panel::top("top").exact_size(56.0).frame(egui::Frame::NONE).show(ui, |ui| self.top(ui, e));
            egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(14).fill(BG)).show(ui, |ui| match self.page {
                Page::Live => self.live(ui, e),
                Page::Map => self.map(ui, e),
                Page::Race => self.race(ui, e),
                Page::Laps => self.laps(ui, e),
                Page::Corners => self.corners(ui, e),
                Page::Tyres => self.tyres(ui, e),
                Page::Tracks => self.tracks_page(ui, e),
                Page::Engineer => self.engineer(ui, e),
                Page::Setup => self.setup(ui, e),
                Page::Overlay => self.overlay(ui, e, &mut s),
                Page::Connect => self.connect(ui, e, &mut s),
                Page::Settings => self.settings(ui, e, &mut s),
            });
        }
        if s != before {
            *shared.settings.lock().unwrap() = s;
        }
        if self.last_save.elapsed() > Duration::from_secs(1) {
            self.last_save = Instant::now();
            let now = shared.settings.lock().unwrap().clone();
            if now != self.saved {
                now.save(&self.dir);
                self.saved = now;
            }
        }
        self.message(&ctx);
        self.take_shots(&ctx);
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.shared.settings.lock().unwrap().save(&self.dir);
    }
}

pub fn lap_label(l: &Lap) -> String {
    format!("Lap {}, {} {}", l.meta.lap, clock(l.meta.ms as f32), if l.meta.pit { "(pit)" } else if l.meta.valid { "" } else { "(deleted)" })
}

/// Small line drawings, so no icon font is needed.
fn icon(ui: &Ui, c: Pos2, page: Page, ink: Color32) {
    let p = ui.painter();
    let s = Stroke::new(1.7, ink);
    let line = |points: &[(f32, f32)]| { p.add(Shape::line(points.iter().map(|(x, y)| c + Vec2::new(*x, *y)).collect(), s)); };
    let ring = |x: f32, y: f32, r: f32| { p.circle_stroke(c + Vec2::new(x, y), r, s); };
    match page {
        Page::Live => {
            let arc: Vec<(f32, f32)> = (0..=16).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0); (a.cos() * 8.5, a.sin() * 8.5 + 4.0) }).collect();
            line(&arc);
            line(&[(0.0, 4.0), (4.5, -1.5)]);
        }
        Page::Map => { line(&[(-9.0, -5.0), (-3.0, -7.0), (3.0, -5.0), (9.0, -7.0), (9.0, 6.0), (3.0, 8.0), (-3.0, 6.0), (-9.0, 8.0), (-9.0, -5.0)]); line(&[(-3.0, -7.0), (-3.0, 6.0)]); line(&[(3.0, -5.0), (3.0, 8.0)]); }
        Page::Race => { line(&[(-6.0, 9.0), (-6.0, -8.0), (7.0, -8.0), (4.0, -3.5), (7.0, 1.0), (-6.0, 1.0)]); }
        Page::Laps => { line(&[(-8.0, -8.0), (-8.0, 8.0), (8.0, 8.0)]); line(&[(-5.0, 4.0), (-1.0, -2.0), (2.0, 1.0), (7.0, -6.0)]); }
        Page::Corners => { line(&[(-6.0, 8.0), (-6.0, 0.0), (-4.0, -4.0), (0.0, -6.0), (7.0, -6.0)]); line(&[(3.5, -9.5), (7.5, -6.0), (3.5, -2.5)]); }
        Page::Tyres => { ring(0.0, 0.0, 8.5); ring(0.0, 0.0, 3.5); }
        Page::Tracks => { line(&[(-8.0, 5.0), (-8.0, -2.0), (-4.0, -7.0), (1.0, -5.0), (3.0, -1.0), (8.0, -1.0), (8.0, 4.0), (4.0, 7.0), (-5.0, 8.0), (-8.0, 5.0)]); }
        Page::Engineer => { line(&[(-8.0, 4.0), (-8.0, -1.0), (-5.5, -6.5), (0.0, -8.5), (5.5, -6.5), (8.0, -1.0), (8.0, 4.0)]); ring(-7.0, 4.5, 2.4); ring(7.0, 4.5, 2.4); }
        Page::Setup => { for (x, y) in [(-6.0, 3.0), (0.0, -3.0), (6.0, 1.0)] { line(&[(x, -8.0), (x, y - 2.5)]); line(&[(x, y + 2.5), (x, 8.0)]); ring(x, y, 2.5); } }
        Page::Overlay => { line(&[(-9.0, -7.0), (9.0, -7.0), (9.0, 6.0), (-9.0, 6.0), (-9.0, -7.0)]); line(&[(-6.0, 3.0), (-3.0, -2.0), (0.0, 1.0), (3.0, -2.0)]); line(&[(-4.0, 9.0), (4.0, 9.0)]); }
        Page::Connect => { line(&[(-3.0, -9.0), (-3.0, -4.0)]); line(&[(3.0, -9.0), (3.0, -4.0)]); line(&[(-6.0, -4.0), (6.0, -4.0), (6.0, 0.0), (3.0, 4.0), (-3.0, 4.0), (-6.0, 0.0), (-6.0, -4.0)]); line(&[(0.0, 4.0), (0.0, 9.0)]); }
        Page::Settings => { line(&[(-8.0, -4.0), (1.0, -4.0)]); ring(4.0, -4.0, 2.8); line(&[(7.0, -4.0), (8.5, -4.0)]); line(&[(-8.0, 4.0), (-6.5, 4.0)]); ring(-3.5, 4.0, 2.8); line(&[(-0.5, 4.0), (8.0, 4.0)]); }
    }
}
