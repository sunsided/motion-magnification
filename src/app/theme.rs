//! Colors, fonts and widget style.

use std::sync::Arc;

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke,
    TextStyle, Theme, style::HandleShape, vec2,
};

/// Window background.
pub const BACKGROUND: Color32 = Color32::from_rgb(0x12, 0x13, 0x14);

/// Background of the control deck and of the buttons.
pub const PANEL: Color32 = Color32::from_rgb(0x1c, 0x1e, 0x20);

/// Thin lines and scale marks.
pub const LINE: Color32 = Color32::from_rgb(0x3a, 0x3e, 0x42);

/// Primary text, and everything that belongs to the source video.
pub const BONE: Color32 = Color32::from_rgb(0xe9, 0xe6, 0xdd);

/// Secondary text.
pub const MUTED: Color32 = Color32::from_rgb(0x9a, 0x9d, 0x9c);

/// Everything that belongs to the amplified motion.
pub const SIGNAL: Color32 = Color32::from_rgb(0xff, 0x7a, 0x2f);

/// Name of the heavy font family.
const HEAVY: &str = "heavy";

/// Returns the heavy font at `size` points.
#[must_use]
pub fn heavy(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(HEAVY.into()))
}

/// Returns the text font at `size` points.
#[must_use]
pub const fn text(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Installs the fonts and the style.
pub fn install(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, heavy(22.0)),
            (TextStyle::Body, text(17.0)),
            (TextStyle::Button, text(17.0)),
            (TextStyle::Small, text(14.0)),
            (TextStyle::Monospace, text(17.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.slider_rail_height = 4.0;

        let visuals = &mut style.visuals;
        visuals.panel_fill = BACKGROUND;
        visuals.override_text_color = Some(BONE);
        visuals.slider_trailing_fill = true;
        visuals.handle_shape = HandleShape::Rect { aspect_ratio: 0.45 };
        visuals.selection.bg_fill = SIGNAL;
        visuals.selection.stroke = Stroke::new(1.5, SIGNAL);

        let widgets = &mut visuals.widgets;

        for (widget, fill) in [
            (&mut widgets.inactive, PANEL),
            (&mut widgets.hovered, LINE),
            (&mut widgets.active, LINE),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, LINE);
            widget.fg_stroke = Stroke::new(1.5, BONE);
            widget.corner_radius = CornerRadius::same(3);
            widget.expansion = 0.0;
        }

        widgets.inactive.bg_fill = LINE;
    });
}

/// Puts Barlow Condensed before the default fonts.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let medium: &[u8] = include_bytes!("../../assets/BarlowCondensed-Medium.ttf");
    let semi_bold: &[u8] = include_bytes!("../../assets/BarlowCondensed-SemiBold.ttf");
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    for (name, data, family) in [
        ("barlow", medium, FontFamily::Proportional),
        (HEAVY, semi_bold, FontFamily::Name(HEAVY.into())),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(data)));

        let mut names = vec![name.into()];
        names.extend(fallback.iter().cloned());
        fonts.families.insert(family, names);
    }

    fonts
}
