//! The live screen, tyres, engineer, setup, overlay, connect and settings pages.

use std::sync::atomic::Ordering;

use eframe::egui::{self, Align2, Color32, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};

use super::map::{draw, draw_car, pedal_colour, small, Fit, Look};
use super::overlay::{self, View};
use super::settings::{Settings, Versus};
use super::theme::*;
use super::{key, App, Page};
use crate::capture::Capture;
use crate::engine::{fixed, Engine, Study};
use crate::lap::*;
use crate::learn;
use crate::packets::SetupRow;
use crate::stint;
use crate::track;

/// What a wheel is doing right now: gripping, near the edge, or past it.
pub fn wheel_state(r: &Row, w: usize) -> (&'static str, Color32) {
    let (slip, angle, front) = (r[SLIP + w], r[ANGLE + w].abs(), w >= 2);
    if r[SPEED] < 20.0 || r[LOAD + w] <= 0.0 { return ("", DIM) }
    if r[BRK] > 10.0 && slip < -20.0 { return ("Locking", BAD) }
    if !front && r[THR] > 20.0 && slip > 20.0 { return ("Spinning", BAD) }
    // Measured over 15 tracks: the fronts reach full grip at 7 to 9 degrees and hold it to about 12,
    // the rears at 5 to 7.
    if angle > if front { 11.0 } else { 8.0 } { return ("Sliding", BAD) }
    if angle > if front { 7.0 } else { 5.5 } || (!front && r[THR] > 20.0 && slip > 10.0) { return ("At its best", YELLOW) }
    ("Gripping", GOOD)
}

fn cell(ui: &mut Ui, words: impl Into<String>, colour: Color32) {
    ui.label(RichText::new(words).font(bold(13.5)).color(colour));
}

fn head_cell(ui: &mut Ui, words: &str) {
    ui.label(RichText::new(words).font(body(12.5)).color(DIM));
}

fn title(ui: &mut Ui, words: &str, colour: Color32) {
    ui.label(RichText::new(words).font(bold(15.5)).color(colour));
}

