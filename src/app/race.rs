//! The Race page: a session's stints, sectors, tyres and fuel, and where they end up at the flag.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};

use super::pages::nothing;
use super::study::ago;
use super::theme::*;
use super::App;
use crate::engine::Engine;
use crate::lap::*;
use crate::learn;
use crate::stint;

/// The share of wear where a set stops being worth it.
const WORN: f32 = 70.0;

pub fn tyre_colour(tyre: u8) -> Color32 {
    match tyre { 16 => BAD, 17 => YELLOW, 18 => INK, 7 => GOOD, 8 => MINE, _ => DIM }
}

/// What's coming: the safety car, and rain starting or stopping.
fn ahead(e: &Engine) -> Vec<(String, Color32)> {
    let s = &e.session;
    let mut out = Vec::new();
    match s.safety_car_status {
        1 => out.push(("Safety car.".to_string(), YELLOW)),
        2 => out.push((format!("Virtual safety car. You're {} s on its time.", signed(e.lap.as_ref().map_or(0.0, |l| l.extra.sc_delta), 1)), YELLOW)),
        _ => {}
    }
    let wet = s.weather >= 3;
    // The list can run on into the next session, where the minutes start again.
    let end = s.forecast.windows(2).position(|w| w[1].minutes < w[0].minutes).map_or(s.forecast.len(), |i| i + 1);
    let this = s.forecast[..end].iter();
    if let Some(f) = this.clone().find(|f| f.minutes > 0 && (f.weather >= 3) != wet) {
        out.push(if wet { (format!("It should stop raining in about {} minutes.", f.minutes), GOOD) } else { (format!("Rain in about {} minutes ({}% likely).", f.minutes, f.rain_chance), MINE) });
    } else if let Some(f) = this.filter(|f| !wet && f.minutes > 0).max_by_key(|f| f.rain_chance).filter(|f| f.rain_chance >= 30) {
        out.push((format!("{}% chance of rain in {} minutes.", f.rain_chance, f.minutes), MINE));
    }
    out
}

/// What the numbers of this session say, most useful first.
fn findings(laps: &[&Lap], stints: &[stint::Stint], e: &Engine) -> Vec<String> {
    let mut out = Vec::new();
    let usual = stint::normal(laps);
    let times: Vec<f32> = usual.iter().map(|i| laps[*i].meta.ms as f32).collect();
    if let Some(s) = stint::spread(&times) {
        out.push(format!("Your laps vary by {:.2} s. {}", s / 1000.0, if s < 250.0 { "That's very steady." } else if s < 600.0 { "That's steady." } else { "Steadier laps are the quickest win here." }));
    }
    let session = laps.first().map(|l| l.meta.session);
    let shaky = stint::unsteady(&e.study.corners, |i| e.study.like.get(i).is_some_and(|k| Some(e.study.laps[*k].meta.session) == session));
    if let Some((name, ms)) = shaky.first().filter(|c| c.1 >= 80.0) {
        out.push(format!("{name} changes most from lap to lap, by {:.2} s.", ms / 1000.0));
    }
    if let Some((s, fade)) = stints.iter().rev().find_map(|s| Some((s, s.fade?))) {
        let name = tyre_name(s.tyre).to_lowercase();
        out.push(if fade > 30.0 { format!("On the {name} you get {:.2} s slower every lap, with the fuel burning off already counted in.", fade / 1000.0) }
            else if fade < -30.0 { format!("On the {name} you get {:.2} s quicker every lap: the lighter car beats the worn tyre.", -fade / 1000.0) }
            else { format!("On the {name} your pace holds from lap to lap.") });
    }
    if let Some(w) = stints.iter().rev().find_map(|s| s.wear) {
        let (hard, easy) = (w.iter().cloned().fold(0.0, f32::max), w.iter().cloned().fold(f32::MAX, f32::min));
        let i = (0..4).max_by(|a, b| w[*a].total_cmp(&w[*b])).unwrap_or(0);
        if hard > easy * 1.4 && hard - easy > 0.5 {
            out.push(format!("The {} wears fastest: {hard:.1}% a lap against {easy:.1}% for the best one.", WHEELS[i].to_lowercase()));
        }
    }
    if let Some((name, n)) = learn::limits(laps, &e.study.corners).first() {
        out.push(format!("Track limits: {name} cost you {} here.", if *n == 1 { "a deleted lap or a warning".into() } else { format!("{n} deleted laps or warnings") }));
    }
    let low = usual.iter().map(|i| laps[*i].data.iter().map(|r| r[ERS]).fold(f32::MAX, f32::min)).fold(f32::MAX, f32::min);
    if usual.len() >= 3 && laps[0].meta.race && low > 25.0 && low <= 100.0 {
        out.push(format!("Your battery never went under {low:.0}% on a normal lap. There's boost left to use."));
    }
    let best = stint::best_sectors(laps);
    if best.iter().all(|t| *t > 0) {
        let sum: u32 = best.iter().sum();
        if let Some(l) = laps.iter().filter(|l| l.clean()).min_by_key(|l| l.meta.ms).filter(|l| l.meta.ms > sum + 30) {
            out.push(format!("Your best sectors add up to {}, {:.2} s under your best lap of this session.", clock(sum as f32), (l.meta.ms - sum) as f32 / 1000.0));
        }
    }
    out
}

