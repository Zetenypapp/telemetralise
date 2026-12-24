//! The Tracks page: everywhere you've driven, and whether you're getting quicker there.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use super::map::Fit;
use super::pages::nothing;
use super::study::ago;
use super::theme::*;
use super::{App, Page};
use crate::engine::Engine;
use crate::lap::Meta;
use crate::track;

/// One evening's best: when, the time, laps driven, whether it was a race, rain.
#[derive(Debug, Clone, PartialEq)]
pub struct Visit {
    pub at: u64,
    pub ms: u32,
    pub laps: usize,
    pub race: bool,
    pub rain: bool,
}

/// The sessions of one track, oldest first, each with its best clean lap.
pub fn visits(laps: &[Meta], track: i32) -> Vec<Visit> {
    let mut out: Vec<(u64, Visit)> = Vec::new();
    for m in laps.iter().filter(|m| m.track == track) {
        let ms = if m.valid && !m.pit { m.ms } else { u32::MAX };
        match out.iter_mut().find(|v| v.0 == m.session) {
            Some((_, v)) => { v.laps += 1; v.ms = v.ms.min(ms); v.at = v.at.max(m.at); }
            None => out.push((m.session, Visit { at: m.at, ms, laps: 1, race: m.race, rain: m.rain })),
        }
    }
    out.sort_by_key(|v| v.1.at);
    out.into_iter().map(|v| v.1).collect()
}

impl App {
    pub fn tracks_page(&mut self, ui: &mut Ui, e: &mut Engine) {
        if self.history.0 != e.study.version {
            self.history = (e.study.version, crate::lap::history(&self.dir));
        }
        let mut open = None;
        page(ui, 640.0, |ui, r| {
            let metas = &self.history.1;
            if metas.is_empty() { return nothing(ui, r) }
            let mut ids: Vec<(i32, u64)> = Vec::new();
            for m in metas {
                match ids.iter_mut().find(|t| t.0 == m.track) { Some(t) => t.1 = t.1.max(m.at), None => ids.push((m.track, m.at)) }
            }
            ids.sort_by_key(|t| std::cmp::Reverse(t.1));
            let c = cols(r, &[1.0, 1.7]);
            card(ui, c[0], &format!("{} laps on {} {}", metas.len(), ids.len(), if ids.len() == 1 { "track" } else { "tracks" }), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| for (id, at) in &ids {
                    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::click());
                    let on = e.track == Some(*id);
                    let p = ui.painter();
                    if on || response.hovered() { p.rect_filled(r, 8.0, RAISE); }
                    if let Some(shape) = self.map_of(*id) {
                        let fit = Fit::new(shape.outline.iter().copied(), Rect::from_min_size(r.min + Vec2::new(10.0, 8.0), Vec2::new(54.0, 44.0)), false);
                        p.add(Shape::closed_line(shape.outline.iter().step_by(4).map(|q| fit.at(*q)).collect(), Stroke::new(1.8, if on { GOOD } else { INK })));
                    }
                    let mine: Vec<&Meta> = metas.iter().filter(|m| m.track == *id).collect();
                    let best = mine.iter().filter(|m| m.valid && !m.pit).map(|m| m.ms).min();
                    p.text(r.min + Vec2::new(78.0, 12.0), Align2::LEFT_TOP, track::name(*id), bold(14.5), INK);
                    p.text(r.min + Vec2::new(78.0, 32.0), Align2::LEFT_TOP, format!("{} laps, {}", mine.len(), ago(*at)), body(12.5), DIM);
                    p.text(r.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, best.map_or("-".into(), |b| clock(b as f32)), bold(14.5), OTHER);
                    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, track::name(*id)));
                    if response.clicked() { open = Some(*id); }
                });
            });
            let Some(id) = e.track.filter(|t| ids.iter().any(|i| i.0 == *t)) else { return card(ui, c[1], "", |ui| dim(ui, "Pick a track.")) };
            let seen = visits(metas, id);
            let right = rows(c[1], &[-1.0, 178.0]);
            card(ui, right[0], &format!("Best lap each time at {}", track::name(id)), |ui| progress(ui, &seen));
            note(ui, right[0], "Blue: race. Purple: the rest. Hollow: rain", DIM);
            card(ui, right[1], "So far", |ui| {
                for race in [false, true] {
                    let dry: Vec<&Visit> = seen.iter().filter(|v| v.race == race && !v.rain && v.ms != u32::MAX).collect();
                    let (Some(first), Some(best)) = (dry.first(), dry.iter().map(|v| v.ms).min()) else { continue };
                    let what = if race { "Races" } else { "Qualifying, practice and time trial" };
                    let gain = (first.ms - best) as f32 / 1000.0;
                    text(ui, &if dry.len() < 2 { format!("{what}: {} so far. Come back once more to see progress.", clock(best as f32)) }
                        else if gain > 0.0 { format!("{what}: {gain:.2} s quicker than your first time here, over {} sessions.", dry.len()) }
                        else { format!("{what}: your first session is still your best, {}.", clock(best as f32)) });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| for (words, page) in [("Laps", Page::Laps), ("Corners", Page::Corners), ("What to do", Page::Engineer)] {
                    if chip(ui, words, false) { self.page = page; }
                });
            });
        });
        if let Some(id) = open { self.look_at(e, id); }
    }
}

