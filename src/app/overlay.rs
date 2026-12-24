//! The panel over the game: what it shows, how it's drawn, and the little program that shows it.
//! It runs on its own so it keeps drawing while the main window is minimised. It only ever gets
//! numbers from the app; it never touches the game.

use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, ViewportCommand};
use serde::{Deserialize, Serialize};

use super::settings::{Overlay, Settings, Versus};
use super::theme::*;
use crate::engine::{Engine, Study};
use crate::lap::*;

const BACK: f32 = 260.0;
const AHEAD: f32 = 110.0;

/// The car at one moment: live, or a saved lap played back.
pub struct View<'a> {
    pub row: Row,
    pub metres: f32,
    pub trail: Trail<'a>,
}

pub enum Trail<'a> {
    Live(&'a [(f32, Row)]),
    Lap(&'a Lap),
}

impl<'a> View<'a> {
    pub fn live(engine: &'a Engine) -> Self {
        Self { row: *engine.now, metres: engine.metres.max(0.0), trail: Trail::Live(&engine.rows) }
    }

    pub fn of(lap: &'a Lap, ms: f32) -> Self {
        let metres = lap.metres_at(ms);
        let mut row = lap.row(metres);
        row[MS] = ms;
        Self { row, metres, trail: Trail::Lap(lap) }
    }

    /// The rows driven between two points, up to where the car is.
    pub fn driven(&self, from: f32, to: f32) -> Vec<(f32, Row)> {
        let to = to.min(self.metres);
        match self.trail {
            Trail::Live(rows) => {
                let a = rows.partition_point(|r| r.0 < from);
                rows[a..].iter().take_while(|r| r.0 <= to).copied().collect()
            }
            Trail::Lap(lap) => {
                let a = (from / STEP).ceil().max(0.0) as usize;
                let mut out: Vec<(f32, Row)> = (a..lap.data.len()).map(|i| (i as f32 * STEP, lap.data[i])).take_while(|r| r.0 <= to).collect();
                out.push((self.metres, self.row));
                out
            }
        }
    }
}

pub fn versus<'a>(study: &'a Study, versus: Versus) -> Option<(&'a Lap, &'static str)> {
    match versus {
        Versus::Best => study.best_lap().map(|l| (l, "best lap")),
        Versus::Line => study.guide.as_ref().map(|l| (l, "line to drive")),
        Versus::Rival => study.rival.as_ref().map(|l| (l, "rival")),
        Versus::Friend => study.friends.last().map(|l| (l, "your friend's lap")),
        Versus::Off => None,
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Corner {
    pub name: String,
    pub safe: f32,
    pub max: f32,
    pub speed: f32,
    pub done: bool,
    /// Metres to the braking point, below 0 once past it.
    pub brake_in: Option<f32>,
    pub says: String,
    /// 1 good, -1 bad.
    pub tone: i8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Frame {
    pub live: bool,
    /// Metres from the car, throttle, brake.
    pub mine: Vec<[f32; 3]>,
    pub other: Vec<[f32; 3]>,
    pub versus: String,
    pub throttle: f32,
    pub brake: f32,
    /// Throttle, brake, speed, gear of the other lap here.
    pub there: Option<[f32; 4]>,
    pub speed: f32,
    pub gear: i32,
    pub delta: Option<f32>,
    pub grip: Option<f32>,
    pub corner: Option<Corner>,
    /// Each wheel: heat inside, wear, and 0 gripping, 1 near the limit, 2 past it.
    pub wheels: [[f32; 3]; 4],
    pub look: Overlay,
}

pub fn frame(view: Option<&View>, study: &Study, settings: &Settings) -> Frame {
    let mut f = Frame { look: settings.overlay.clone(), ..Frame::default() };
    let Some(view) = view else { return f };
    let m = view.metres;
    f.live = true;
    f.mine = view.driven(m - BACK, m).iter().map(|(d, r)| [d - m, r[THR], r[BRK]]).collect();
    (f.throttle, f.brake, f.speed, f.gear) = (view.row[THR], view.row[BRK], view.row[SPEED], view.row[GEAR] as i32);
    if let Some((lap, name)) = versus(study, settings.versus) {
        let end = lap.meta.length - STEP;
        f.other = (0..).map(|i| (m - BACK).max(0.0) + i as f32 * STEP).take_while(|d| *d <= (m + AHEAD).min(end)).map(|d| [d - m, lap.at(THR, d), lap.at(BRK, d)]).collect();
        f.versus = name.into();
        f.there = Some([lap.at(THR, m), lap.at(BRK, m), lap.at(SPEED, m), lap.row(m)[GEAR]]);
        f.delta = Some((view.row[MS] - lap.at(MS, m)) / 1000.0);
    }
    f.grip = study.grip.as_ref().filter(|_| view.row[LOAD] > 0.0).map(|g| { let u = g.used(&view.row); u[0].max(u[1]) });
    f.corner = corner(view, study);
    f.wheels = std::array::from_fn(|w| [view.row[INNER_T + w], view.row[WEAR + w], match super::pages::wheel_state(&view.row, w).1 { BAD => 2.0, YELLOW => 1.0, _ => 0.0 }]);
    f
}

fn corner(view: &View, study: &Study) -> Option<Corner> {
    let m = view.metres;
    let known: Vec<_> = study.corners.iter().filter_map(|c| c.learned.as_ref().map(|l| (c, l))).collect();
    let wear = view.row[WEAR..WEAR + 4].iter().sum::<f32>() / 4.0;
    // Just been through it: say how it went until the next one needs its brakes.
    let passed = known.iter().position(|(_, l)| m > l.at + 25.0 && m < l.at + 165.0)
        .filter(|i| known.get(i + 1).is_none_or(|(_, n)| n.brake.unwrap_or(n.at) - m > 60.0));
    let i = passed.or_else(|| known.iter().position(|(_, l)| m <= l.at + 25.0)).unwrap_or(0);
    let (c, l) = known.get(i)?;
    let (safe, max) = l.now(study.wear_cost, wear);
    let (safe, max) = (safe.round(), max.round());
    let mut out = Corner { name: c.name.clone(), safe, max, speed: view.row[SPEED].round(), done: passed.is_some(), ..Corner::default() };
    if out.done {
        let slowest = view.driven(l.at - 90.0, l.at + 90.0).iter().map(|r| r.1[SPEED]).fold(f32::MAX, f32::min).round();
        if slowest == f32::MAX {
            return None;
        }
        out.speed = slowest;
        (out.says, out.tone) = if slowest > max { (format!("It held! New max {slowest:.0}"), 1) }
            else if slowest >= safe { (format!("Safe speed reached, {:.0} left", max - slowest), 1) }
            else { (format!("{:.0} km/h under your safe speed", safe - slowest), if safe - slowest > 4.0 { -1 } else { 0 }) };
    } else {
        let length = study.best_lap().map_or(0.0, |l| l.meta.length);
        out.brake_in = l.brake.map(|b| if b < m && m > l.at + 25.0 { b + length - m } else { b - m });
        out.says = if max > safe { format!("Up to {:.0} km/h left to find", max - safe) } else { "You are at the max here".into() };
    }
    Some(out)
}

const PARTS: [f32; 4] = [400.0, 210.0, 280.0, 190.0];
const HEIGHT: f32 = 176.0;
const PAD: f32 = 16.0;
const BETWEEN: f32 = 34.0;

fn parts(look: &Overlay) -> Vec<usize> {
    [look.inputs, look.speed, look.corner, look.tyres].iter().enumerate().filter(|(_, on)| **on).map(|x| x.0).collect()
}

/// How big the panel is before it's scaled.
pub fn size(look: &Overlay) -> Vec2 {
    let on = parts(look);
    if on.is_empty() {
        return Vec2::new(60.0, 30.0);
    }
    Vec2::new(on.iter().map(|i| PARTS[*i]).sum::<f32>() + BETWEEN * (on.len() - 1) as f32 + PAD * 2.0, HEIGHT)
}

/// Draws the panel with its corner at `at`, `s` times its size. The overlay window and the
/// preview in the app both use this.
pub fn paint(p: &Painter, at: Pos2, s: f32, f: &Frame) {
    let on = parts(&f.look);
    let whole = Rect::from_min_size(at, size(&f.look) * s);
    p.rect_filled(whole, 12.0 * s, Color32::from_black_alpha(0).lerp_to_gamma(Color32::from_rgba_unmultiplied(12, 14, 17, 255), (f.look.background / 100.0).clamp(0.0, 1.0)));
    if f.look.moving {
        p.rect_stroke(whole.shrink(1.0), 12.0 * s, Stroke::new(2.0, GOOD), egui::StrokeKind::Inside);
    }
    if on.is_empty() {
        return;
    }
    let mut x = at.x + PAD * s;
    for (n, part) in on.iter().enumerate() {
        if n > 0 {
            x += BETWEEN * s;
            let line = x - BETWEEN * s / 2.0;
            p.line_segment([Pos2::new(line, at.y + PAD * s), Pos2::new(line, whole.bottom() - PAD * s)], Stroke::new(1.0, Color32::from_white_alpha(36)));
        }
        let r = Rect::from_min_size(Pos2::new(x, at.y + 14.0 * s), Vec2::new(PARTS[*part], HEIGHT - 28.0) * s);
        match part {
            0 => inputs(p, r, s, f),
            1 => speed(p, r, s, f),
            2 => limit(p, r, s, f),
            _ => tyres(p, r, s, f),
        }
        x += PARTS[*part] * s;
    }
}

fn inputs(p: &Painter, r: Rect, s: f32, f: &Frame) {
    let chart = Rect::from_min_max(r.min, Pos2::new(r.right() - 64.0 * s, r.bottom() - 24.0 * s));
    let to = |d: f32, v: f32| Pos2::new(chart.left() + (d + BACK) / (BACK + AHEAD) * chart.width(), chart.bottom() - 2.0 * s - v.clamp(0.0, 100.0) / 100.0 * (chart.height() - 5.0 * s));
    let now = to(0.0, 0.0).x;
    p.rect_filled(chart, 3.0 * s, Color32::from_white_alpha(8));
    p.rect_filled(Rect::from_min_max(Pos2::new(now, chart.top()), chart.max), 0.0, Color32::from_white_alpha(12));
    for (k, colour) in [(1, GOOD), (2, BAD)] {
        let mut mesh = Mesh::default();
        for w in f.other.windows(2) {
            quad(&mut mesh, [to(w[0][0], w[0][k]), to(w[1][0], w[1][k]), Pos2::new(to(w[1][0], 0.0).x, chart.bottom()), Pos2::new(to(w[0][0], 0.0).x, chart.bottom())], colour.gamma_multiply(0.28));
        }
        p.add(Shape::mesh(mesh));
    }
    for (k, colour) in [(1, GOOD), (2, BAD)] {
        p.add(Shape::line(f.mine.iter().map(|v| to(v[0], v[k])).collect(), Stroke::new(3.0 * s, colour)));
    }
    p.line_segment([Pos2::new(now, chart.top()), Pos2::new(now, chart.bottom())], Stroke::new(2.0 * s, INK));
    for (n, (share, colour)) in [(f.throttle, GOOD), (f.brake, BAD)].into_iter().enumerate() {
        let b = Rect::from_min_size(Pos2::new(chart.right() + (10.0 + n as f32 * 30.0) * s, chart.top()), Vec2::new(24.0 * s, chart.height()));
        pillar(p, b, share / 100.0, colour);
        if let Some(there) = f.there {
            let y = b.bottom() - (there[n] / 100.0).clamp(0.02, 0.98) * b.height();
            p.line_segment([Pos2::new(b.left(), y), Pos2::new(b.right(), y)], Stroke::new(3.0 * s, INK));
        }
    }
    let words = if !f.live { "Waiting for the game".into() } else if f.versus.is_empty() { "Lines: you".into() } else { format!("Lines: you. Shaded: {} and what's next", f.versus) };
    p.text(r.left_bottom(), Align2::LEFT_BOTTOM, words, bold(12.5 * s), DIM);
}

fn speed(p: &Painter, r: Rect, s: f32, f: &Frame) {
    let gear = match f.gear { 0 => "N".into(), g if g < 0 => "R".into(), g => g.to_string() };
    p.text(Pos2::new(r.left() + 34.0 * s, r.center().y), Align2::CENTER_CENTER, gear, head(84.0 * s), INK);
    let x = r.left() + 84.0 * s;
    p.text(Pos2::new(x, r.top() + 12.0 * s), Align2::LEFT_TOP, format!("{:.0}", f.speed), head(42.0 * s), INK);
    p.text(Pos2::new(x, r.top() + 62.0 * s), Align2::LEFT_TOP, "km/h", bold(12.5 * s), DIM);
    if let Some(there) = f.there {
        let off = f.speed - there[2];
        p.text(Pos2::new(x, r.top() + 84.0 * s), Align2::LEFT_TOP, format!("{} km/h, gear {:.0}", signed(off, 0), there[3]), bold(14.0 * s), if off < -2.0 { BAD } else if off > 2.0 { GOOD } else { INK });
    }
    if let Some(d) = f.delta {
        p.text(Pos2::new(x, r.top() + 104.0 * s), Align2::LEFT_TOP, format!("{} s", signed(d, 2)), bold(16.0 * s), better(d));
    }
}

fn limit(p: &Painter, r: Rect, s: f32, f: &Frame) {
    let Some(c) = &f.corner else {
        p.text(r.min, Align2::LEFT_TOP, "Corner limit", bold(15.0 * s), INK);
        p.text(r.min + Vec2::new(0.0, 28.0 * s), Align2::LEFT_TOP, "Learning: drive two clean laps.", body(13.0 * s), DIM);
        return;
    };
    p.text(r.min, Align2::LEFT_TOP, &c.name, bold(15.0 * s), INK);
    if let Some(b) = c.brake_in.filter(|_| !c.done) {
        if b > 0.0 && b <= 400.0 {
            p.text(r.right_top(), Align2::RIGHT_TOP, format!("Brake in {:.0} m", (b / 10.0).ceil() * 10.0), bold(15.0 * s), YELLOW);
        } else if b <= 0.0 && c.speed > c.safe + 5.0 {
            p.text(r.right_top(), Align2::RIGHT_TOP, "Brake", bold(15.0 * s), BAD);
        }
    }
    for (n, (label, value, colour)) in [("Safe", c.safe, GOOD), ("Max", c.max, YELLOW), (if c.done { "You did" } else { "Now" }, c.speed, INK)].into_iter().enumerate() {
        let x = r.left() + r.width() / 3.0 * n as f32;
        p.text(Pos2::new(x, r.top() + 25.0 * s), Align2::LEFT_TOP, label, bold(12.5 * s), DIM);
        p.text(Pos2::new(x, r.top() + 40.0 * s), Align2::LEFT_TOP, format!("{value:.0}"), head(34.0 * s), colour);
    }
    let g = f.grip.unwrap_or(0.0);
    let colour = if g >= 0.97 { BAD } else if g >= 0.85 { YELLOW } else { GOOD };
    let track = Rect::from_min_size(r.min + Vec2::new(0.0, 86.0 * s), Vec2::new(r.width(), 13.0 * s));
    p.rect_filled(track, 4.0 * s, Color32::from_white_alpha(30));
    p.rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * g.clamp(0.0, 1.0), track.height())), 4.0 * s, colour);
    p.text(r.min + Vec2::new(0.0, 102.0 * s), Align2::LEFT_TOP, "Tyre grip used", bold(12.5 * s), DIM);
    let words = match f.grip { None => "-".into(), Some(g) if g >= 0.97 => "At the limit".into(), Some(g) => format!("{:.0}%", g * 100.0) };
    p.text(Pos2::new(r.right(), r.top() + 102.0 * s), Align2::RIGHT_TOP, words, bold(12.5 * s), DIM);
    p.text(r.left_bottom(), Align2::LEFT_BOTTOM, &c.says, bold(14.0 * s), match c.tone { 1 => GOOD, -1 => BAD, _ => INK });
}

