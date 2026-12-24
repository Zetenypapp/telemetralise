//! Colours, fonts and the small pieces every page is made of.

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};

pub const BG: Color32 = Color32::from_rgb(15, 17, 20);
pub const RAIL: Color32 = Color32::from_rgb(12, 14, 17);
pub const PANEL: Color32 = Color32::from_rgb(21, 24, 28);
pub const RAISE: Color32 = Color32::from_rgb(29, 32, 38);
pub const LINE: Color32 = Color32::from_rgb(38, 42, 49);
pub const INK: Color32 = Color32::from_rgb(238, 240, 243);
pub const DIM: Color32 = Color32::from_rgb(152, 161, 174);
pub const GOOD: Color32 = Color32::from_rgb(46, 224, 127);
pub const BAD: Color32 = Color32::from_rgb(255, 82, 82);
pub const YELLOW: Color32 = Color32::from_rgb(255, 212, 0);
pub const PALE: Color32 = Color32::from_rgb(166, 240, 198);
/// Your lap, the lap it's compared with, the rival.
pub const MINE: Color32 = Color32::from_rgb(63, 188, 255);
pub const OTHER: Color32 = Color32::from_rgb(201, 131, 255);
pub const RIVAL: Color32 = Color32::from_rgb(225, 228, 232);
pub const FRIEND: Color32 = Color32::from_rgb(255, 138, 190);
pub const GAP: f32 = 12.0;

pub fn fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let faces: [(&str, &[u8]); 3] = [
        ("body", include_bytes!("../../assets/Inter-Medium.ttf")),
        ("bold", include_bytes!("../../assets/Inter-SemiBold.ttf")),
        ("head", include_bytes!("../../assets/SpaceGrotesk-Bold.ttf")),
    ];
    for (name, bytes) in faces {
        defs.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let mut stack = vec![name.to_string()];
        stack.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), stack);
    }
    defs.families.entry(FontFamily::Proportional).or_default().insert(0, "body".into());
    ctx.set_fonts(defs);
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn head(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("head".into()))
}

pub fn style(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = RAISE;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = GOOD.gamma_multiply(0.7);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    for (w, fill) in [(&mut v.widgets.inactive, RAISE), (&mut v.widgets.hovered, LINE), (&mut v.widgets.active, LINE), (&mut v.widgets.open, LINE)] {
        w.weak_bg_fill = fill;
        w.bg_fill = fill;
        w.corner_radius = CornerRadius::same(8);
        w.bg_stroke = Stroke::NONE;
    }
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, INK);
    style.visuals = v;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.text_styles.insert(egui::TextStyle::Body, body(14.0));
    style.text_styles.insert(egui::TextStyle::Button, bold(13.5));
    style.text_styles.insert(egui::TextStyle::Small, body(12.5));
    ctx.set_global_style(style);
}

/// Cuts a rectangle into side-by-side parts by weight.
pub fn cols(r: Rect, weights: &[f32]) -> Vec<Rect> {
    let room = r.width() - GAP * (weights.len() - 1) as f32;
    let total: f32 = weights.iter().sum();
    let mut x = r.left();
    weights.iter().map(|w| {
        let part = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(room * w / total, r.height()));
        x = part.right() + GAP;
        part
    }).collect()
}

/// Cuts it into rows: a positive number is a height, a negative one a share of what's left.
pub fn rows(r: Rect, parts: &[f32]) -> Vec<Rect> {
    let fixed: f32 = parts.iter().filter(|p| **p > 0.0).sum();
    let shares: f32 = -parts.iter().filter(|p| **p < 0.0).sum::<f32>();
    let room = (r.height() - fixed - GAP * (parts.len() - 1) as f32).max(0.0);
    let mut y = r.top();
    parts.iter().map(|p| {
        let h = if *p > 0.0 { *p } else { room * -p / shares };
        let part = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), h));
        y = part.bottom() + GAP;
        part
    }).collect()
}

/// The page's area: the whole window, or taller with a scroll bar when the window is too small.
pub fn page(ui: &mut Ui, min_height: f32, add: impl FnOnce(&mut Ui, Rect)) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let size = Vec2::new(ui.available_width(), ui.available_height().max(min_height));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        add(ui, rect);
    });
}

/// A panel with a title, its insides laid out by `add`.
pub fn card<R>(ui: &mut Ui, rect: Rect, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.painter().rect(rect, 11.0, PANEL, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let mut inner = rect.shrink2(Vec2::new(16.0, 12.0));
    if !title.is_empty() {
        ui.painter().text(inner.min, Align2::LEFT_TOP, title, bold(13.5), DIM);
        inner.min.y += 26.0;
    }
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner).id_salt((title, rect.min.x as i32, rect.min.y as i32)));
    child.set_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect()));
    add(&mut child)
}

/// Words at the right end of a card's title. Call it after the card, or the card covers them.
pub fn note(ui: &Ui, card: Rect, text: &str, colour: Color32) {
    ui.painter().text(card.right_top() + Vec2::new(-16.0, 12.0), Align2::RIGHT_TOP, text, bold(13.0), colour);
}

