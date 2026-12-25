//! Colors, fonts and small building blocks of the window. It looks like the cards that
//! QuickLingo shows: index cards for learning words, with a red line below the first row.

use crate::paint::{self, Color};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Response, Role, Sense, Stroke,
    StrokeKind, TextStyle, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use std::path::Path;
use std::sync::Arc;

const fn color(Color(rgb, _): Color) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const CARD: Color32 = color(paint::CARD);
pub const RULE: Color32 = color(paint::RULE);
pub const INK: Color32 = color(paint::INK);
pub const INK_SOFT: Color32 = color(paint::INK_SOFT);
pub const MARKER: Color32 = color(paint::MARKER);
/// The thin blue lines to write on.
pub const LINE: Color32 = Color32::from_rgb(0xC3, 0xD5, 0xE6);
const KEY: Color32 = Color32::from_rgb(0xF1, 0xF4, 0xF7);
const KEY_HOVER: Color32 = Color32::from_rgb(0xE4, 0xEB, 0xF2);
const KEY_DOWN: Color32 = Color32::from_rgb(0xD0, 0xDC, 0xE7);
const KEY_EDGE: Color32 = Color32::from_rgb(0x8E, 0x9C, 0xAB);

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Light);
    // Also makes the title bar of the window light.
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Light));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, regular(13.0)),
            (TextStyle::Body, regular(15.0)),
            (TextStyle::Button, regular(15.0)),
            (TextStyle::Heading, bold(22.0)),
            (TextStyle::Monospace, FontId::monospace(14.0)),
        ]
        .into();
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(14.0, 6.0);
        style.spacing.interact_size.y = 32.0;

        let v = &mut style.visuals;
        v.panel_fill = CARD;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, KEY_EDGE);
        v.extreme_bg_color = KEY_DOWN;
        v.override_text_color = None;
        v.selection.bg_fill = MARKER;
        v.selection.stroke = Stroke::new(1.5, INK);

        let set = |w: &mut egui::style::WidgetVisuals, fill: Color32, edge: Color32| {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, edge);
            w.fg_stroke = Stroke::new(1.5, INK);
            w.corner_radius = CornerRadius::same(5);
            w.expansion = 0.0;
        };
        set(&mut v.widgets.noninteractive, CARD, LINE);
        set(&mut v.widgets.inactive, KEY, KEY_EDGE);
        set(&mut v.widgets.hovered, KEY_HOVER, INK_SOFT);
        set(&mut v.widgets.active, KEY_DOWN, INK);
        set(&mut v.widgets.open, KEY_HOVER, INK);
    });
}

/// Windows fonts: Segoe UI for Latin letters, and others for the languages it does not have.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let folder = Path::new(&windows).join("Fonts");
    let mut load = |files: &[&str]| -> Vec<String> {
        let mut names = Vec::new();
        for file in files {
            if let Ok(bytes) = std::fs::read(folder.join(file)) {
                let data = egui::FontData::from_owned(bytes);
                fonts.font_data.insert((*file).to_owned(), Arc::new(data));
                names.push((*file).to_owned());
            }
        }
        names
    };
    let regular = load(&["segoeui.ttf", "YuGothR.ttc"]);
    let bold = load(&["seguisb.ttf"]);
    for (family, names) in [
        (FontFamily::Proportional, regular),
        (FontFamily::Name("bold".into()), bold),
    ] {
        let list = names.into_iter().chain(fallback.clone());
        fonts.families.insert(family, list.collect());
    }
    fonts
}

/// Shows people who use the keyboard where they are.
fn focus_ring(ui: &Ui, response: &Response) {
    if response.has_focus() {
        let stroke = Stroke::new(2.0, INK);
        let rect = response.rect.expand(3.0);
        ui.painter()
            .rect_stroke(rect, 8, stroke, StrokeKind::Outside);
    }
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    let response = ui.add(egui::Button::new(text));
    focus_ring(ui, &response);
    response
}

/// The one button that matters most.
pub fn main_button(ui: &mut Ui, text: &str) -> Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (w, fill) in [
            (&mut widgets.inactive, INK),
            (&mut widgets.hovered, INK_SOFT),
            (&mut widgets.active, Color32::BLACK),
        ] {
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, fill);
            w.fg_stroke = Stroke::new(1.5, Color32::WHITE);
        }
        let text = egui::RichText::new(text).font(bold(15.0));
        let response = ui.add(egui::Button::new(text).min_size(vec2(0.0, 38.0)));
        focus_ring(ui, &response);
        response
    })
    .inner
}