fn tyres(p: &Painter, r: Rect, s: f32, f: &Frame) {
    for (w, [heat, wear, state]) in f.wheels.into_iter().enumerate() {
        let (left, front) = (w % 2 == 0, w >= 2);
        let y = if front { r.top() } else { r.top() + 80.0 * s };
        let x = if left { r.center().x - 32.0 * s } else { r.center().x + 8.0 * s };
        let colour = if !f.live { DIM } else if state > 1.5 { BAD } else if state > 0.5 { YELLOW } else { GOOD };
        p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::new(24.0, 64.0) * s), 6.0 * s, colour);
        let (x, align) = if left { (r.left(), Align2::LEFT_TOP) } else { (r.right(), Align2::RIGHT_TOP) };
        p.text(Pos2::new(x, y + 6.0 * s), align, format!("{heat:.0}°"), head(24.0 * s), INK);
        p.text(Pos2::new(x, y + 38.0 * s), align, format!("{wear:.0}% worn"), bold(11.5 * s), if wear > 60.0 { BAD } else { DIM });
    }
}

/// The overlay's own window. Reads frames from the app, one JSON line each, until the app goes.
pub fn run() -> eframe::Result {
    let latest: Arc<Mutex<Option<Frame>>> = Arc::default();
    let mut first = String::new();
    let _ = std::io::stdin().lock().read_line(&mut first);
    let start: Frame = serde_json::from_str(&first).unwrap_or_default();
    let mut viewport = egui::ViewportBuilder::default().with_title("Telemetralise overlay").with_inner_size(size(&start.look) * start.look.size / 100.0)
        .with_decorations(false).with_transparent(true).with_always_on_top().with_taskbar(false).with_resizable(false).with_active(false)
        .with_mouse_passthrough(!start.look.moving);
    if let Some([x, y]) = start.look.at {
        viewport = viewport.with_position([x, y]);
    }
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, multisampling: 4, centered: start.look.at.is_none(), ..Default::default() };
    eframe::run_native("Telemetralise overlay", options, Box::new(move |cc| {
        fonts(&cc.egui_ctx);
        style(&cc.egui_ctx);
        let (sink, ctx) = (latest.clone(), cc.egui_ctx.clone());
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if let Ok(frame) = serde_json::from_str(&line) {
                    *sink.lock().unwrap() = Some(frame);
                    ctx.request_repaint();
                }
            }
            std::process::exit(0); // The app closed.
        });
        Ok(Box::new(Window { frames: 0, latest, shown: start.clone(), look: start.look, told: None }))
    }))
}