pub fn text(ui: &mut Ui, words: &str) {
    ui.label(RichText::new(words).font(body(14.0)));
}
pub fn dim(ui: &mut Ui, words: &str) {
    ui.label(RichText::new(words).font(body(13.0)).color(DIM));
}

pub fn chip(ui: &mut Ui, words: &str, active: bool) -> bool {
    let (fill, ink) = if active { (GOOD, RAIL) } else { (RAISE, INK) };
    ui.add(egui::Button::new(RichText::new(words).font(bold(13.5)).color(ink)).fill(fill).min_size(Vec2::new(0.0, 34.0))).clicked()
}

/// A row of choices; returns true when it changed.
pub fn pick<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let before = *value;
    egui::Frame::new().fill(RAISE).corner_radius(9).inner_margin(3).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (option, words) in options {
                let on = *value == *option;
                let button = egui::Button::new(RichText::new(*words).font(bold(13.0)).color(if on { INK } else { DIM })).fill(if on { BG } else { RAISE }).min_size(Vec2::new(0.0, 30.0));
                if ui.add(button).clicked() {
                    *value = *option;
                }
            }
        });
    });
    *value != before
}

/// A named switch across the full width.
pub fn switch(ui: &mut Ui, on: &mut bool, words: &str) -> bool {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, words));
    let p = ui.painter();
    if response.hovered() || response.has_focus() {
        p.rect_filled(rect.expand2(Vec2::new(6.0, 0.0)), 6.0, RAISE.gamma_multiply(0.6));
    }
    p.text(rect.left_center(), Align2::LEFT_CENTER, words, bold(13.5), INK);
    let track = Rect::from_center_size(rect.right_center() - Vec2::new(18.0, 0.0), Vec2::new(36.0, 20.0));
    p.rect_filled(track, 5.0, if *on { Color32::from_rgb(29, 90, 59) } else { LINE });
    let x = if *on { track.right() - 16.0 } else { track.left() + 3.0 };
    p.rect_filled(Rect::from_min_size(Pos2::new(x, track.top() + 3.0), Vec2::new(13.0, 14.0)), 3.0, if *on { GOOD } else { DIM });
    response.changed()
}

/// A label with its value at the other end of the line.
pub fn pair(ui: &mut Ui, label: &str, value: &str, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, label, body(13.5), DIM);
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, value, bold(13.5), colour);
}

/// Big number over a small label.
pub fn figure(p: &Painter, at: Pos2, value: &str, label: &str, size: f32, colour: Color32) {
    p.text(at, Align2::LEFT_TOP, value, head(size), colour);
    p.text(at + Vec2::new(0.0, size * 1.12), Align2::LEFT_TOP, label, body(12.5), DIM);
}

pub fn bar(p: &Painter, rect: Rect, share: f32, colour: Color32) {
    p.rect_filled(rect, 4.0, RAISE);
    p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width() * share.clamp(0.0, 1.0), rect.height())), 4.0, colour);
}

/// Upright bar, filling from the bottom.
pub fn pillar(p: &Painter, rect: Rect, share: f32, colour: Color32) {
    p.rect_filled(rect, 4.0, Color32::from_white_alpha(24));
    let top = rect.bottom() - rect.height() * share.clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), top), rect.max), 4.0, colour);
}

pub fn quad(mesh: &mut Mesh, p: [Pos2; 4], colour: Color32) {
    let i = mesh.vertices.len() as u32;
    for at in p {
        mesh.colored_vertex(at, colour);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

/// Words in a box by a point of a chart, kept inside it.
pub fn tooltip(ui: &Ui, plot: Rect, at: Pos2, words: &str) {
    let p = ui.painter();
    p.circle_stroke(at, 9.0, Stroke::new(2.0, INK));
    let words = p.layout_no_wrap(words.into(), bold(13.5), INK);
    let x = (at.x - words.size().x / 2.0).clamp(plot.left(), (plot.right() - words.size().x).max(plot.left()));
    let y = if at.y - 36.0 < plot.top() { at.y + 16.0 } else { at.y - 36.0 };
    p.rect_filled(Rect::from_min_size(Pos2::new(x, y), words.size()).expand2(Vec2::new(8.0, 4.0)), 6.0, RAIL);
    p.galley(Pos2::new(x, y), words, INK);
}

pub fn clock(ms: f32) -> String {
    if ms <= 0.0 {
        return "-".into();
    }
    let ms = ms.round() as u32;
    format!("{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// +0.123 or a true minus.
pub fn signed(value: f32, digits: usize) -> String {
    let text = format!("{:.*}", digits, value.abs());
    let zero = text.chars().all(|c| c == '0' || c == '.');
    format!("{}{text}", if zero { "" } else if value > 0.0 { "+" } else { "\u{2212}" })
}

pub fn better(value: f32) -> Color32 {
    if value.abs() < 0.005 { INK } else if value > 0.0 { BAD } else { GOOD }
}

#[test]
fn numbers_read_well() {
    assert_eq!(clock(88_654.0), "1:28.654");
    assert_eq!(clock(59_999.7), "1:00.000");
    assert_eq!(signed(-0.123, 2), "\u{2212}0.12");
    assert_eq!(signed(-0.001, 2), "0.00");
}