impl App {
    pub fn race(&mut self, ui: &mut Ui, e: &mut Engine) {
        page(ui, 720.0, |ui, r| {
            let on = e.driving();
            // Out on track the session is this one, also before its first lap is done.
            let newest = if on { Some(e.session_id()) } else { e.study.laps.last().map(|l| l.meta.session) };
            let session = self.session.filter(|s| e.study.laps.iter().any(|l| l.meta.session == *s)).or(newest);
            if session.is_none() && !on { return nothing(ui, r) }
            let mut laps: Vec<&Lap> = e.study.laps.iter().filter(|l| Some(l.meta.session) == session).collect();
            laps.sort_by_key(|l| l.meta.lap);
            let stints = stint::stints(&laps);
            let live = on && session == Some(e.session_id());
            let parts = rows(r, &[92.0, -1.0, -1.15]);

            card(ui, parts[0], "", |ui| {
                let (r, p) = (ui.max_rect(), ui.painter().clone());
                let mut x = r.left();
                let mut put = |label: &str, value: String, colour: Color32, w: f32| {
                    p.text(Pos2::new(x, r.top() + 8.0), Align2::LEFT_TOP, label, body(12.5), DIM);
                    p.text(Pos2::new(x, r.top() + 28.0), Align2::LEFT_TOP, value, head(24.0), colour);
                    x += w;
                };
                if let Some(l) = e.lap.as_ref().filter(|_| live) {
                    let gap = |ms: Option<u32>| ms.filter(|m| *m > 0).map_or("-".into(), |m| format!("{:.1}", m as f32 / 1000.0));
                    put("Position", format!("P{}", l.position), INK, 100.0);
                    put("Lap", if e.session.total_laps > 1 { format!("{} / {}", l.lap, e.session.total_laps) } else { l.lap.to_string() }, INK, 120.0);
                    put("Car ahead", gap(Some(l.gap_ahead_ms)), INK, 110.0);
                    put("Car behind", gap(e.gap_behind), INK, 110.0);
                    put("Leader", gap(Some(l.gap_leader_ms)), INK, 110.0);
                    put("Penalties", if l.penalties_s > 0 { format!("{} s", l.penalties_s) } else { "None".into() }, if l.penalties_s > 0 { BAD } else { INK }, 120.0);
                    put("Warnings", l.warnings.to_string(), if l.warnings % 3 == 2 { YELLOW } else { INK }, 100.0);
                    if e.session.pit_window_ideal > 0 {
                        put("Game's pit window", format!("{} to {}", e.session.pit_window_ideal, e.session.pit_window_latest), INK, 170.0);
                        put("Back out in", format!("P{}", e.session.pit_rejoin_position), INK, 100.0);
                    }
                } else {
                    let best = laps.iter().filter(|l| l.clean()).map(|l| l.meta.ms).min();
                    let usual = stint::normal(&laps);
                    let mean = usual.iter().map(|i| laps[*i].meta.ms as f32).sum::<f32>() / usual.len().max(1) as f32;
                    let sum: u32 = stint::best_sectors(&laps).iter().sum();
                    put("Laps kept", laps.len().to_string(), INK, 120.0);
                    put("Best", best.map_or("-".into(), |b| clock(b as f32)), OTHER, 170.0);
                    put("Normal lap", clock(mean), INK, 170.0);
                    put("Best sectors", clock(sum as f32), INK, 170.0);
                    put("Stints", stints.len().to_string(), INK, 100.0);
                    if let Some(l) = laps.last() { put("Track, air", format!("{}°, {}°", l.meta.track_temp, l.meta.air_temp), INK, 150.0); }
                }
            });

            let mid = cols(parts[1], &[1.6, 1.0]);
            card(ui, mid[0], "Lap times", |ui| self.lap_chart(ui, &laps, &stints));
            card(ui, mid[1], if live && e.session.total_laps > 1 { "Tyres at the flag" } else { "Tyres and fuel" }, |ui| {
                let Some(last) = laps.last() else { return dim(ui, "Fills in after your first whole lap.") };
                let now: [f32; 4] = std::array::from_fn(|w| if live { e.now[WEAR + w] } else { last.data[last.data.len() - 1][WEAR + w] });
                // Straight after a stop the new set has no lap yet: the last known rate is the best guess.
                let Some(rate) = stints.iter().rev().find_map(|s| s.wear) else { return dim(ui, "No tyre wear in this session.") };
                let left = if live { f32::from(e.session.total_laps) - e.lap.as_ref().map_or(0.0, |l| f32::from(l.lap)) + 1.0 - (e.metres / last.meta.length).clamp(0.0, 1.0) } else { 0.0 };
                let left = left.max(0.0);
                let end = stint::wear_after(now, rate, left);
                for w in [2, 3, 0, 1] {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 25.0), Sense::hover());
                    let p = ui.painter();
                    p.text(r.left_center(), Align2::LEFT_CENTER, WHEELS[w], body(13.0), DIM);
                    let b = Rect::from_min_max(Pos2::new(r.left() + 84.0, r.top() + 6.0), Pos2::new(r.right() - 150.0, r.bottom() - 6.0));
                    bar(p, b, end[w] / 100.0, if end[w] > WORN { BAD } else { YELLOW }.gamma_multiply(0.45));
                    p.rect_filled(Rect::from_min_size(b.min, Vec2::new(b.width() * (now[w] / 100.0).clamp(0.0, 1.0), b.height())), 4.0, if now[w] > WORN { BAD } else { GOOD });
                    let words = if left > 0.0 { format!("{:.0}% now, {:.0}% then", now[w], end[w]) } else { format!("{:.0}%, {:.1}% a lap", now[w], rate[w]) };
                    p.text(r.right_center(), Align2::RIGHT_CENTER, words, bold(13.0), INK);
                }
                ui.add_space(4.0);
                let until = stint::laps_until(now, rate, WORN);
                if let Some(n) = until {
                    let ok = left > 0.0 && n as f32 >= left;
                    let words = if ok { "This set lasts to the flag.".into() } else if n == 0 { format!("A tyre is past {WORN:.0}%: grip drops off fast from here.") } else { format!("{n} more laps until a tyre passes {WORN:.0}%.") };
                    ui.label(RichText::new(words).font(bold(14.0)).color(if ok { GOOD } else if n <= 2 { BAD } else { INK }));
                }
                let used: Vec<f32> = laps.iter().filter_map(|l| stint::fuel_used(l)).collect();
                if !used.is_empty() {
                    let each = used.iter().sum::<f32>() / used.len() as f32;
                    let words = if live { format!("Fuel: {each:.2} kg a lap, {} laps over at the flag.", signed(e.fuel_laps, 1)) } else { format!("Fuel: {each:.2} kg a lap.") };
                    ui.label(RichText::new(words).font(bold(14.0)).color(if live && e.fuel_laps < 0.0 { BAD } else { INK }));
                }
            });

            let low = cols(parts[2], &[1.6, 1.0]);
            card(ui, low[0], "Lap by lap", |ui| {
                let best = stint::best_sectors(&laps);
                let fastest = laps.iter().filter(|l| l.clean()).map(|l| l.meta.ms).min();
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("lap by lap").num_columns(9).spacing(Vec2::new(20.0, 6.0)).show(ui, |ui| {
                        for h in ["Lap", "Tyre", "Time", "Sector 1", "Sector 2", "Sector 3", "Wear", "Fuel left", "Battery at line"] { ui.label(RichText::new(h).font(body(12.5)).color(DIM)); }
                        ui.end_row();
                        let cell = |ui: &mut Ui, words: String, colour: Color32| { ui.label(RichText::new(words).font(bold(13.5)).color(colour)); };
                        for l in laps.iter().rev() {
                            let end = &l.data[l.data.len() - 1];
                            let ink = if l.clean() { INK } else { DIM };
                            cell(ui, l.meta.lap.to_string(), ink);
                            cell(ui, format!("{}{}", tyre_name(l.meta.tyre), if l.meta.pit { ", pit" } else if !l.meta.valid { ", deleted" } else { "" }), if l.clean() { tyre_colour(l.meta.tyre) } else { DIM });
                            cell(ui, clock(l.meta.ms as f32), if Some(l.meta.ms) == fastest { OTHER } else { ink });
                            for (i, t) in stint::sectors(l).into_iter().enumerate() {
                                cell(ui, if t == 0 { "-".into() } else { format!("{:.3}", t as f32 / 1000.0) }, if t > 0 && t == best[i] && l.clean() { OTHER } else { ink });
                            }
                            cell(ui, format!("{:.0}%", end[WEAR..WEAR + 4].iter().cloned().fold(0.0, f32::max)), ink);
                            cell(ui, format!("{:.1} kg", end[FUEL]), ink);
                            cell(ui, format!("{:.0}%", end[ERS]), ink);
                            ui.end_row();
                        }
                    });
                });
            });
            card(ui, low[1], "What stands out", |ui| {
                let mut all: Vec<(u64, String)> = Vec::new();
                if on { all.push((e.session_id(), "This session".into())); }
                for l in e.study.laps.iter().rev() {
                    if all.iter().all(|s| s.0 != l.meta.session) { all.push((l.meta.session, format!("{}, {}", if l.meta.race { "Race" } else { "Session" }, ago(l.meta.at)))); }
                }
                if all.len() > 1 {
                    let mut chosen = session.unwrap_or_default();
                    egui::ComboBox::from_id_salt("session").selected_text(all.iter().find(|s| s.0 == chosen).map_or("This session", |s| &s.1)).width(220.0).show_ui(ui, |ui| {
                        for (id, name) in &all { ui.selectable_value(&mut chosen, *id, name); }
                    });
                    if Some(chosen) != session { self.session = Some(chosen).filter(|c| Some(*c) != newest); }
                    ui.add_space(4.0);
                }
                if live {
                    for (words, colour) in ahead(e) { ui.label(RichText::new(words).font(bold(14.5)).color(colour)); }
                }
                let found = findings(&laps, &stints, e);
                if found.is_empty() { dim(ui, "Three clean laps in a row and this fills in."); }
                for f in found { text(ui, &f); ui.add_space(2.0); }
            });
        });
    }

    /// Lap times as dots in the tyre's colour, joined within a stint.
    fn lap_chart(&self, ui: &mut Ui, laps: &[&Lap], stints: &[stint::Stint]) {
        let r = ui.max_rect();
        let p = ui.painter();
        let usual = stint::normal(laps);
        let times: Vec<f32> = usual.iter().map(|i| laps[*i].meta.ms as f32).collect();
        if times.is_empty() { return dim(ui, "Your clean laps show up here.") }
        let plot = Rect::from_min_max(r.min + Vec2::new(62.0, 6.0), r.max - Vec2::new(12.0, 22.0));
        let (lo, hi) = (times.iter().cloned().fold(f32::MAX, f32::min), times.iter().cloned().fold(0.0, f32::max));
        let room = ((hi - lo) * 0.12).max(150.0);
        let (lo, hi) = (lo - room, hi + room);
        let (first, last) = (f32::from(laps[0].meta.lap), f32::from(laps[laps.len() - 1].meta.lap));
        let at = |lap: f32, ms: f32| Pos2::new(plot.left() + (lap - first + 0.5) / (last - first + 1.0) * plot.width(), plot.bottom() - (ms - lo) / (hi - lo) * plot.height());
        for i in 0..=3 {
            let ms = lo + (hi - lo) * i as f32 / 3.0;
            let y = at(first, ms).y;
            p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, LINE));
            p.text(Pos2::new(plot.left() - 8.0, y), Align2::RIGHT_CENTER, clock(ms), body(11.5), DIM);
        }
        let step = ((last - first) / 14.0).ceil().max(1.0) as usize;
        for lap in (first as usize..=last as usize).step_by(step) {
            p.text(Pos2::new(at(lap as f32, lo).x, r.bottom()), Align2::CENTER_BOTTOM, format!("{lap}"), body(12.0), DIM);
        }
        for s in stints {
            let line: Vec<Pos2> = s.laps.iter().filter(|i| usual.contains(i)).map(|i| at(f32::from(laps[*i].meta.lap), laps[*i].meta.ms as f32)).collect();
            p.add(Shape::line(line.clone(), Stroke::new(2.0, tyre_colour(s.tyre).gamma_multiply(0.6))));
            for q in line { p.circle_filled(q, 5.0, tyre_colour(s.tyre)); }
        }
        let hover = ui.interact(plot, ui.id().with("lap chart"), Sense::hover()).hover_pos();
        if let Some((i, q)) = hover.and_then(|m| usual.iter().map(|i| (*i, at(f32::from(laps[*i].meta.lap), laps[*i].meta.ms as f32))).min_by(|a, b| a.1.distance(m).total_cmp(&b.1.distance(m))).filter(|x| x.1.distance(m) < 40.0)) {
            tooltip(ui, plot, q, &format!("Lap {}  {}  {}", laps[i].meta.lap, clock(laps[i].meta.ms as f32), tyre_name(laps[i].meta.tyre)));
        }
    }
}
