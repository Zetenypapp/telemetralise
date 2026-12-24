//! Drawing the track: from behind the car, from above, or all of it.

use eframe::egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2};

use super::overlay::View;
use super::theme::*;
use super::App;
use crate::engine::{Engine, Study};
use crate::lap::*;
use crate::track::Shape as Track;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    Behind,
    Above,
    Whole,
}

/// Fits a set of points into a rectangle. Longer than wide turns with the window.
pub struct Fit {
    centre: [f32; 2],
    scale: f32,
    middle: Pos2,
    turned: bool,
}

impl Fit {
    pub fn new(points: impl Iterator<Item = [f32; 2]>, r: Rect, may_turn: bool) -> Self {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in points {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let (w, h) = ((hi[0] - lo[0]).max(1.0), (hi[1] - lo[1]).max(1.0));
        let turned = may_turn && (h > w) == (r.width() > r.height());
        let (a, b) = if turned { (h, w) } else { (w, h) };
        Self { centre: [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], scale: (r.width() / a).min(r.height() / b), middle: r.center(), turned }
    }

    pub fn at(&self, p: [f32; 2]) -> Pos2 {
        let (x, z) = ((p[0] - self.centre[0]) * self.scale, (p[1] - self.centre[1]) * self.scale);
        self.middle + if self.turned { Vec2::new(z, -x) } else { Vec2::new(x, z) }
    }
}

fn xz(lap: &Lap, m: f32) -> [f32; 2] {
    [lap.at(X, m), lap.at(Z, m)]
}

/// Which way the lap goes at this point.
fn way(lap: &Lap, m: f32, reach: f32) -> [f32; 2] {
    let (a, b) = (xz(lap, m - reach), xz(lap, m + reach));
    let (x, z) = (b[0] - a[0], b[1] - a[1]);
    let len = x.hypot(z).max(0.001);
    [x / len, z / len]
}

pub fn pedal_colour(r: &Row) -> Color32 {
    if r[BRK] > 5.0 { BAD } else if r[THR] >= 95.0 { GOOD } else if r[THR] < 8.0 { YELLOW } else { PALE }
}

/// A small whole-track map: a colour for every 5 metres, and dots.
pub fn small(p: &Painter, r: Rect, lap: &Lap, colour: impl Fn(usize) -> Color32, dots: &[([f32; 2], Color32)], width: f32) -> Fit {
    let fit = Fit::new(lap.data.iter().map(|r| [r[X], r[Z]]), r.shrink(14.0), true);
    let points: Vec<Pos2> = lap.data.iter().map(|r| fit.at([r[X], r[Z]])).collect();
    p.add(Shape::line(points.clone(), Stroke::new(width + 5.0, LINE)));
    // Runs of one colour as one line.
    let mut from = 0;
    for i in 1..points.len() {
        if i + 1 == points.len() || colour(i) != colour(from) {
            p.add(Shape::line(points[from..=i].to_vec(), Stroke::new(width, colour(from))));
            from = i;
        }
    }
    for (at, colour) in dots {
        p.circle(fit.at(*at), 7.0, *colour, Stroke::new(2.0, RAIL));
    }
    fit
}

/// The next thing to do on the line to drive: big words, small words, colour.
pub fn cue(study: &Study, m: f32) -> Option<(String, String, Color32)> {
    let guide = study.guide.as_ref()?;
    let length = guide.meta.length;
    let next = study.corners.iter().filter_map(|c| {
        // Where the line to drive comes from: the rival or the driver's own best pass.
        let p = c.rival.as_ref().filter(|r| r.ms + 200.0 < c.passes[c.best].ms).unwrap_or(&c.passes[c.best]);
        p.brake.filter(|_| !c.flat).map(|b| (c, p, b))
    }).collect::<Vec<_>>();
    let (c, p, brake, wrap) = next.iter().find(|(_, p, _)| m < p.at + 10.0).map(|(c, p, b)| (c, p, *b, 0.0)).or_else(|| next.first().map(|(c, p, b)| (c, p, *b, length)))?;
    let to = format!("{}, gear {}, {:.0} km/h", c.name, p.gear, p.slowest);
    let d = brake + wrap - m;
    let here = guide.row(m);
    let far = format!("{} in {:.0} m", c.name, (d / 50.0).round() * 50.0);
    Some(if d <= 0.0 && here[BRK] > 20.0 { ("Brake".into(), to, BAD) }
        else if d <= 0.0 { ("Turn in".into(), format!("Slowest {:.0} km/h", p.slowest), YELLOW) }
        else if d < 250.0 { (format!("Brake in {:.0} m", (d / 10.0).ceil() * 10.0), to, YELLOW) }
        else if here[THR] < 8.0 && here[BRK] < 6.0 { ("Lift".into(), "Wait for the front to grip".into(), YELLOW) }
        else if here[THR] < 95.0 && here[BRK] < 6.0 { (format!("Hold {:.0}% throttle", (here[THR] / 10.0).round() * 10.0), far, PALE) }
        else { ("Flat out".into(), far, GOOD) })
}

struct Camera {
    centre: [f32; 2],
    ahead: [f32; 2],
    r: Rect,
    look: Look,
    scale: f32,
    origin: Pos2,
}

impl Camera {
    fn at(&self, p: [f32; 2]) -> Option<Pos2> {
        let (u, v) = (p[0] - self.centre[0], p[1] - self.centre[1]);
        let right = u * -self.ahead[1] + v * self.ahead[0];
        let front = u * self.ahead[0] + v * self.ahead[1];
        if self.look != Look::Behind {
            return Some(self.origin + Vec2::new(right * self.scale, -front * self.scale));
        }
        // 17 m behind and 9.5 m up.
        let q = front + 17.0;
        let f = self.r.height() * 0.95;
        (q > 3.0).then(|| Pos2::new(self.r.center().x + right * f / q, self.r.top() + self.r.height() * 0.2 + 9.5 * f / q))
    }