/// Keys of a keyboard, which can be clicked to choose others. `name` is for people who cannot see
/// them.
pub fn keys(ui: &mut Ui, keys: &[String], name: &str) -> Response {
    let font = bold(15.0);
    let painter = ui.painter();
    let caps: Vec<_> = keys
        .iter()
        .map(|key| painter.layout_no_wrap(key.clone(), font.clone(), INK))
        .collect();
    let widths: Vec<f32> = caps.iter().map(|c| (c.size().x + 20.0).max(36.0)).collect();
    let width = widths.iter().sum::<f32>() + 6.0 * (keys.len() - 1) as f32;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    let fill = if response.hovered() { KEY_HOVER } else { KEY };
    let mut left = rect.left();
    for (cap, width) in caps.into_iter().zip(widths) {
        let key = Rect::from_min_size(pos2(left, rect.top()), vec2(width, 36.0));
        let painter = ui.painter();
        // The lower edge is thicker, like on a real key.
        painter.rect_filled(key, 6, KEY_EDGE);
        let top = Rect::from_min_max(key.min + vec2(1.0, 1.0), key.max - vec2(1.0, 4.0));
        painter.rect_filled(top, 5, fill);
        painter.galley(top.center() - cap.size() / 2.0, cap, INK);
        left += width + 6.0;
    }
    focus_ring(ui, &response);
    response.on_hover_text("Click to choose other keys")
}

pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (enabled, now) = (ui.is_enabled(), *on);
    response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, now, name));
    let shift = ui.ctx().animate_bool_responsive(response.id, *on);
    let fill = KEY_DOWN.lerp_to_gamma(INK, shift);
    let edge = if response.hovered() { INK } else { INK_SOFT };
    let painter = ui.painter();
    painter.rect(rect, 12, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, shift);
    painter.circle_filled(pos2(x, rect.center().y), 8.5, CARD);
    focus_ring(ui, &response);
    response
}

/// How much of something is done, from 0 to 1.
pub fn progress(ui: &mut Ui, share: f32) {
    let size = vec2(ui.available_width(), 10.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| {
        let percent = format!("{:.0}%", share * 100.0);
        WidgetInfo::labeled(Role::ProgressIndicator, true, percent)
    });
    ui.painter().rect_filled(rect, 5, KEY_DOWN);
    let width = (rect.width() * share.clamp(0.0, 1.0)).max(10.0);
    let done = Rect::from_min_size(rect.min, vec2(width, rect.height()));
    ui.painter().rect_filled(done, 5, INK);
}

/// A thin line across the window.
pub fn line(ui: &mut Ui, color: Color32, width: f32) {
    let size = vec2(ui.available_width(), width);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 0, color);
}

pub fn soft(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).size(14.0).color(INK_SOFT)
}

pub fn alert(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text)
        .size(14.0)
        .color(Color32::from_rgb(0xB0, 0x2A, 0x22))
}

/// A small lamp with a word beside it.
pub fn status(ui: &mut Ui, color: Color32, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(14.0), INK_SOFT);
    let size = vec2(galley.size().x + 18.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let lamp = rect.left_center() + vec2(5.0, 1.5);
    ui.painter()
        .circle(lamp, 4.5, color, Stroke::new(1.0, INK_SOFT));
    let place = rect.left_center() + vec2(18.0, 0.0);
    let place = Align2::LEFT_CENTER.anchor_size(place, galley.size());
    ui.painter().galley(place.min, galley, INK_SOFT);
}

/// The icon: an index card with its red line, and a marked word on it.
pub fn icon(size: u32) -> egui::IconData {
    let pixel = 1.0 / size as f32;
    let cover = |inside: f32| (inside / pixel + 0.5).clamp(0.0, 1.0);
    // Distance to the edge of a box with round corners, positive inside.
    let inside = |p: Vec2, center: Vec2, half: Vec2, corner: f32| {
        let q = (p - center).abs() - half + Vec2::splat(corner);
        corner - q.max(Vec2::ZERO).length() - q.x.max(q.y).min(0.0)
    };
    // Lines have to be at least as thick as a dot, and to end between two dots.
    let snap = |length: f32| (length / pixel).round().max(1.0) * pixel;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            // Position in units of the icon.
            let p = (vec2(x as f32, y as f32) + Vec2::splat(0.5)) * pixel;
            let card = |border: f32| {
                let half = vec2(0.5, 0.5 - snap(0.08)) - Vec2::splat(border);
                inside(p, Vec2::splat(0.5), half, 0.12 - border)
            };
            let edge = snap(0.055);
            let bar = |left: f32, top: f32, right: f32, bottom: f32| {
                let (left, top) = (snap(left), snap(top));
                let (right, bottom) = (snap(right), snap(bottom));
                let half = vec2(right - left, bottom - top) / 2.0;
                inside(p, vec2(left, top) + half, half, 0.0)
            };
            let mut color = INK.lerp_to_gamma(CARD, cover(card(edge)));
            let on_card = cover(card(edge));
            for (bar, ink) in [
                (bar(0.0, 0.32, 1.0, 0.39), RULE),
                (bar(0.18, 0.5, 0.7, 0.74), MARKER),
                (bar(0.25, 0.58, 0.63, 0.66), INK),
            ] {
                color = color.lerp_to_gamma(ink, cover(bar) * on_card);
            }
            let alpha = cover(card(0.0));
            rgba.extend([
                color.r(),
                color.g(),
                color.b(),
                (alpha * 255.0).round() as u8,
            ]);
        }
    }
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}