/// A dot for every session's best lap, oldest on the left, quicker lower.
fn progress(ui: &mut Ui, seen: &[Visit]) {
    let seen: Vec<&Visit> = seen.iter().filter(|v| v.ms != u32::MAX).collect();
    if seen.is_empty() { return dim(ui, "No clean laps here yet.") }
    let r = ui.max_rect();
    let plot = Rect::from_min_max(r.min + Vec2::new(66.0, 10.0), r.max - Vec2::new(14.0, 24.0));
    let (lo, hi) = (seen.iter().map(|v| v.ms).min().unwrap() as f32, seen.iter().map(|v| v.ms).max().unwrap() as f32);
    let room = ((hi - lo) * 0.1).max(300.0);
    let (lo, hi) = (lo - room, hi + room);
    let at = |i: usize, ms: f32| Pos2::new(plot.left() + (i as f32 + 0.5) / seen.len() as f32 * plot.width(), plot.bottom() - (ms - lo) / (hi - lo) * plot.height());
    let p = ui.painter();
    for i in 0..=4 {
        let ms = lo + (hi - lo) * i as f32 / 4.0;
        let y = at(0, ms).y;
        p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, LINE));
        p.text(Pos2::new(plot.left() - 8.0, y), Align2::RIGHT_CENTER, clock(ms), body(11.5), DIM);
    }
    for race in [false, true] {
        let colour: Color32 = if race { MINE } else { OTHER };
        let line: Vec<(Pos2, bool)> = seen.iter().enumerate().filter(|(_, v)| v.race == race).map(|(i, v)| (at(i, v.ms as f32), v.rain)).collect();
        p.add(Shape::line(line.iter().map(|q| q.0).collect(), Stroke::new(2.0, colour.gamma_multiply(0.4))));
        for (q, rain) in line { p.circle(q, 6.0, if rain { PANEL } else { colour }, Stroke::new(2.0, colour)); }
    }
    let ends = if seen.len() == 1 { vec![0] } else { vec![0, seen.len() - 1] };
    for i in ends { p.text(Pos2::new(at(i, lo).x, r.bottom()), Align2::CENTER_BOTTOM, ago(seen[i].at), body(12.0), DIM); }
    let hover = ui.interact(plot, ui.id().with("progress"), Sense::hover()).hover_pos();
    if let Some((i, q)) = hover.and_then(|m| (0..seen.len()).map(|i| (i, at(i, seen[i].ms as f32))).min_by(|a, b| a.1.distance(m).total_cmp(&b.1.distance(m))).filter(|x| x.1.distance(m) < 40.0)) {
        let v = seen[i];
        tooltip(ui, plot, q, &format!("{}  {} laps, {}", clock(v.ms as f32), v.laps, ago(v.at)));
    }
}

#[test]
fn each_visit_keeps_its_best_clean_lap() {
    let m = |session, ms, valid, at| Meta { session, ms, valid, at, track: 3, ..Meta::default() };
    let laps = [m(2, 81_000, true, 20), m(1, 83_000, true, 10), m(1, 80_000, false, 11), m(1, 82_500, true, 12), Meta { track: 4, ..m(9, 1, true, 1) }];
    let v = visits(&laps, 3);
    assert_eq!(v.iter().map(|v| (v.at, v.ms, v.laps)).collect::<Vec<_>>(), [(12, 82_500, 3), (20, 81_000, 1)]);
}