impl Window {
    /// Test runs only: one picture of the panel once it has something to show.
    fn shot(&mut self, ctx: &egui::Context) {
        let Some(file) = std::env::var_os("TELEMETRALISE_OVERLAY_SHOT") else { return };
        self.frames += u32::from(self.shown.live);
        if self.frames == 90 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
        }
        if let Some(image) = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })) {
            let mut out = format!("P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n", image.size[0], image.size[1]).into_bytes();
            out.extend(image.pixels.iter().flat_map(|p| p.to_array()));
            let _ = std::fs::write(file, out);
        }
    }
}

struct Window {
    frames: u32,
    latest: Arc<Mutex<Option<Frame>>>,
    shown: Frame,
    look: Overlay,
    told: Option<Pos2>,
}

impl eframe::App for Window {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(frame) = self.latest.lock().unwrap().take() {
            self.shown = frame;
        }
        let (old, new) = (&self.look, &self.shown.look);
        if old.moving != new.moving {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(!new.moving));
        }
        let scale = new.size / 100.0;
        if size(old) * old.size != size(new) * new.size {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size(new) * scale));
        }
        // Put back by the app, for when it was left where no screen is any more.
        if let Some([x, y]) = new.at.filter(|_| !new.moving && new.at != old.at) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(x, y)));
        }
        self.look = new.clone();
        paint(ui.painter(), ui.max_rect().min, scale, &self.shown);
        self.shot(&ctx);
        if self.look.moving {
            let r = ui.interact(ui.max_rect(), ui.id().with("move"), egui::Sense::drag());
            if r.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            // Tell the app where it was put.
            if let Some(at) = ctx.input(|i| i.viewport().outer_rect).map(|r| r.min).filter(|at| Some(*at) != self.told) {
                self.told = Some(at);
                println!("{} {}", at.x, at.y);
                let _ = std::io::stdout().flush();
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