impl App {
    pub fn live(&mut self, ui: &mut Ui, e: &mut Engine) {
        page(ui, 720.0, |ui, r| {
            let parts = rows(r, &[92.0, 112.0, -1.0, 132.0]);
            let row = *e.now;
            let best = e.study.best_lap();
            let on = e.driving();
            // Headline.
            card(ui, parts[0], "", |ui| {
                let (r, p) = (ui.max_rect(), ui.painter());
                let lap = e.lap.as_ref().filter(|_| on);
                p.text(r.left_center(), Align2::LEFT_CENTER, lap.map_or("-".into(), |l| format!("P{}", l.position)), head(46.0), INK);
                let x = r.left() + 106.0;
                p.text(Pos2::new(x, r.top() + 8.0), Align2::LEFT_TOP, lap.map_or("Not driving".into(), |l| format!("Lap {}", l.lap)), head(20.0), INK);
                p.text(Pos2::new(x, r.top() + 38.0), Align2::LEFT_TOP, if on { format!("{}, {} laps old", tyre_name(e.tyre), e.tyre_age) } else { "Go on track".into() }, body(13.5), DIM);
                let last = e.done.last();
                let figures = [
                    ("This lap", if on { clock(row[MS]) } else { "-".into() }, INK),
                    ("To best lap", best.filter(|_| on && e.metres > 0.0).map_or("-".into(), |b| signed(e.delta(b), 2)), best.filter(|_| on).map_or(INK, |b| better(e.delta(b)))),
                    ("Heading for", best.filter(|_| on && e.metres > 200.0).map_or("-".into(), |b| clock(b.meta.ms as f32 + e.delta(b) * 1000.0)), INK),
                    ("Last", last.map_or("-".into(), |l| clock(l.1 as f32)), if last.is_some_and(|l| !l.2) { BAD } else { INK }),
                    ("Best", best.map_or("-".into(), |b| clock(b.meta.ms as f32)), OTHER),
                    ("Best possible", if e.study.corners.is_empty() { "-".into() } else { clock(learn::ideal_ms(&e.study.corners)) }, INK),
                ];
                let w = ((r.width() - 420.0) / 6.0).clamp(108.0, 160.0);
                for (i, (label, value, colour)) in figures.iter().enumerate() {
                    let x = r.right() - w * (6 - i) as f32 + 10.0;
                    p.text(Pos2::new(x, r.top() + 8.0), Align2::LEFT_TOP, *label, body(12.5), DIM);
                    p.text(Pos2::new(x, r.top() + 28.0), Align2::LEFT_TOP, value, head(if w < 125.0 { 20.0 } else { 24.0 }), *colour);
                }
            });
            // Speed, gear, revs, pedals, energy.
            card(ui, parts[1], "", |ui| {
                let (r, p) = (ui.max_rect(), ui.painter());
                p.text(Pos2::new(r.left() + 30.0, r.center().y), Align2::CENTER_CENTER, match row[GEAR] as i32 { 0 => "N".into(), g if g < 0 => "R".into(), g => g.to_string() }, head(72.0), INK);
                figure(p, r.min + Vec2::new(78.0, 8.0), &format!("{:.0}", row[SPEED]), "km/h", 46.0, INK);
                let c = cols(Rect::from_min_max(r.min + Vec2::new(210.0, 0.0), r.max), &[3.0, 2.6, 1.0, 2.6]);
                p.text(c[0].min + Vec2::new(0.0, 8.0), Align2::LEFT_TOP, format!("{:.0} RPM", row[RPM]), bold(14.0), INK);
                let lit = (f32::from(e.rev_lights) / 100.0 * 15.0) as usize;
                for i in 0..15 {
                    let w = (c[0].width() - 28.0) / 15.0;
                    let colour = if i >= lit { RAISE } else if i < 5 { GOOD } else if i < 10 { BAD } else { OTHER };
                    p.rect_filled(Rect::from_min_size(Pos2::new(c[0].left() + i as f32 * (w + 2.0), c[0].top() + 36.0), Vec2::new(w, 24.0)), 4.0, colour);
                }
                for (i, (name, value, colour)) in [("Throttle", row[THR], GOOD), ("Brake", row[BRK], BAD)].into_iter().enumerate() {
                    let y = c[1].top() + 12.0 + i as f32 * 34.0;
                    p.text(Pos2::new(c[1].left(), y), Align2::LEFT_TOP, name, body(13.0), DIM);
                    bar(p, Rect::from_min_max(Pos2::new(c[1].left() + 68.0, y + 2.0), Pos2::new(c[1].right() - 46.0, y + 16.0)), value / 100.0, colour);
                    p.text(Pos2::new(c[1].right(), y), Align2::RIGHT_TOP, format!("{value:.0}%"), bold(13.5), INK);
                }
                let centre = c[2].center();
                for g in [2.5, 5.0] { p.circle_stroke(centre, g * 8.0, Stroke::new(1.0, LINE)); }
                p.circle_filled(centre + Vec2::new(row[GLAT], row[GLON]).clamp(Vec2::splat(-5.5), Vec2::splat(5.5)) * 8.0, 6.0, MINE);
                for (i, (name, value, share, colour)) in [("Battery", format!("{:.0}%", row[ERS]), row[ERS] / 100.0, YELLOW), ("Fuel", format!("{} laps", signed(e.fuel_laps, 1)), (row[FUEL] / 110.0), MINE)].into_iter().enumerate() {
                    let y = c[3].top() + 12.0 + i as f32 * 34.0;
                    p.text(Pos2::new(c[3].left(), y), Align2::LEFT_TOP, name, body(13.0), DIM);
                    bar(p, Rect::from_min_max(Pos2::new(c[3].left() + 60.0, y + 2.0), Pos2::new(c[3].right() - 74.0, y + 16.0)), share, colour);
                    p.text(Pos2::new(c[3].right(), y), Align2::RIGHT_TOP, value, bold(13.5), INK);
                }
                if row[BOOST] > 0.0 {
                    p.text(Pos2::new(c[3].right(), c[3].bottom()), Align2::RIGHT_BOTTOM, "Boost on", bold(13.0), YELLOW);
                }
            });
            // Car, map, corner and laps.
            let mid = cols(parts[2], &[1.25, 1.1, 0.75]);
            let damage = e.damage.as_ref().map_or(0, |d| [d.front_left_wing, d.front_right_wing, d.rear_wing, d.floor, d.diffuser, d.sidepod, d.gearbox, d.engine].into_iter().max().unwrap_or(0));
            card(ui, mid[0], "Car and tyres", |ui| {
                let (r, p) = (ui.max_rect(), ui.painter());
                let s = (r.height() / 6.2).min(r.width() / 5.0);
                let mut mesh = Mesh::default();
                draw_car(&mut mesh, |v| Some(r.center() + Vec2::new(v[1] * s, -v[0] * s)), if damage > 20 { Color32::from_rgb(150, 70, 70) } else { Color32::from_rgb(80, 90, 104) }, 1.0, |w| wheel_state(&row, w).1.gamma_multiply(0.9));
                p.add(Shape::mesh(mesh));
                for w in 0..4 {
                    let left = w % 2 == 0;
                    let y = if w >= 2 { r.top() + r.height() * 0.08 } else { r.top() + r.height() * 0.56 };
                    let (x, align) = if left { (r.left(), Align2::LEFT_TOP) } else { (r.right(), Align2::RIGHT_TOP) };
                    let (state, colour) = wheel_state(&row, w);
                    p.text(Pos2::new(x, y), align, WHEELS[w], body(12.5), DIM);
                    p.text(Pos2::new(x, y + 17.0), align, format!("{:.0} °C", row[INNER_T + w]), head(24.0), INK);
                    p.text(Pos2::new(x, y + 48.0), align, format!("Surface {:.0}, brake {:.0}", row[SURF_T + w], row[BRAKE_T + w]), body(12.5), DIM);
                    p.text(Pos2::new(x, y + 66.0), align, format!("{:.0}% worn", row[WEAR + w]), bold(13.5), if row[WEAR + w] > 60.0 { BAD } else { INK });
                    p.text(Pos2::new(x, y + 86.0), align, state, bold(13.5), colour);
                }
            });
            if on { note(ui, mid[0], &if damage > 0 { format!("Damage up to {damage}%") } else { "No damage".into() }, if damage > 0 { BAD } else { GOOD }); }
            card(ui, mid[1], "Track", |ui| {
                if let Some(lap) = best {
                    let dots: Vec<_> = if on { vec![([lap.at(X, lap.metres_at(row[MS])), lap.at(Z, lap.metres_at(row[MS]))], OTHER), ([row[X], row[Z]], MINE)] } else { Vec::new() };
                    small(ui.painter(), ui.max_rect(), lap, |i| pedal_colour(&lap.data[i]), &dots, 4.0);
                } else if let Some(road) = &e.study.middle {
                    let dot = on.then_some(([row[X], row[Z]], MINE));
                    small(ui.painter(), ui.max_rect(), road, |_| DIM, dot.as_slice(), 4.0);
                } else {
                    dim(ui, "Drive one whole lap and the track draws itself here.");
                }
            });
            let side = rows(mid[2], &[158.0, -1.0]);
            let view = View::live(e);
            card(ui, side[0], "Corner", |ui| {
                let f = overlay::frame(on.then_some(&view), &e.study, &Settings::default());
                let Some(c) = f.corner else { return dim(ui, "Two clean laps and it knows how fast each corner can go.") };
                title(ui, &c.name, INK);
                pair(ui, "Safe, max", &format!("{:.0}, {:.0} km/h", c.safe, c.max), GOOD);
                pair(ui, if c.done { "You did" } else { "Now" }, &format!("{:.0} km/h", c.speed), INK);
                ui.label(RichText::new(c.says).font(bold(13.0)).color(match c.tone { 1 => GOOD, -1 => BAD, _ => INK }));
            });
            card(ui, side[1], "This session", |ui| {
                if e.done.is_empty() { dim(ui, "Your laps show up here."); }
                let fastest = e.done.iter().filter(|l| l.2).map(|l| l.1).min();
                egui::ScrollArea::vertical().show(ui, |ui| for (n, ms, valid) in e.done.iter().rev() {
                    pair(ui, &format!("Lap {n}{}", if *valid { "" } else { ", deleted" }), &clock(*ms as f32), if Some(*ms) == fastest { OTHER } else if *valid { INK } else { DIM });
                });
            });
            card(ui, parts[3], "Pedals, last 600 metres", |ui| {
                let (r, p) = (ui.max_rect(), ui.painter());
                p.rect_filled(r, 4.0, RAISE.gamma_multiply(0.5));
                if !on { return }
                let m = e.metres.max(0.0);
                let to = |d: f32, v: f32| Pos2::new(r.right() - (m - d) / 600.0 * r.width(), r.bottom() - 2.0 - v / 100.0 * (r.height() - 5.0));
                for (ch, colour) in [(THR, GOOD), (BRK, BAD)] {
                    if let Some(b) = best {
                        let mut mesh = Mesh::default();
                        for i in ((m - 600.0).max(0.0) / STEP) as usize..(m / STEP) as usize {
                            let (a, z) = (i as f32 * STEP, (i + 1) as f32 * STEP);
                            quad(&mut mesh, [to(a, b.at(ch, a)), to(z, b.at(ch, z)), to(z, 0.0), to(a, 0.0)], colour.gamma_multiply(0.22));
                        }
                        p.add(Shape::mesh(mesh));
                    }
                    p.add(Shape::line(view.driven(m - 600.0, m).iter().map(|(d, r)| to(*d, r[ch])).collect(), Stroke::new(2.5, colour)));
                }
            });
            note(ui, parts[3], "Shaded: your best lap here", DIM);
        });
    }