    fn quad(&self, mesh: &mut Mesh, p: [[f32; 2]; 4], colour: Color32) -> Option<[Pos2; 4]> {
        let q = [self.at(p[0])?, self.at(p[1])?, self.at(p[2])?, self.at(p[3])?];
        quad(mesh, q, colour);
        Some(q)
    }
}

#[derive(serde::Deserialize)]
struct Part {
    fill: String,
    points: Vec<[f32; 2]>,
    tris: Vec<usize>,
    wheel: i32,
    damage: i32,
    #[serde(default)]
    hub: Option<[f32; 2]>,
}

/// Spotter's car drawing, in metres: forward, right.
fn car() -> &'static [Part] {
    use std::sync::OnceLock;
    #[derive(serde::Deserialize)]
    struct Car {
        parts: Vec<Part>,
    }
    static CAR: OnceLock<Vec<Part>> = OnceLock::new();
    CAR.get_or_init(|| serde_json::from_str::<Car>(include_str!("../../assets/car.json")).expect("the car").parts)
}

/// `wheel` colours the four tyres; like the game's, they run rear left, rear right, front left, front right.
pub fn draw_car(mesh: &mut Mesh, to: impl Fn([f32; 2]) -> Option<Pos2>, paint: Color32, alpha: f32, wheel: impl Fn(usize) -> Color32) {
    for part in car().iter().filter(|p| p.fill != "susp") {
        let hub = part.hub.unwrap_or([0.0; 2]);
        let colour = if part.wheel >= 0 { wheel(part.wheel as usize % 4) } else if part.damage >= 0 { paint } else { Color32::from_rgb(35, 39, 46) };
        let points: Option<Vec<Pos2>> = part.points.iter().map(|p| to([p[0] + hub[0], p[1] + hub[1]])).collect();
        let Some(points) = points else { continue };
        let first = mesh.vertices.len() as u32;
        for p in points {
            mesh.colored_vertex(p, colour.gamma_multiply(alpha));
        }
        for t in part.tris.chunks_exact(3) {
            mesh.add_triangle(first + t[0] as u32, first + t[1] as u32, first + t[2] as u32);
        }
    }
}

