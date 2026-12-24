//! Comparing laps: the charts and the corner coach.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};

use super::map::{small, Fit};
use super::pages::{find, nothing};
use super::theme::*;
use super::{key, App};
use crate::engine::Engine;
use crate::lap::*;
use crate::learn::{CornerRead, Pass};

/// One chart: its name, unit, the channels drawn and its range.
struct Chart {
    name: &'static str,
    unit: &'static str,
    channels: &'static [usize],
    range: (f32, f32),
    share: f32,
}

const fn chart(name: &'static str, unit: &'static str, channels: &'static [usize], lo: f32, hi: f32, share: f32) -> Chart {
    Chart { name, unit, channels, range: (lo, hi), share }
}

const SETS: [(&str, &[Chart]); 4] = [
    ("Driving", &[chart("Speed", "km/h", &[SPEED], 40.0, 350.0, 2.2), chart("Throttle", "%", &[THR], 0.0, 100.0, 1.0), chart("Brake", "%", &[BRK], 0.0, 100.0, 1.0), chart("Gear", "", &[GEAR], 0.0, 8.5, 1.0), chart("Steering", "%", &[STEER], -100.0, 100.0, 1.0)]),
    ("Grip", &[chart("Speed", "km/h", &[SPEED], 40.0, 350.0, 1.4), chart("Front slide angle", "°", &[ANGLE + 2, ANGLE + 3], 0.0, 15.0, 1.0), chart("Rear slide angle", "°", &[ANGLE, ANGLE + 1], 0.0, 15.0, 1.0), chart("Rear wheel slip", "%", &[SLIP, SLIP + 1], -10.0, 40.0, 1.0), chart("Front wheel slip", "%", &[SLIP + 2, SLIP + 3], -40.0, 10.0, 1.0)]),
    ("Heat", &[chart("Speed", "km/h", &[SPEED], 40.0, 350.0, 1.2), chart("Front surface", "°C", &[SURF_T + 2, SURF_T + 3], 50.0, 140.0, 1.0), chart("Rear surface", "°C", &[SURF_T, SURF_T + 1], 50.0, 140.0, 1.0), chart("Front brakes", "°C", &[BRAKE_T + 2, BRAKE_T + 3], 100.0, 1100.0, 1.0), chart("Rear brakes", "°C", &[BRAKE_T, BRAKE_T + 1], 100.0, 1100.0, 1.0)]),
    ("Car", &[chart("Speed", "km/h", &[SPEED], 40.0, 350.0, 1.2), chart("Battery", "%", &[ERS], 0.0, 100.0, 1.0), chart("Front floor height", "mm", &[FH], 0.0, 50.0, 1.0), chart("Rear floor height", "mm", &[RH], 0.0, 80.0, 1.0), chart("Cornering", "g", &[GLAT], -6.0, 6.0, 1.0)]),
];

/// The mean of a pair of wheels, slide angles without their sign.
fn value(lap: &Lap, c: &Chart, m: f32) -> f32 {
    let row = lap.row(m);
    c.channels.iter().map(|ch| if (ANGLE..ANGLE + 4).contains(ch) { row[*ch].abs() } else { row[*ch] }).sum::<f32>() / c.channels.len() as f32
}