    pub fn tyres(&mut self, ui: &mut Ui, e: &mut Engine) {
        page(ui, 700.0, |ui, r| {
            let Some(lap) = self.play_lap(e) else { return nothing(ui, r) };
            let c = cols(r, &[1.35, 1.0]);
            card(ui, c[0], "Where it happens", |ui| {
                pick(ui, &mut self.measure, &[(0, "Grip used"), (1, "Slide angle"), (2, "Wheel slip"), (3, "Load"), (4, "Tyre heat"), (5, "Brake heat")]);
                pick(ui, &mut self.wheel, &[(2, "Front left"), (3, "Front right"), (0, "Rear left"), (1, "Rear right")]);
                let w = self.wheel;
                let grip = e.study.grip.as_ref();
                // Value, and where its colours go from calm to hot.
                let read = |r: &Row| -> f32 { match self.measure {
                    0 => grip.map_or(0.0, |g| g.used(r)[usize::from(w < 2)] * 100.0),
                    1 => r[ANGLE + w].abs(), 2 => r[SLIP + w].abs(), 3 => r[LOAD + w] / 9.81, 4 => r[SURF_T + w], _ => r[BRAKE_T + w],
                } };
                let mut sorted: Vec<f32> = lap.data.iter().map(&read).collect();
                sorted.sort_by(f32::total_cmp);
                let (lo, hi) = match self.measure { 0 => (40.0, 98.0), 1 => (2.0, 9.0), 2 => (3.0, 16.0), _ => (sorted[sorted.len() / 20], sorted[sorted.len() * 19 / 20].max(sorted[sorted.len() / 20] + 1.0)) };
                let heat = |v: f32| { let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0); if t < 0.6 { MINE.lerp_to_gamma(YELLOW, t / 0.6) } else { YELLOW.lerp_to_gamma(BAD, (t - 0.6) / 0.4) } };
                let area = ui.available_rect_before_wrap();
                let map = Rect::from_min_max(area.min, area.max - Vec2::new(0.0, 40.0));
                let fit = small(ui.painter(), map, lap, |i| heat((read(&lap.data[i]) / (hi - lo) * 24.0).round() / 24.0 * (hi - lo)), &[], 6.0);
                let unit = ["% of the grip", "°", "%", " kg", " °C", " °C"][self.measure];
                let p = ui.painter();
                for i in 0..40 {
                    p.rect_filled(Rect::from_min_size(Pos2::new(area.left() + 90.0 + i as f32 * 5.0, area.bottom() - 22.0), Vec2::new(5.0, 10.0)), 0.0, heat(lo + (hi - lo) * i as f32 / 39.0));
                }
                p.text(Pos2::new(area.left() + 82.0, area.bottom() - 17.0), Align2::RIGHT_CENTER, format!("{lo:.0}"), bold(13.0), DIM);
                p.text(Pos2::new(area.left() + 298.0, area.bottom() - 17.0), Align2::LEFT_CENTER, format!("{hi:.0}{unit}"), bold(13.0), DIM);
                hover_point(ui, map, lap, &fit, |i| format!("{:.0}{unit}", read(&lap.data[i])));
                if let Some(shape) = &e.study.shape {
                    corner_names(ui, &fit, lap, &shape.corners());
                }
            });
            let side = rows(c[1], &[236.0, 214.0, -1.0]);
            card(ui, side[0], "Each tyre over this lap", |ui| {
                egui::Grid::new("tyre table").num_columns(5).spacing([22.0, 9.0]).show(ui, |ui| {
                    for h in ["", "Front left", "Front right", "Rear left", "Rear right"] { head_cell(ui, h); }
                    ui.end_row();
                    let mean = |c: usize| lap.data.iter().map(|r| r[c]).sum::<f32>() / lap.data.len() as f32;
                    let seconds = |test: &dyn Fn(&Row) -> bool| lap.data.windows(2).filter(|w| test(&w[0])).map(|w| w[1][MS] - w[0][MS]).sum::<f32>() / 1000.0;
                    let order = [2, 3, 0, 1];
                    let mut line = |name: &str, f: &dyn Fn(usize) -> (String, Color32)| { head_cell(ui, name); for w in order { let (t, c) = f(w); cell(ui, t, c); } ui.end_row(); };
                    line("Inside", &|w| (format!("{:.0} °C", mean(INNER_T + w)), INK));
                    line("Surface", &|w| (format!("{:.0} °C", mean(SURF_T + w)), INK));
                    line("Brake", &|w| (format!("{:.0} °C", mean(BRAKE_T + w)), INK));
                    line("Wear added", &|w| (format!("{:.1}%", (lap.data[lap.data.len() - 1][WEAR + w] - lap.data[0][WEAR + w]).max(0.0)), INK));
                    line("Sliding or spinning", &|w| { let s = seconds(&|r| r[SPEED] > 50.0 && wheel_state(r, w).1 == BAD); (format!("{s:.1} s"), if s > 3.0 { BAD } else { INK }) });
                });
            });
            card(ui, side[1], "Tyre life", |ui| {
                let session: Vec<&Lap> = e.study.laps.iter().filter(|l| l.meta.session == lap.meta.session).collect();
                let Some(rate) = stint::stints(&session).into_iter().find(|s| s.laps.iter().any(|i| std::ptr::eq(session[*i], lap))).and_then(|s| s.wear) else { return dim(ui, "Tyre wear is off, or this lap has none.") };
                let now: [f32; 4] = std::array::from_fn(|w| lap.data[lap.data.len() - 1][WEAR + w]);
                let worst = (0..4).max_by(|a, b| now[*a].total_cmp(&now[*b])).unwrap_or(0);
                let left = stint::laps_until(now, rate, 70.0).unwrap_or(0);
                pair(ui, "Most worn", &format!("{}, {:.0}%", WHEELS[worst], now[worst]), INK);
                pair(ui, "A lap costs", &format!("{:.1}%", rate[worst]), INK);
                pair(ui, "Laps until 70% worn", &if now[worst] >= 70.0 { "Past it".into() } else { left.to_string() }, if left <= 2 { BAD } else { GOOD });
                pair(ui, "What wear costs you", &e.study.wear_cost.map_or("Needs a longer stint".into(), |c| format!("{:.1} km/h per 10% in a 150 km/h corner", c * 10.0 * 150.0)), INK);
                dim(ui, "The last line needs 8 clean laps on one tyre and setup. Fuel burns off too, so it's what a stint costs, not the rubber alone.");
            });
            card(ui, side[2], "Balance", |ui| {
                let Some(grip) = &e.study.grip else { return dim(ui, "This lap has no wheel forces. Use UDP format 2025 or 2026.") };
                for (name, lo, hi) in [("Slow corners", 60.0, 150.0), ("Medium corners", 150.0, 200.0), ("Fast corners", 200.0, 400.0)] {
                    let (mut f, mut b, mut n) = (0.0, 0.0, 0.0f32);
                    for r in lap.data.iter().filter(|r| r[GLAT].abs() > 1.5 && (lo..hi).contains(&r[SPEED])) { let u = grip.used(r); f += u[0]; b += u[1]; n += 1.0; }
                    if n < 10.0 { continue }
                    let d = (f - b) / n * 100.0;
                    pair(ui, name, &if d > 4.0 { format!("Front works harder by {d:.0}%") } else if d < -4.0 { format!("Rear works harder by {:.0}%", -d) } else { "Even".into() }, if d.abs() > 10.0 { YELLOW } else { INK });
                }
                dim(ui, "The end that works harder is the one that lets go first.");
            });
        });
    }

    pub fn engineer(&mut self, ui: &mut Ui, e: &mut Engine) {
        page(ui, 700.0, |ui, r| {
            let s = &e.study;
            if s.corners.is_empty() { return nothing(ui, r) }
            let laps = s.like_laps();
            let best = laps.iter().map(|l| l.meta.ms).min().unwrap_or(0) as f32;
            let ideal = learn::ideal_ms(&s.corners);
            let parts = rows(r, &[104.0, -1.0]);
            card(ui, parts[0], "", |ui| {
                let (r, p) = (ui.max_rect(), ui.painter());
                p.text(r.left_top() + Vec2::new(0.0, 6.0), Align2::LEFT_TOP, format!("{:.2} s to find with corners you've already driven", (best - ideal).max(0.0) / 1000.0), head(27.0), INK);
                p.text(r.left_top() + Vec2::new(0.0, 46.0), Align2::LEFT_TOP, format!("Best lap {}, your best corners together {}. From {} laps on this tyre and setup.", clock(best), clock(ideal), laps.len()), body(14.0), DIM);
            });
            let c = cols(parts[1], &[1.25, 1.0]);
            card(ui, c[0], "What to do, against your normal laps", |ui| {
                let tips = learn::tips(&s.corners);
                if tips.is_empty() { return dim(ui, "Nothing stands out yet. Two or more clean laps on the same tyre and setup show where time goes.") }
                egui::ScrollArea::vertical().show(ui, |ui| {
                for t in tips.iter().take(12) {
                    ui.horizontal(|ui| {
                        title(ui, &t.title, INK);
                        if t.ms > 0.0 { title(ui, &format!("{:.2} s", t.ms / 1000.0), BAD); }
                        if ui.link("Show it").clicked() {
                            self.corner = s.corners.iter().position(|c| (c.at - t.at).abs() < 1.0).unwrap_or(0);
                            self.page = Page::Corners;
                        }
                    });
                    text(ui, &t.text);
                    ui.add_space(8.0);
                }
                let limits = learn::limits(&s.laps.iter().rev().take(30).collect::<Vec<_>>(), &s.corners);
                if !limits.is_empty() {
                    title(ui, "Track limits", INK);
                    let list: Vec<String> = limits.iter().take(4).map(|(name, n)| if *n == 1 { format!("{name} once") } else { format!("{name} {n} times") }).collect();
                    text(ui, &format!("Laps deleted or warned at {}.", list.join(", ")));
                }
                });
            });
            let side = rows(c[1], &[-1.0, -1.0]);
            card(ui, side[0], "How fast each corner can go", |ui| {
                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new("learned").num_columns(5).spacing([26.0, 7.0]).show(ui, |ui| {
                        for h in ["Corner", "Safe", "Max", "Last lap", "How sure"] { head_cell(ui, h); }
                        ui.end_row();
                        for c in &s.corners {
                            let Some(l) = &c.learned else { continue };
                            let (safe, max) = l.now(s.wear_cost, c.passes.last().map_or(0.0, |p| p.wear));
                            cell(ui, &c.name, INK);
                            cell(ui, format!("{safe:.0}"), GOOD);
                            cell(ui, format!("{max:.0}"), YELLOW);
                            cell(ui, c.passes.last().map_or("-".into(), |p| format!("{:.0}", p.slowest)), INK);
                            cell(ui, l.sure, DIM);
                            ui.end_row();
                        }
                    });
                    dim(ui, "Safe is a speed that held at least twice. Max adds the grip your tyres still had. In km/h.");
                });
            });
            card(ui, side[1], "Against the fastest rival", |ui| {
                let Some(rival) = &s.rival else { return dim(ui, "Drive a race or an online session, and the fastest other lap is kept to compare with.") };
                text(ui, &format!("Rival {}, you {}", clock(rival.meta.ms as f32), clock(best)));
                let mut gaps: Vec<_> = s.corners.iter().filter_map(|c| c.rival.as_ref().map(|p| (c, p, c.passes[c.best].ms - p.ms))).collect();
                gaps.sort_by(|a, b| b.2.total_cmp(&a.2));
                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new("rival").num_columns(4).spacing([26.0, 7.0]).show(ui, |ui| {
                        for h in ["Corner", "Time", "Slowest, them and you", "Braking"] { head_cell(ui, h); }
                        ui.end_row();
                        for (c, p, gap) in gaps {
                            let mine = &c.passes[c.best];
                            cell(ui, &c.name, INK);
                            cell(ui, signed(gap / 1000.0, 2), better(gap));
                            cell(ui, format!("{:.0} and {:.0}", p.slowest, mine.slowest), INK);
                            cell(ui, p.brake.zip(mine.brake).map(|(a, b)| a - b).filter(|d| d.abs() < 100.0).map_or("-".into(), |d| if d.abs() < 3.0 { "Same".into() } else { format!("{:.0} m {}", d.abs(), if d > 0.0 { "later" } else { "earlier" }) }), INK);
                            ui.end_row();
                        }
                    });
                });
            });
        });
    }

    pub fn setup(&mut self, ui: &mut Ui, e: &mut Engine) {
        page(ui, 700.0, |ui, r| {
            let last = e.study.laps.last();
            let Some(s) = e.setup.or(last.and_then(|l| l.meta.setup)) else { return nothing(ui, r) };
            let c = cols(r, &[1.0, 1.15]);
            card(ui, c[0], "Your setup", |ui| {
                for (name, lines) in setup_lines(&s) {
                    ui.add_space(3.0);
                    title(ui, name, INK);
                    for (label, value) in lines { pair(ui, label, &value, INK); }
                }
            });
            let side = rows(c[1], &[-1.0, -1.0]);
            card(ui, side[0], "Worth a test", |ui| {
                let ideas = learn::setup_ideas(&e.study.like_laps(), e.study.grip.as_ref(), Some(&s));
                if ideas.is_empty() { dim(ui, "Nothing stands out. It takes two clean laps on one setup to judge it."); }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (what, why) in &ideas {
                        title(ui, what, GOOD);
                        text(ui, why);
                        ui.add_space(6.0);
                    }
                    if !ideas.is_empty() { dim(ui, "Change one thing at a time, drive three laps, and compare below."); }
                });
            });
            card(ui, side[1], "Setups you've driven here", |ui| {
                // Same setup, tyre and kind of session together; what's dialled while driving doesn't
                // make it another setup.
                let mut groups: Vec<(SetupRow, &Meta, Vec<&Lap>)> = Vec::new();
                for l in e.study.laps.iter().filter(|l| l.clean()) {
                    let Some(own) = l.meta.setup else { continue };
                    match groups.iter_mut().find(|g| fixed(g.0) == fixed(own) && g.1.tyre == l.meta.tyre && g.1.kind() == l.meta.kind()) {
                        Some(g) => g.2.push(l),
                        None => groups.push((own, &l.meta, vec![l])),
                    }
                }
                let quickest = |g: &[&Lap]| g.iter().map(|l| l.meta.ms).min().unwrap_or(0);
                groups.sort_by_key(|g| (g.1.kind() != groups_kind(e), g.1.kind(), quickest(&g.2)));
                if groups.is_empty() { return dim(ui, "Clean laps show up here, sorted by setup.") }
                let corners: Vec<(f32, bool)> = e.study.corners.iter().filter(|c| !c.flat).map(|c| (c.passes[c.best].at, c.passes[c.best].slowest > 160.0)).collect();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut first: Option<(SetupRow, (bool, bool, u8))> = None;
                    for (own, meta, laps) in &groups {
                        let lead = first.filter(|f| f.1 == meta.kind());
                        if lead.is_none() {
                            first = Some((*own, meta.kind()));
                            dim(ui, &format!("{}{}", if meta.race { "Races" } else { "Qualifying, practice and time trial" }, if meta.rain { " in the rain" } else { "" }));
                        }
                        ui.horizontal(|ui| {
                            title(ui, &clock(quickest(laps) as f32), if lead.is_none() { OTHER } else { INK });
                            text(ui, &format!("{}, {} {}, wings {} and {}", tyre_name(meta.tyre), laps.len(), if laps.len() == 1 { "lap" } else { "laps" }, own.front_wing, own.rear_wing));
                        });
                        let c = stint::character(laps, &corners);
                        let part = |name: &str, v: Option<f32>| v.map_or(String::new(), |v| format!(", {name} {v:.0}"));
                        text(ui, &format!("Top {:.0} km/h{}{}{}", c.top, part("slow corners", c.slow), part("fast corners", c.fast), c.wear.map_or(String::new(), |w| format!(", wear {w:.1}% a lap"))));
                        if let Some((best, _)) = lead.filter(|f| fixed(f.0) != fixed(*own)) { dim(ui, &format!("Against the fastest: {}", differences(own, &best))); }
                        ui.add_space(5.0);
                    }
                });
            });
        });
    }

    pub fn overlay(&mut self, ui: &mut Ui, e: &mut Engine, s: &mut Settings) {
        page(ui, 640.0, |ui, r| {
            let live = e.driving();
            let parts = if live { vec![r] } else { rows(r, &[-1.0, 58.0]) };
            let side = cols(parts[0], &[(parts[0].width() - 330.0 - GAP).max(200.0), 330.0]);
            if !live { self.play_bar(ui, parts[1], e); }
            let view = if live { Some(View::live(e)) } else { self.play_lap(e).map(|l| View::of(l, self.ms)) };
            draw(ui, side[0], &e.study, view.as_ref(), Look::Behind, [false; 5], true);
            let mut f = overlay::frame(view.as_ref(), &e.study, s);
            f.look.moving = false;
            let full = overlay::size(&f.look);
            let scale = (side[0].width() / 1150.0 * s.overlay.size / 100.0).min((side[0].width() - 24.0) / full.x);
            let at = Pos2::new(side[0].center().x - full.x * scale / 2.0, side[0].bottom() - full.y * scale - 14.0);
            overlay::paint(&ui.painter().with_clip_rect(side[0]), at, scale, &f);
            card(ui, side[1], "Over the game", |ui| {
                switch(ui, &mut s.overlay.on, "Show the overlay");
                ui.add_enabled_ui(s.overlay.on, |ui| switch(ui, &mut s.overlay.moving, "Move it with the mouse"));
                dim(ui, if s.overlay.moving { "Drag the panel where you want it, then switch this off." } else { "Clicks go through it to the game. Run F1 25 in borderless or windowed mode." });
                if s.overlay.on && chip(ui, "Put it top left", false) { s.overlay.at = Some([60.0, 60.0]); }
                ui.add_space(6.0);
                title(ui, "Parts", INK);
                switch(ui, &mut s.overlay.inputs, "Inputs");
                switch(ui, &mut s.overlay.speed, "Speed and gear");
                switch(ui, &mut s.overlay.corner, "Corner limit");
                switch(ui, &mut s.overlay.tyres, "Tyres");
                ui.add_space(6.0);
                title(ui, "Compare with", INK);
                let mut others = vec![(Versus::Best, "Best lap"), (Versus::Line, "Line"), (Versus::Rival, "Rival")];
                if !e.study.friends.is_empty() || s.versus == Versus::Friend { others.push((Versus::Friend, "Friend")); }
                others.push((Versus::Off, "Off"));
                pick(ui, &mut s.versus, &others);
                ui.add_space(6.0);
                ui.spacing_mut().slider_width = ui.available_width() - 72.0;
                for (name, value, lo, hi) in [("Size", &mut s.overlay.size, 50.0, 200.0), ("Background", &mut s.overlay.background, 0.0, 100.0)] {
                    dim(ui, name);
                    ui.add(egui::Slider::new(value, lo..=hi).step_by(5.0).fixed_decimals(0).suffix("%").trailing_fill(true));
                }
                ui.add_space(6.0);
                title(ui, "For your ears", INK);
                switch(ui, &mut s.beeps, "Beep for the braking point");
                switch(ui, &mut s.voice, "Say each lap time and the biggest loss");
                if s.beeps || s.voice {
                    dim(ui, "Volume");
                    ui.add(egui::Slider::new(&mut s.volume, 5.0..=100.0).step_by(5.0).fixed_decimals(0).suffix("%").trailing_fill(true));
                }
                if s.beeps { dim(ui, "A low beep a second before, a high one when to brake. It's the latest point you've braked at and still made the corner."); }
            });
        });
    }

    pub fn connect(&mut self, ui: &mut Ui, e: &mut Engine, s: &mut Settings) {
        page(ui, 560.0, |ui, r| {
            let c = cols(Rect::from_min_size(r.min, Vec2::new(r.width(), r.height().min(430.0))), &[1.0, 1.0]);
            card(ui, c[0], "In the game: Settings, Telemetry Settings", |ui| {
                for (name, value) in [("UDP Telemetry", "On".to_string()), ("UDP Broadcast Mode", "Off".into()), ("UDP IP Address", "127.0.0.1".into()), ("UDP Port", s.port.to_string()), ("UDP Send Rate", "60 Hz".into()), ("UDP Format", "2025, or 2026 with the Season Pack".into())] {
                    pair(ui, name, &value, INK);
                }
                ui.add_space(8.0);
                text(ui, "Playing on a console? Use this PC's own IP address instead of 127.0.0.1.");
                dim(ui, "Laps save by themselves while you drive. Nothing leaves this PC, and the app only listens: it never touches the game.");
            });
            card(ui, c[1], "Connection", |ui| {
                let (words, colour) = if e.connected() { ("Receiving", GOOD) } else { ("Nothing yet", DIM) };
                pair(ui, "Status", words, colour);
                pair(ui, "Format", &if e.format == 0 { "-".into() } else { e.format.to_string() }, INK);
                pair(ui, "Packets so far", &e.packets.to_string(), INK);
                pair(ui, "Wheel data", if e.now[LOAD] > 0.0 { "Yes" } else { "Only while you drive" }, INK);
                ui.horizontal(|ui| {
                    text(ui, "Port");
                    let field = ui.add(egui::TextEdit::singleline(&mut self.port).desired_width(80.0));
                    if field.lost_focus() {
                        match self.port.trim().parse::<u16>().ok().filter(|p| *p >= 1024) { Some(p) => s.port = p, None => self.port = s.port.to_string() }
                    }
                });
                let problem = self.shared.port_problem.lock().unwrap().clone().or_else(|| e.problem.clone());
                if let Some(problem) = problem { ui.label(RichText::new(problem).font(bold(14.0)).color(BAD)); }
            });
        });
    }

    pub fn settings(&mut self, ui: &mut Ui, _: &mut Engine, _: &mut Settings) {
        page(ui, 760.0, |ui, r| {
            let parts = rows(r, &[128.0, -1.0]);
            let top = cols(parts[0], &[1.0, 1.0]);
            card(ui, top[0], "Your laps", |ui| {
                dim(ui, "Kept on this PC, one small file per lap. Spotter recordings can be read in too: every lap you drove in them is added.");
                ui.horizontal(|ui| {
                    if chip(ui, "Open the folder", false) { let _ = std::fs::create_dir_all(&self.dir); let _ = std::process::Command::new("explorer").arg(&self.dir).spawn(); }
                    if !self.busy.load(Ordering::Relaxed) && chip(ui, "Add laps from recordings", false) { self.read_recordings(); }
                });
            });
            card(ui, top[1], "What happened", |ui| {
                let (words, good) = self.said.lock().unwrap().clone();
                ui.label(RichText::new(if words.is_empty() { "Imports and exports report here." } else { &words }).font(bold(14.0)).color(if words.is_empty() { DIM } else if good { GOOD } else { BAD }));
            });
            card(ui, parts[1], "Track maps", |ui| {
                ui.horizontal(|ui| {
                    if !self.busy.load(Ordering::Relaxed) && chip(ui, "Import maps", true) { self.import_maps(); }
                    dim(ui, "From Telemetralise or Spotter. An import replaces your map of that track; the old one is kept as a backup.");
                });
                ui.add_space(6.0);
                let w = ui.available_width();
                let across = (w / 270.0).floor().max(1.0);
                let size = Vec2::new((w - GAP * (across - 1.0)) / across, 66.0);
                let area = ui.available_rect_before_wrap();
                for (i, (id, name)) in track::NAMES.iter().enumerate() {
                    let at = area.min + Vec2::new((i % across as usize) as f32 * (size.x + GAP), (i / across as usize) as f32 * (size.y + 8.0));
                    let r = Rect::from_min_size(at, size);
                    ui.painter().rect_stroke(r, 9.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                    let words = r.min + Vec2::new(74.0, 14.0);
                    let Some(shape) = self.map_of(*id) else {
                        ui.painter().text(words, Align2::LEFT_TOP, *name, bold(13.5), DIM);
                        ui.painter().text(words + Vec2::new(0.0, 19.0), Align2::LEFT_TOP, "Draws itself from your laps", body(12.0), DIM);
                        continue;
                    };
                    let fit = Fit::new(shape.outline.iter().copied(), Rect::from_min_size(r.min + Vec2::new(10.0, 9.0), Vec2::new(54.0, 48.0)), false);
                    ui.painter().add(Shape::closed_line(shape.outline.iter().step_by(4).map(|p| fit.at(*p)).collect(), Stroke::new(1.8, INK)));
                    ui.painter().text(words, Align2::LEFT_TOP, *name, bold(13.5), INK);
                    ui.painter().text(words + Vec2::new(0.0, 19.0), Align2::LEFT_TOP, format!("{:.2} km", shape.length_m / 1000.0), body(12.0), DIM);
                    let b = Rect::from_min_size(Pos2::new(r.right() - 72.0, r.center().y - 15.0), Vec2::new(62.0, 30.0));
                    if ui.put(b, egui::Button::new(RichText::new("Export").font(bold(12.5))).wrap_mode(egui::TextWrapMode::Extend)).clicked() && !self.busy.load(Ordering::Relaxed) {
                        self.export_map(name, track::export(&shape));
                    }
                }
            });
        });
    }

    /// A file job on the side may have changed the track that's open.
    pub fn take_changes(&mut self, e: &mut Engine) {
        if self.reload.swap(false, Ordering::Relaxed) {
            self.maps.borrow_mut().clear();
            let track = e.track;
            e.track = None;
            if let Some(t) = track.or(tracks(&self.dir).first().copied()) { e.open_track(t); }
        }
    }

    pub fn share_lap(&self, lap: &Lap) {
        let mut lap = lap.clone();
        lap.meta.friend = true;
        let name = file_name(&lap, "lap");
        self.job(move |say| {
            let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter("Lap", &["lap"]).save_file() else { return };
            match lap.write(&path) { Ok(()) => say(format!("Saved {}. It holds the lap and its setup, no names.", path.display()), true), Err(e) => say(e.to_string(), false) }
        });
    }

    pub fn save_table(&self, lap: &Lap) {
        let (name, lap) = (file_name(lap, "csv"), lap.clone());
        self.job(move |say| {
            let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter("Table", &["csv"]).save_file() else { return };
            match std::fs::write(&path, lap.table()) { Ok(()) => say(format!("Saved {}", path.display()), true), Err(e) => say(e.to_string(), false) }
        });
    }

    pub fn add_friends(&self) {
        let dir = self.dir.clone();
        self.job(move |say| {
            let Some(files) = rfd::FileDialog::new().add_filter("Lap", &["lap"]).pick_files() else { return };
            let (words, good) = add_laps(&dir, &files);
            say(words, good);
        });
    }

    /// Runs a file job on its own thread, so the window and the telemetry never wait for a dialog.
    fn job(&self, work: impl FnOnce(&dyn Fn(String, bool)) + Send + 'static) {
        let (busy, said, reload) = (self.busy.clone(), self.said.clone(), self.reload.clone());
        busy.store(true, Ordering::Relaxed);
        std::thread::spawn(move || {
            work(&|words, good| *said.lock().unwrap() = (words, good));
            reload.store(true, Ordering::Relaxed);
            busy.store(false, Ordering::Relaxed);
        });
    }

    fn export_map(&self, name: &str, content: String) {
        let file: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect::<String>().replace(' ', "-");
        self.job(move |say| {
            let Some(path) = rfd::FileDialog::new().set_file_name(format!("map-{file}.json")).add_filter("Track map", &["json"]).save_file() else { return };
            match std::fs::write(&path, content) { Ok(()) => say(format!("Saved {}", path.display()), true), Err(e) => say(e.to_string(), false) }
        });
    }

    fn import_maps(&self) {
        let dir = self.dir.clone();
        self.job(move |say| {
            let Some(files) = rfd::FileDialog::new().add_filter("Track map", &["json"]).pick_files() else { return };
            let (mut good, mut bad) = (Vec::new(), Vec::new());
            for f in files {
                match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| track::import(&dir, &t)) {
                    Ok(t) => good.push(track::name(t)),
                    Err(e) => bad.push(format!("{} ({e})", f.file_name().unwrap_or_default().to_string_lossy())),
                }
            }
            let mut words = String::new();
            if !good.is_empty() { words += &format!("Imported {}. ", good.join(", ")); }
            if !bad.is_empty() { words += &format!("Nothing changed for {}.", bad.join(", ")); }
            say(words, bad.is_empty());
        });
    }

    fn read_recordings(&self) {
        let dir = self.dir.clone();
        self.job(move |say| {
            let start = dirs::document_dir().map(|d| d.join("Spotter").join("recordings")).filter(|d| d.exists());
            let mut dialog = rfd::FileDialog::new().add_filter("Recording", &["bin"]);
            if let Some(start) = start { dialog = dialog.set_directory(start); }
            let Some(files) = dialog.pick_files() else { return };
            let (total, mut laps) = (files.len(), 0);
            for (i, f) in files.iter().enumerate() {
                say(format!("Reading {} of {total}, {laps} laps so far", i + 1), true);
                laps += read_recording(&dir, f);
            }
            say(format!("Added {laps} laps from {total} recordings."), laps > 0);
        });
    }
}