/// `bare` leaves out every line and ghost: a stand-in for the game behind the overlay's preview.
pub fn draw(ui: &Ui, r: Rect, study: &Study, view: Option<&View>, look: Look, layers: [bool; 5], bare: bool) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let driven_lap = study.best_lap();
    let (Some(shape), Some(best)) = (&study.fine, driven_lap.or(study.middle.as_ref())) else {
        p.rect_filled(r, 11.0, PANEL);
        p.text(r.center(), Align2::CENTER_CENTER, "The map shows once you've driven a whole lap here.", body(14.0), DIM);
        return;
    };
    // Before the first lap there's a road, but nothing driven to show on it.
    let layers = if driven_lap.is_some() { layers } else { [false, false, layers[2], layers[3], layers[4]] };
    let friend = study.friends.last().filter(|_| layers[4]);
    let guide = study.guide.as_ref().unwrap_or(best);
    let m = view.map_or(0.0, |v| v.metres);
    let me = view.map_or(xz(best, 0.0), |v| [v.row[X], v.row[Z]]);
    let whole = look == Look::Whole;
    let mut cam = Camera { centre: me, ahead: way(guide, m, 25.0), r, look, scale: r.height() / 80.0, origin: Pos2::new(r.center().x, r.top() + r.height() * 0.72) };
    if whole {
        let room = Rect::from_min_max(r.min + Vec2::new(30.0, 104.0), r.max - Vec2::new(30.0, 28.0));
        let fit = Fit::new(shape.outline.iter().copied(), room, true);
        cam = Camera { centre: fit.centre, ahead: if fit.turned { [1.0, 0.0] } else { [0.0, -1.0] }, scale: fit.scale, origin: room.center(), ..cam };
    }
    p.rect_filled(r, 11.0, Color32::from_rgb(16, 27, 22));
    if look == Look::Behind {
        p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), r.height() * 0.2)), 11.0, Color32::from_rgb(15, 18, 21));
    }
    let (behind, ahead) = if whole { (0.0, shape.length_m) } else if look == Look::Behind { (14.0, 420.0) } else { (45.0, 100.0) };
    let from = if whole { 0.0 } else { m - behind };
    road(&p, &cam, shape, from, m + ahead, whole);

    let lines = |mesh: &mut Mesh, lap: &Lap, half: f32, to: f32, colour: &dyn Fn(&Row) -> Color32| {
        let n = lap.data.len();
        let half = if look == Look::Behind { half } else { half.max(1.3 / cam.scale) };
        let side = |i: usize| { let d = way(lap, i as f32 * STEP, STEP); let (x, z) = (lap.data[i][X], lap.data[i][Z]); [[x + d[1] * half, z - d[0] * half], [x - d[1] * half, z + d[0] * half]] };
        let a = (from.max(0.0) / STEP) as usize;
        for i in (a..((to / STEP) as usize).min(n - 1)).rev() {
            let (s, e) = (side(i), side(i + 1));
            cam.quad(mesh, [s[0], s[1], e[1], e[0]], colour(&lap.data[i]));
        }
    };
    let end = (m + ahead).min(shape.length_m);
    let mut mesh = Mesh::default();
    let drive = |mesh: &mut Mesh| if layers[0] && !bare { lines(mesh, guide, if whole { 2.0 / cam.scale } else { 0.45 }, end, &pedal_colour); };
    if !whole { drive(&mut mesh); }
    if !bare {
        if let Some(rival) = study.rival.as_ref().filter(|_| layers[2]) { lines(&mut mesh, rival, 0.13, end, &|_| Color32::from_rgb(185, 189, 195)); }
        if let Some(friend) = friend { lines(&mut mesh, friend, 0.13, end, &|_| FRIEND); }
        if layers[1] { lines(&mut mesh, best, 0.13, end, &|_| OTHER); }
        if let Some(v) = view.filter(|_| layers[3]) {
            let driven = v.driven(from.max(0.0), m);
            let half = if look == Look::Behind { 0.2 } else { 1.6 / cam.scale };
            for w in driven.windows(2) {
                let (a, b) = ([w[0].1[X], w[0].1[Z]], [w[1].1[X], w[1].1[Z]]);
                let (x, z) = (b[0] - a[0], b[1] - a[1]);
                let len = x.hypot(z);
                if len < 0.05 || len > 60.0 { continue; }
                let (x, z) = (x / len * half, z / len * half);
                cam.quad(&mut mesh, [[a[0] + z, a[1] - x], [a[0] - z, a[1] + x], [b[0] - z, b[1] + x], [b[0] + z, b[1] - x]], MINE);
            }
        }
    }
    if whole { drive(&mut mesh); }
    p.add(Shape::mesh(mesh));
    if layers[0] && !bare && !whole {
        for c in &study.corners {
            let pass = &c.passes[c.best];
            let Some(b) = pass.brake.filter(|b| !c.flat && *b > m - 10.0 && *b < end - 20.0) else { continue };
            let (at, d) = (xz(guide, b), way(guide, b, 5.0));
            let mut mesh = Mesh::default();
            let bar = |s: f32, f: f32| [at[0] - d[1] * s + d[0] * f, at[1] + d[0] * s + d[1] * f];
            cam.quad(&mut mesh, [bar(-7.0, 0.0), bar(7.0, 0.0), bar(7.0, 1.6), bar(-7.0, 1.6)], BAD);
            p.add(Shape::mesh(mesh));
            if let Some(q) = cam.at(at).filter(|_| b > m) {
                p.text(q - Vec2::new(0.0, 12.0), Align2::CENTER_BOTTOM, "BRAKE", bold(13.0), Color32::WHITE);
            }
        }
    }
    let Some(view) = view else { return };
    let place = |lap: &Lap, m: f32, colour: Color32, alpha: f32| car_at(&p, &cam, xz(lap, m), way(lap, m, 6.0), colour, alpha);
    if !bare {
        if let Some(rival) = study.rival.as_ref().filter(|_| layers[2]) { place(rival, rival.metres_at(view.row[MS]), RIVAL, 0.62); }
        if let Some(friend) = friend { place(friend, friend.metres_at(view.row[MS]), FRIEND, 0.62); }
        if layers[1] { place(best, best.metres_at(view.row[MS]), OTHER, 0.68); }
    }
    car_at(&p, &cam, me, way(guide, m, 6.0), MINE, 1.0);
}

