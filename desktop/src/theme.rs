//! HumbleBee AI look for the window: the colors and fonts of docs/DESIGN.md.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0a);
pub const BG_DEEP: Color32 = BG;
/// Hovered rows and the picked task.
pub const CARD: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
/// The picked project.
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x16, 0x16, 0x16);
pub const FG: Color32 = Color32::from_rgb(0xed, 0xed, 0xed);
pub const WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
/// Task names that are not picked.
pub const SOFT: Color32 = Color32::from_rgb(0xd0, 0xd0, 0xd0);
/// Project names that are not picked.
pub const DIM: Color32 = Color32::from_rgb(0xb5, 0xb5, 0xb5);
pub const MUTED: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);
/// Lines between blocks.
pub const BORDER: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
/// Lines between table rows.
pub const ROW_LINE: Color32 = Color32::from_rgb(0x16, 0x16, 0x16);
/// Outlines of inputs and outlined buttons.
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const BORDER_FOCUS: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);
/// Honey yellow, only for the running timer and Start.
pub const PRIMARY: Color32 = Color32::from_rgb(0xf5, 0xb0, 0x14);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0x8a, 0x80);

/// Corner rounding of buttons and inputs: soft, not pill-shaped.
pub const RADIUS: u8 = 6;

/// Manrope for text and IBM Plex Mono for the clock, both bundled (OFL) so nothing is fetched.
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let bundled = [
        (
            "manrope",
            &include_bytes!("../assets/fonts/manrope-500.ttf")[..],
            FontFamily::Proportional,
        ),
        (
            "plex-mono",
            &include_bytes!("../assets/fonts/ibm-plex-mono-400.ttf")[..],
            FontFamily::Monospace,
        ),
    ];
    for (name, bytes, family) in bundled {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
        // egui's own fonts stay behind as fallback for symbols the bundled ones lack.
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.into());
    }
    fonts
}

/// Dark visuals built from the website's tokens.
pub fn visuals() -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = BG_DEEP;
    visuals.faint_bg_color = CARD;
    visuals.override_text_color = Some(FG);
    visuals.hyperlink_color = PRIMARY;
    visuals.warn_fg_color = WARN;
    visuals.selection.bg_fill = Color32::from_rgb(0x3a, 0x3a, 0x3a);
    visuals.selection.stroke = Stroke::new(1.0_f32, FG);
    let widgets = &mut visuals.widgets;
    for (state, fill, stroke) in [
        (&mut widgets.noninteractive, BG, BORDER),
        (&mut widgets.inactive, BG, BORDER_STRONG),
        (&mut widgets.hovered, CARD, BORDER_FOCUS),
        (&mut widgets.active, CARD, FG),
        (&mut widgets.open, CARD, BORDER_STRONG),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, stroke);
        state.corner_radius = CornerRadius::same(RADIUS);
    }
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    visuals
}

/// Honey outline around a focused text field; egui draws it with `selection.stroke`, which is dark here.
pub fn focus_ring(ui: &egui::Ui, response: &egui::Response) {
    if response.has_focus() {
        let stroke = Stroke::new(2.0_f32, PRIMARY);
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(RADIUS),
            stroke,
            egui::StrokeKind::Outside,
        );
    }
}

/// The hivetime logo as the window icon.
pub fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo-256.png"))
        .expect("the bundled logo is a valid PNG")
}

/// Puts the fonts, colors and a comfortable control size on the window.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_visuals(visuals());
    ctx.all_styles_mut(|style| {
        // Apple's desktop minimum hit target is 28 by 28 points.
        style.spacing.interact_size.y = 28.0;
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.item_spacing = egui::vec2(8.0, 10.0);
    });
}