/// The kind of session the study is about now.
fn groups_kind(e: &Engine) -> (bool, bool, u8) {
    e.study.kind.or(e.study.laps.last().map(|l| l.meta.kind())).unwrap_or_default()
}

fn file_name(lap: &Lap, kind: &str) -> String {
    let name: String = track::name(lap.meta.track).to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let ms = lap.meta.ms;
    format!("{name}-{}.{:02}.{:03}.{kind}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Adds laps other people shared. They're marked as theirs whatever the file says.
pub fn add_laps(dir: &std::path::Path, files: &[std::path::PathBuf]) -> (String, bool) {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for f in files {
        let known = |l: &Lap| track::NAMES.iter().any(|t| t.0 == l.meta.track);
        match Lap::load(f).filter(known) {
            Some(mut lap) => {
                // Its own id, or your own lap coming back would be two laps with one name.
                lap.meta.session = !lap.meta.session;
                (lap.meta.friend, lap.meta.rival, lap.meta.at) = (true, false, crate::engine::unix_now());
                match lap.save(dir) { Ok(()) => good.push(format!("{} {}", track::name(lap.meta.track), clock(lap.meta.ms as f32))), Err(e) => bad.push(e.to_string()) }
            }
            None => bad.push(f.file_name().unwrap_or_default().to_string_lossy().into_owned()),
        }
    }
    let mut words = String::new();
    if !good.is_empty() { words += &format!("Added {}. ", good.join(", ")); }
    if !bad.is_empty() { words += &format!("Not a lap file: {}.", bad.join(", ")); }
    (words, bad.is_empty())
}

#[test]
fn a_shared_lap_arrives_as_a_friends() {
    let dir = std::env::temp_dir().join("telemetralise-share-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut lap = crate::lap::tests::fake(80_000);
    lap.meta.track = 5;
    let file = dir.join(file_name(&lap, "lap"));
    lap.write(&file).unwrap();
    std::fs::write(dir.join("junk.lap"), [0u8; 50]).unwrap();
    assert!(add_laps(&dir, std::slice::from_ref(&file)).1);
    assert!(!add_laps(&dir, &[dir.join("junk.lap")]).1);
    let study = Study::load(&dir, 5);
    assert_eq!((study.laps.len(), study.friends.len(), study.friends[0].meta.ms), (0, 1, 80_000));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Puts a recording's laps with the rest. Returns how many it had.
pub fn read_recording(dir: &std::path::Path, file: &std::path::Path) -> usize {
    let Ok(capture) = Capture::open(file) else { return 0 };
    let when = std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    let mut engine = Engine::default();
    (engine.dir, engine.clock) = (dir.to_path_buf(), when);
    let mut laps = 0;
    for (_, packet) in capture {
        engine.feed(&packet);
        laps += std::mem::take(&mut engine.news).len();
    }
    laps
}

pub fn nothing(ui: &mut Ui, r: Rect) {
    card(ui, Rect::from_min_size(r.min, Vec2::new(r.width(), 96.0)), "", |ui| {
        title(ui, "No laps yet", INK);
        text(ui, "Drive a whole lap and it shows up here. The Connect page has the game's settings. Already recorded with Spotter? Settings can read those laps in.");
    });
}

/// The value under the mouse on a small map.
pub fn hover_point(ui: &mut Ui, r: Rect, lap: &Lap, fit: &Fit, words: impl Fn(usize) -> String) -> Option<usize> {
    let mouse = ui.interact(r, ui.id().with("hover map"), Sense::hover()).hover_pos()?;
    let (i, d) = lap.data.iter().enumerate().map(|(i, r)| (i, fit.at([r[X], r[Z]]).distance(mouse))).min_by(|a, b| a.1.total_cmp(&b.1))?;
    if d > 30.0 { return None }
    let at = fit.at([lap.data[i][X], lap.data[i][Z]]);
    let p = ui.painter();
    p.circle(at, 6.0, INK, Stroke::new(2.0, RAIL));
    let galley = p.layout_no_wrap(words(i), bold(14.0), INK);
    let b = Rect::from_min_size(at + Vec2::new(12.0, -30.0), galley.size() + Vec2::new(16.0, 8.0));
    p.rect_filled(b, 6.0, RAIL);
    p.galley(b.min + Vec2::new(8.0, 4.0), galley, INK);
    Some(i)
}

/// Corner numbers beside the track, on whichever side is freer.
pub fn corner_names(ui: &Ui, fit: &Fit, lap: &Lap, corners: &[(String, f32)]) {
    let line: Vec<Pos2> = lap.data.iter().step_by(4).map(|r| fit.at([r[X], r[Z]])).collect();
    for (name, at) in corners {
        let (a, b, c) = (at - 20.0, at + 20.0, fit.at([lap.at(X, *at), lap.at(Z, *at)]));
        let d = (fit.at([lap.at(X, b), lap.at(Z, b)]) - fit.at([lap.at(X, a), lap.at(Z, a)])).normalized();
        let side = [Vec2::new(d.y, -d.x), Vec2::new(-d.y, d.x)].map(|n| c + n * 17.0);
        let free = |q: Pos2| line.iter().map(|p| p.distance(q)).fold(f32::MAX, f32::min);
        let q = if free(side[0]) >= free(side[1]) { side[0] } else { side[1] };
        ui.painter().text(q, Align2::CENTER_CENTER, name.rsplit(' ').next().unwrap_or(name), bold(12.5), DIM);
    }
}

type Lines = Vec<(&'static str, Vec<(&'static str, String)>)>;

fn setup_lines(s: &SetupRow) -> Lines {
    let n = |v: u8| v.to_string();
    vec![
        ("Wings", vec![("Front", n(s.front_wing)), ("Rear", n(s.rear_wing))]),
        ("Differential", vec![("On throttle", format!("{}%", s.on_throttle)), ("Off throttle", format!("{}%", s.off_throttle)), ("Engine braking", format!("{}%", s.engine_braking))]),
        ("Suspension", vec![("Front, rear", format!("{}, {}", s.front_suspension, s.rear_suspension)), ("Anti-roll bars", format!("{}, {}", s.front_anti_roll_bar, s.rear_anti_roll_bar)), ("Ride height", format!("{}, {}", s.front_ride_height, s.rear_ride_height))]),
        ("Geometry", vec![("Camber", format!("{:.2}°, {:.2}°", s.front_camber, s.rear_camber)), ("Toe", format!("{:.2}°, {:.2}°", s.front_toe, s.rear_toe))]),
        ("Brakes", vec![("Pressure", format!("{}%", s.brake_pressure)), ("Front bias", format!("{}%", s.brake_bias))]),
        ("Tyre pressure", vec![("Front left, right", format!("{:.1}, {:.1} psi", s.tyre_pressure[2], s.tyre_pressure[3])), ("Rear left, right", format!("{:.1}, {:.1} psi", s.tyre_pressure[0], s.tyre_pressure[1]))]),
    ]
}

/// "Front wing 28 instead of 30, ..."
fn differences(own: &SetupRow, other: &SetupRow) -> String {
    let (a, b) = (setup_lines(own), setup_lines(other));
    let list: Vec<String> = a.iter().zip(&b).flat_map(|((group, x), (_, y))| x.iter().zip(y).filter(|(p, q)| p.1 != q.1).map(move |(p, q)| format!("{} {} {} instead of {}", group.to_lowercase(), p.0.to_lowercase(), p.1, q.1))).collect();
    if list.is_empty() { "the same setup on another tyre".into() } else { list.join("; ") }
}

/// Used by the pages that show laps side by side.
pub fn find<'a>(study: &'a Study, k: Option<super::Key>) -> Option<&'a Lap> {
    study.laps.iter().find(|l| Some(key(l)) == k)
}