fn car_at(p: &Painter, cam: &Camera, at: [f32; 2], d: [f32; 2], colour: Color32, alpha: f32) {
    if cam.look == Look::Whole {
        if let Some(q) = cam.at(at) { p.circle(q, 8.0, colour, Stroke::new(2.0, RAIL)); }
        return;
    }
    let mut mesh = Mesh::default();
    draw_car(&mut mesh, |v| cam.at([at[0] + d[0] * v[0] - d[1] * v[1], at[1] + d[1] * v[0] + d[0] * v[1]]), colour, alpha, |_| Color32::from_rgb(10, 11, 13));
    p.add(Shape::mesh(mesh));
}

fn road(p: &Painter, cam: &Camera, shape: &Track, from: f32, to: f32, whole: bool) {
    let n = shape.outline.len();
    let step = shape.length_m / n as f32;
    let half = |side: &[f32], i: usize| side.get(i).copied().filter(|v| *v > 1.0).unwrap_or(6.0);
    let (left, right) = (shape.edge(0, |i| half(&shape.left, i)), shape.edge(1, |i| half(&shape.right, i)));
    let list: Vec<usize> = ((from / step).floor() as i32..(to / step).ceil() as i32).rev().map(|i| i.rem_euclid(n as i32) as usize).take(n).collect();
    let mut mesh = Mesh::default();
    let mut edges = Vec::new();
    for i in &list {
        let j = (i + 1) % n;
        if let Some(q) = cam.quad(&mut mesh, [left[*i], right[*i], right[j], left[j]], Color32::from_rgb(51, 55, 62)) {
            edges.push([q[0], q[3]]);
            edges.push([q[1], q[2]]);
        }
    }
    p.add(Shape::mesh(mesh));
    if whole {
        return;
    }
    for e in edges {
        p.line_segment(e, Stroke::new(1.5, Color32::from_rgb(217, 221, 226)));
    }
    if shape.ground.len() != n {
        return;
    }
    let mut mesh = Mesh::default();
    for side in 0..2 {
        let (inner, outer) = (shape.edge(side, |i| shape.ground[i][side].kerb_in), shape.edge(side, |i| shape.ground[i][side].kerb_out));
        for i in &list {
            let j = (i + 1) % n;
            let real = |i: usize| { let g = shape.ground[i][side]; g.kerb_in > 0.0 && g.kerb_out > g.kerb_in };
            if !real(*i) || !real(j) { continue; }
            cam.quad(&mut mesh, [inner[*i], outer[*i], outer[j], inner[j]], if i % 2 == 1 { INK } else { Color32::from_rgb(210, 58, 58) });
        }
    }
    p.add(Shape::mesh(mesh));
}