impl App {
    /// The two laps being compared: the picked ones, or the newest against the best.
    fn pair_of<'a>(&self, e: &'a Engine) -> Option<(&'a Lap, &'a Lap)> {
        let s = &e.study;
        let a = find(s, self.a).or(s.laps.last())?;
        let rival = s.rival.as_ref().filter(|r| Some(key(r)) == self.b);
        let mut b = rival.or(s.friends.iter().find(|f| Some(key(f)) == self.b)).or(find(s, self.b)).or(s.best_lap())?;
        // The newest lap is the best one: compare it with the next best.
        if self.b.is_none() && key(a) == key(b) {
            b = s.laps.iter().filter(|l| key(l) != key(a) && l.clean()).min_by_key(|l| l.meta.ms).unwrap_or(b);
        }
        Some((a, b))
    }

    pub fn laps(&mut self, ui: &mut Ui, e: &mut Engine) {
        let (mut remove, mut remove_friend) = (None, None);
        page(ui, 680.0, |ui, r| {
            let Some((a, b)) = self.pair_of(e) else { return nothing(ui, r) };
            let c = cols(r, &[290.0, (r.width() - 290.0 - GAP).max(300.0)]);
            let left = rows(c[0], &[-1.0, 92.0, 210.0]);
            card(ui, left[1], "", |ui| {
                let free = !self.busy.load(std::sync::atomic::Ordering::Relaxed);
                ui.horizontal(|ui| {
                    if chip(ui, "Share blue", false) && free { self.share_lap(a); }
                    if chip(ui, "Save table", false) && free { self.save_table(a); }
                });
                if chip(ui, "Add a friend's lap", false) && free { self.add_friends(); }
            });
            card(ui, left[0], "Laps", |ui| {
                dim(ui, "Click for blue, right-click for purple.");
                let best = e.study.best_lap().map(key);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let mut session = None;
                    let rival = e.study.rival.iter();
                    for l in rival.chain(e.study.friends.iter().rev()).chain(e.study.laps.iter().rev()) {
                        let other = l.meta.rival || l.meta.friend;
                        if !other && session != Some(l.meta.session) {
                            session = Some(l.meta.session);
                            ui.add_space(4.0);
                            dim(ui, &format!("{}, {}{}", if l.meta.race { "Race" } else { "Session" }, ago(l.meta.at), if l.meta.rain { ", rain" } else { "" }));
                        }
                        let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                        let (is_a, is_b) = (std::ptr::eq(l, a), std::ptr::eq(l, b));
                        let p = ui.painter();
                        if is_a || is_b || response.hovered() { p.rect_filled(r, 6.0, RAISE); }
                        if is_a { p.rect_filled(Rect::from_min_size(r.min, Vec2::new(4.0, r.height())), 2.0, MINE); }
                        if is_b { p.rect_filled(Rect::from_min_size(r.min + Vec2::new(if is_a { 5.0 } else { 0.0 }, 0.0), Vec2::new(4.0, r.height())), 2.0, OTHER); }
                        p.text(r.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, if l.meta.rival { "Rival".into() } else if l.meta.friend { "Friend".into() } else { format!("Lap {}", l.meta.lap) }, bold(13.5), INK);
                        p.text(r.left_center() + Vec2::new(68.0, 0.0), Align2::LEFT_CENTER, if other { "" } else if l.meta.pit { "Pit" } else if !l.meta.valid { "Deleted" } else { tyre_name(l.meta.tyre) }, body(12.5), if l.meta.valid { DIM } else { BAD });
                        p.text(r.right_center() - Vec2::new(26.0, 0.0), Align2::RIGHT_CENTER, clock(l.meta.ms as f32), bold(13.5), if Some(key(l)) == best && !other { OTHER } else { INK });
                        if !l.meta.rival {
                            let x = Rect::from_center_size(r.right_center() - Vec2::new(11.0, 0.0), Vec2::splat(20.0));
                            let bin = ui.interact(x, ui.id().with(("bin", key(l))), Sense::click()).on_hover_text("Delete this lap");
                            let sure = self.sure == Some(key(l));
                            ui.painter().text(x.center(), Align2::CENTER_CENTER, if sure { "Sure?" } else { "×" }, bold(if sure { 11.0 } else { 15.0 }), if bin.hovered() || sure { BAD } else { DIM });
                            if bin.clicked() { if sure { remove = e.study.laps.iter().position(|k| std::ptr::eq(k, l)); remove_friend = e.study.friends.iter().position(|k| std::ptr::eq(k, l)); } else { self.sure = Some(key(l)); } }
                        }
                        if response.clicked() && !other { self.a = Some(key(l)); }
                        if response.secondary_clicked() || (response.clicked() && other) { self.b = Some(key(l)); }
                    }
                });
            });
            let length = a.meta.length;
            let range = self.range.unwrap_or((0.0, length));
            card(ui, left[2], "", |ui| {
                let dots: Vec<_> = self.cursor.map(|m| ([a.at(X, m), a.at(Z, m)], INK)).into_iter().collect();
                small(ui.painter(), ui.max_rect(), a, |i| { let m = i as f32 * STEP; if m < range.0 || m > range.1 { DIM.gamma_multiply(0.5) } else { gain(a, b, m) } }, &dots, 4.0);
                ui.painter().text(ui.max_rect().left_bottom(), Align2::LEFT_BOTTOM, "Green: blue gains. Red: it loses.", body(12.0), DIM);
            });
            card(ui, c[1], "", |ui| {
                ui.horizontal(|ui| {
                    let names: Vec<(usize, &str)> = SETS.iter().enumerate().map(|(i, s)| (i, s.0)).collect();
                    pick(ui, &mut self.charts, &names);
                    if self.range.is_some() && chip(ui, "Whole lap", false) { self.range = None; }
                    let gap = (a.meta.ms as f32 - b.meta.ms as f32) / 1000.0;
                    ui.label(RichText::new(format!("Lap {} {}", a.meta.lap, clock(a.meta.ms as f32))).font(bold(14.0)).color(MINE));
                    ui.label(RichText::new(format!("{} {}", if b.meta.rival { "Rival".into() } else if b.meta.friend { "Friend".into() } else { format!("Lap {}", b.meta.lap) }, clock(b.meta.ms as f32))).font(bold(14.0)).color(OTHER));
                    ui.label(RichText::new(format!("{} s", signed(gap, 3))).font(bold(14.0)).color(better(gap)));
                });
                let area = ui.available_rect_before_wrap();
                self.draw_charts(ui, area, e, a, b, range);
            });
        });
        if let Some(i) = remove {
            e.remove_lap(i);
            self.sure = None;
        }
        if let Some(i) = remove_friend {
            e.remove_friend(i);
            self.sure = None;
        }
    }

    fn draw_charts(&mut self, ui: &mut Ui, area: Rect, e: &Engine, a: &Lap, b: &Lap, range: (f32, f32)) {
        let length = a.meta.length;
        let plot = Rect::from_min_max(area.min + Vec2::new(0.0, 20.0), area.max);
        let x = |m: f32| plot.left() + (m - range.0) / (range.1 - range.0) * plot.width();
        let back = |px: f32| range.0 + (px - plot.left()) / plot.width() * (range.1 - range.0);
        let response = ui.interact(plot, ui.id().with("charts"), Sense::click_and_drag());
        self.cursor = response.hover_pos().map(|p| back(p.x).clamp(0.0, length));
        // The wheel zooms on the mouse, dragging moves along, a double click shows the whole lap.
        let scroll = ui.input(|i| i.smooth_scroll_delta().y);
        if let Some(m) = self.cursor.filter(|_| scroll != 0.0) {
            let k = (-scroll * 0.004).exp();
            let (lo, hi) = (m - (m - range.0) * k, m + (range.1 - m) * k);
            self.range = (hi - lo < length).then(|| if hi - lo < 100.0 { range } else { (lo.max(0.0), hi.min(length)) });
        } else if response.dragged() && self.range.is_some() {
            let d = -response.drag_delta().x / plot.width() * (range.1 - range.0);
            let d = d.clamp(-range.0, length - range.1);
            self.range = Some((range.0 + d, range.1 + d));
        }
        if response.double_clicked() { self.range = None; }

        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        let mut last = f32::MIN;
        for c in &e.study.corners {
            let at = x(c.at);
            if at < plot.left() || at > plot.right() { continue }
            p.line_segment([Pos2::new(at, plot.top()), Pos2::new(at, plot.bottom())], Stroke::new(1.0, LINE));
            if at - last > 26.0 {
                p.text(Pos2::new(at, area.top()), Align2::CENTER_TOP, c.name.rsplit(' ').next().unwrap_or(""), bold(12.5), DIM);
                last = at;
            }
        }
        let set = SETS[self.charts].1;
        let mut parts = vec![-1.2];
        parts.extend(set.iter().map(|c| -c.share));
        let step = ((range.1 - range.0) / plot.width()).max(1.0) * 1.5;
        let points = |f: &dyn Fn(f32) -> f32, lo: f32, hi: f32, r: Rect| -> Vec<Pos2> {
            (0..=((range.1 - range.0) / step) as usize).map(|i| range.0 + i as f32 * step).map(|m| Pos2::new(x(m), r.bottom() - (f(m).clamp(lo, hi) - lo) / (hi - lo) * r.height())).collect()
        };
        for (i, r) in rows(plot, &parts).into_iter().enumerate() {
            p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, LINE));
            let (name, now) = if i == 0 {
                let gap = |m: f32| (a.at(MS, m) - b.at(MS, m)) / 1000.0;
                let most = (0..=60).map(|k| gap(range.0 + (range.1 - range.0) * k as f32 / 60.0).abs()).fold(0.1, f32::max) * 1.1;
                p.line_segment([r.left_center(), r.right_center()], Stroke::new(1.0, LINE));
                p.add(Shape::line(points(&gap, -most, most, r), Stroke::new(2.0, INK)));
                ("Time gap, up is slower", self.cursor.map(|m| vec![(format!("{} s", signed(gap(m), 3)), better(gap(m)))]))
            } else {
                let c = &set[i - 1];
                for (lap, colour) in [(b, OTHER), (a, MINE)] {
                    p.add(Shape::line(points(&|m| value(lap, c, m), c.range.0, c.range.1, r), Stroke::new(2.0, colour)));
                }
                (c.name, self.cursor.map(|m| [(a, MINE), (b, OTHER)].map(|(l, ink)| { let v = value(l, c, m); (format!("{v:.*}{}{}", usize::from(c.unit == "g" || c.unit == "°"), if c.unit.is_empty() || c.unit == "%" || c.unit == "°" { "" } else { " " }, c.unit), ink) }).to_vec()))
            };
            let label = p.layout_no_wrap(name.to_string(), bold(12.5), DIM);
            let mut at = r.left_top() + Vec2::new(6.0, 2.0);
            p.rect_filled(Rect::from_min_size(at, label.size()).expand(2.0), 3.0, PANEL.gamma_multiply(0.8));
            let w = label.size().x;
            p.galley(at, label, DIM);
            for (words, ink) in now.into_iter().flatten() {
                at.x += if at.x == r.left() + 6.0 { w + 12.0 } else { 78.0 };
                p.text(at, Align2::LEFT_TOP, words, bold(12.5), ink);
            }
        }
        if let Some(m) = self.cursor {
            p.line_segment([Pos2::new(x(m), plot.top()), Pos2::new(x(m), plot.bottom())], Stroke::new(1.0, INK));
        }
    }

    pub fn corners(&mut self, ui: &mut Ui, e: &mut Engine) {
        page(ui, 680.0, |ui, r| {
            let s = &e.study;
            if s.corners.is_empty() { return nothing(ui, r) }
            self.corner = self.corner.min(s.corners.len() - 1);
            let c = cols(r, &[270.0, (r.width() - 270.0 - GAP).max(300.0)]);
            let last = s.corners[0].passes.len() - 1;
            let lost = |c: &CornerRead| c.passes[last].ms - c.passes[c.best].ms;
            card(ui, c[0], "Newest lap against your best pass", |ui| {
                let most = s.corners.iter().map(lost).fold(50.0, f32::max);
                egui::ScrollArea::vertical().show(ui, |ui| for (i, c) in s.corners.iter().enumerate() {
                    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                    let p = ui.painter();
                    if i == self.corner || response.hovered() { p.rect_filled(r, 7.0, RAISE); }
                    p.text(r.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, &c.name, bold(13.5), if i == self.corner { GOOD } else { INK });
                    let b = Rect::from_min_size(Pos2::new(r.left() + 104.0, r.center().y - 5.0), Vec2::new((r.width() - 172.0).max(10.0), 10.0));
                    bar(p, b, lost(c) / most, BAD);
                    p.text(r.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, if lost(c) < 5.0 { "Best".into() } else { signed(lost(c) / 1000.0, 2) }, bold(13.5), if lost(c) < 5.0 { GOOD } else { INK });
                    if response.clicked() { self.corner = i; }
                });
            });
            let read = &s.corners[self.corner];
            let laps = s.like_laps();
            let (newest, best) = (laps[last], laps[read.best]);
            let right = rows(c[1], &[-1.35, -1.0]);
            card(ui, right[0], &read.name, |ui| {
                let r = ui.max_rect();
                let (from, to) = ((read.at - 130.0).max(0.0), (read.at + 130.0).min(newest.meta.length));
                let part = |l: &Lap| -> Vec<Row> { l.data[(from / STEP) as usize..=((to / STEP) as usize).min(l.data.len() - 1)].to_vec() };
                let fit = Fit::new(part(best).iter().map(|r| [r[X], r[Z]]), r.shrink(26.0), true);
                let p = ui.painter().with_clip_rect(r);
                if let Some(shape) = s.fine.as_ref().filter(|s| s.left.len() == s.outline.len() && !s.left.is_empty()) {
                    let n = shape.outline.len();
                    let ends = [(0, &shape.left), (1, &shape.right)].map(|(side, w)| shape.edge(side, |i| w[i].max(3.0)));
                    let mut mesh = egui::Mesh::default();
                    let at = |m: f32| (m / shape.length_m * n as f32) as i32;
                    for i in at(from - 60.0)..at(to + 60.0) {
                        let (i, j) = (i.rem_euclid(n as i32) as usize, (i + 1).rem_euclid(n as i32) as usize);
                        quad(&mut mesh, [fit.at(ends[0][i]), fit.at(ends[1][i]), fit.at(ends[1][j]), fit.at(ends[0][j])], Color32::from_rgb(40, 44, 50));
                    }
                    p.add(Shape::mesh(mesh));
                }
                let line = |l: &Lap, ink: Color32, w: f32| { p.add(Shape::line(part(l).iter().map(|r| fit.at([r[X], r[Z]])).collect(), Stroke::new(w, ink))); };
                if let Some(rival) = &s.rival { line(rival, RIVAL.gamma_multiply(0.7), 2.0); }
                line(best, OTHER, 3.0);
                line(newest, MINE, 3.0);
                // Where each one brakes, is slowest, and is back to full throttle.
                for (l, pass, ink) in [(best, &read.passes[read.best], OTHER), (newest, &read.passes[last], MINE)] {
                    for (m, words) in [(pass.brake, "Brake"), (Some(pass.at), "Slowest"), (pass.full, "Full")] {
                        let Some(m) = m.filter(|m| *m >= from && *m <= to && !read.flat) else { continue };
                        let at = fit.at([l.at(X, m), l.at(Z, m)]);
                        p.circle(at, 5.0, ink, Stroke::new(1.5, RAIL));
                        if ink == OTHER {
                            let (away, align) = if words == "Full" { (Vec2::new(9.0, 9.0), Align2::LEFT_TOP) } else { (Vec2::new(-9.0, -9.0), Align2::RIGHT_BOTTOM) };
                            p.text(at + away, align, words, bold(12.5), INK);
                        }
                    }
                }
            });
            note(ui, right[0], "Blue: newest. Purple: your best pass. White: rival", DIM);
            let under = cols(right[1], &[1.2, 1.0]);
            card(ui, under[0], "Side by side", |ui| {
                egui::Grid::new("passes").num_columns(4).spacing([30.0, 8.0]).show(ui, |ui| {
                    let label = |ui: &mut Ui, t: &str, ink: Color32| { ui.label(RichText::new(t).font(bold(13.5)).color(ink)); };
                    for (h, ink) in [("", DIM), ("Newest", MINE), ("Best pass", OTHER), ("Rival", RIVAL)] { label(ui, h, ink); }
                    ui.end_row();
                    let list = [Some(&read.passes[last]), Some(&read.passes[read.best]), read.rival.as_ref()];
                    let mut line = |name: &str, f: &dyn Fn(&Pass) -> String| { label(ui, name, DIM); for p in list { label(ui, &p.map_or("-".into(), f), INK); } ui.end_row(); };
                    let before = |m: Option<f32>| m.map_or("-".into(), |b| format!("{:.0} m before", (read.at - b).max(0.0)));
                    line("Time", &|p| format!("{:.2} s", p.ms / 1000.0));
                    line("Brakes", &|p| if read.flat { "No".into() } else { before(p.brake) });
                    line("Slowest", &|p| format!("{:.0} km/h", p.slowest));
                    line("Gear", &|p| p.gear.to_string());
                    line("Full throttle", &|p| p.full.map_or("-".into(), |f| if read.flat { "All the way".into() } else { format!("{:.0} m after", (f - read.at).max(0.0)) }));
                    line("Grip used", &|p| if p.grip > 0.0 { format!("{:.0}%", p.grip.min(1.0) * 100.0) } else { "-".into() });
                    line("No pedal", &|p| format!("{:.2} s", p.coast_ms / 1000.0));
                });
            });
            card(ui, under[1], "How to drive it", |ui| {
                let best = &read.passes[read.best];
                if read.flat {
                    text(ui, &format!("Stay flat. You reach {:.0} km/h at the slowest point, so what counts is the exit of the corner before.", best.slowest));
                    return;
                }
                if let Some(b) = best.brake { text(ui, &format!("Brake {:.0} m before the corner and go down to gear {}.", (read.at - b).max(0.0), best.gear)); }
                if let Some(l) = &read.learned {
                    let (safe, max) = l.now(s.wear_cost, read.passes[last].wear);
                    text(ui, &format!("{safe:.0} km/h is safe. The tyres should take up to {max:.0} ({}, {} passes).", l.sure.to_lowercase(), l.passes));
                }
                if let Some(f) = best.full.map(|f| f - best.at) { text(ui, &if f < 5.0 { "Go to full throttle right at the slowest point.".into() } else { format!("Be back on full throttle {f:.0} m after the slowest point.") }); }
                if best.push_ms > 250.0 { text(ui, &format!("Even on your best pass you turn the wheel further than the fronts can use for {:.1} s. A little less gives the same grip and less heat.", best.push_ms / 1000.0)); }
                if let Some(r) = read.rival.as_ref().filter(|r| best.ms - r.ms > 80.0) {
                    text(ui, &format!("The rival is {:.2} s quicker here, at {:.0} km/h.", (best.ms - r.ms) / 1000.0, r.slowest));
                }
                if let Some(t) = crate::learn::tips(&s.corners).iter().find(|t| (t.at - read.at).abs() < 1.0) {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&t.text).font(bold(14.0)).color(GOOD));
                }
            });
        });
    }
}

/// Green where the blue lap gains on the other, red where it loses.
fn gain(a: &Lap, b: &Lap, m: f32) -> Color32 {
    let gap = |m: f32| a.at(MS, m) - b.at(MS, m);
    let d = gap((m + 40.0).min(a.meta.length - STEP)) - gap((m - 40.0).max(0.0));
    if d < -6.0 { GOOD } else if d > 6.0 { BAD } else { DIM }
}

pub fn ago(at: u64) -> String {
    let hours = crate::engine::unix_now().saturating_sub(at) / 3600;
    match hours { 0 => "just now".into(), 1 => "an hour ago".into(), 2..=23 => format!("{hours} hours ago"), 24..=47 => "yesterday".into(), h => format!("{} days ago", h / 24) }
}