impl App {
    pub fn map(&mut self, ui: &mut Ui, e: &mut Engine) {
        page(ui, 640.0, |ui, r| {
            let live = e.driving();
            let parts = if live { vec![r] } else { rows(r, &[-1.0, 58.0]) };
            let side = cols(parts[0], &[(parts[0].width() - 320.0 - GAP).max(200.0), 320.0]);
            if !live { self.play_bar(ui, parts[1], e); }
            let played = if live { None } else { self.play_lap(e) };
            let view = if live { Some(View::live(e)) } else { played.map(|l| View::of(l, self.ms)) };
            draw(ui, side[0], &e.study, view.as_ref(), self.map_view, self.layers, false);
            if let Some((big, small, colour)) = view.as_ref().and_then(|v| cue(&e.study, v.metres)) {
                let p = ui.painter();
                let galley = p.layout_no_wrap(big, head(32.0), colour);
                let under = p.layout_no_wrap(small, bold(15.0), INK);
                let b = Rect::from_min_size(side[0].min + Vec2::splat(14.0), Vec2::new(galley.size().x.max(under.size().x).max(200.0) + 36.0, 76.0));
                p.rect_filled(b, 11.0, Color32::from_rgba_unmultiplied(12, 14, 17, 225));
                p.rect_filled(Rect::from_min_size(b.min, Vec2::new(6.0, b.height())), ROUND_LEFT, colour);
                p.galley(b.min + Vec2::new(20.0, 8.0), galley, colour);
                p.galley(b.min + Vec2::new(20.0, 48.0), under, INK);
            }
            let bar = Rect::from_min_size(side[0].right_top() + Vec2::new(-306.0, 12.0), Vec2::new(294.0, 40.0));
            let mut child = ui.new_child(eframe::egui::UiBuilder::new().max_rect(bar).id_salt("look"));
            pick(&mut child, &mut self.map_view, &[(Look::Behind, "Behind"), (Look::Above, "From above"), (Look::Whole, "Whole track")]);

            let cards = rows(side[1], &[176.0, if e.study.friends.is_empty() { 210.0 } else { 248.0 }, -1.0]);
            card(ui, cards[0], "You and the line", |ui| {
                let (Some(v), Some(g)) = (&view, &e.study.guide) else { return dim(ui, "Drive a clean lap first.") };
                let (r, p) = (ui.max_rect(), ui.painter());
                let there = g.at(SPEED, v.metres);
                figure(p, r.min, &format!("{:.0}", v.row[SPEED]), "km/h now", 34.0, if v.row[SPEED] < there - 4.0 { BAD } else { INK });
                figure(p, Pos2::new(r.center().x + 10.0, r.top()), &format!("{there:.0}"), "km/h on the line", 34.0, GOOD);
                let (at, d) = (xz(g, v.metres), way(g, v.metres, 12.0));
                let off = (v.row[X] - at[0]) * -d[1] + (v.row[Z] - at[1]) * d[0];
                p.text(Pos2::new(r.left(), r.top() + 68.0), Align2::LEFT_TOP, "Off the line", body(13.0), DIM);
                p.text(Pos2::new(r.right(), r.top() + 68.0), Align2::RIGHT_TOP, if off.abs() < 0.3 { "On it".into() } else { format!("{:.1} m {}", off.abs(), if off > 0.0 { "right" } else { "left" }) }, bold(13.0), INK);
                let b = Rect::from_min_size(Pos2::new(r.left(), r.top() + 90.0), Vec2::new(r.width(), 24.0));
                p.rect_filled(b, 7.0, RAISE);
                p.line_segment([b.center_top(), b.center_bottom()], Stroke::new(2.0, GOOD));
                p.circle_filled(Pos2::new((b.center().x + off * b.width() * 0.07).clamp(b.left() + 9.0, b.right() - 9.0), b.center().y), 8.0, MINE);
            });
            card(ui, cards[1], "Show", |ui| {
                let friend = if e.study.friends.is_empty() { None } else { Some("Ghost, your friend") };
                for (on, name) in self.layers.iter_mut().zip(["Line to drive", "Ghost, your best lap", "Ghost, fastest rival", "Your line"].into_iter().chain(friend)) {
                    switch(ui, on, name);
                }
            });
            card(ui, cards[2], "How to read it", |ui| {
                let friend = !e.study.friends.is_empty();
                for (colour, words) in [(GOOD, "Flat out"), (PALE, "Part throttle"), (YELLOW, "No pedal"), (BAD, "Brake"), (OTHER, "Your best lap"), (RIVAL, "Fastest rival"), (FRIEND, "Your friend")].into_iter().filter(|c| c.0 != FRIEND || friend) {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(22.0, 16.0), eframe::egui::Sense::hover());
                        ui.painter().rect_filled(Rect::from_center_size(r.center(), Vec2::new(22.0, 5.0)), 2.0, colour);
                        dim(ui, words);
                    });
                }
                ui.add_space(4.0);
                dim(ui, "The line to drive joins your best pass of every corner, and takes the rival's where they were clearly quicker. Some of a rival's speed can be slipstream.");
            });
        });
    }
}

const ROUND_LEFT: eframe::egui::CornerRadius = eframe::egui::CornerRadius { nw: 11, sw: 11, ne: 0, se: 0 };

#[test]
fn the_drawing_has_its_wheels_where_the_game_does() {
    for part in car().iter().filter(|p| p.wheel >= 0) {
        let hub = part.hub.unwrap();
        assert_eq!((hub[0] > 0.0, hub[1] > 0.0), (part.wheel >= 2, part.wheel % 2 == 1), "x is forward, y to the right");
    }
}
