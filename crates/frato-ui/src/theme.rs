//! Colours, sizes and type. Everything on screen takes its look from here.
//!
//! Two colours carry meaning. Yellow, from the carpenter's folding rule, marks what the program
//! asks for now and what has the keyboard. Blue, from the chalk line, marks what is selected.
//! Neither is the only sign: the current question also has a frame and a label, a selected row also
//! has a bar at its edge.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    Shadow, Stroke, TextStyle, Vec2, epaint::text::VariationCoords,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shade {
    #[default]
    Dark,
    Light,
}

/// The colours of one shade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub shade: Shade,
    /// Title, status line and the space between panels.
    pub ground: Color32,
    pub panel: Color32,
    /// Buttons, popups, the row under the pointer.
    pub raised: Color32,
    pub field: Color32,
    /// Separates areas.
    pub line: Color32,
    /// Outlines what can be typed into or clicked.
    pub outline: Color32,
    pub ink: Color32,
    pub ink_quiet: Color32,
    /// The folding rule's yellow, as a fill.
    pub rule: Color32,
    pub on_rule: Color32,
    /// The same meaning as a line or as text on a panel.
    pub rule_ink: Color32,
    pub selection: Color32,
    /// The bar beside a selected row, and the selection in the model.
    pub selection_mark: Color32,
    pub error: Color32,
    pub error_ground: Color32,
    /// Offered to the caller for the space behind the model.
    pub viewport_top: Color32,
    pub viewport_bottom: Color32,
}

const fn rgb(value: u32) -> Color32 {
    let [_, red, green, blue] = value.to_be_bytes();
    Color32::from_rgb(red, green, blue)
}

impl Theme {
    pub const DARK: Self = Self {
        shade: Shade::Dark,
        ground: rgb(0x151a19),
        panel: rgb(0x1d2322),
        raised: rgb(0x2b3432),
        field: rgb(0x121716),
        line: rgb(0x333d3b),
        outline: rgb(0x707f7a),
        ink: rgb(0xe7ebe5),
        ink_quiet: rgb(0xa7b3ae),
        rule: rgb(0xf2c438),
        on_rule: rgb(0x1c1a10),
        rule_ink: rgb(0xf2c438),
        selection: rgb(0x254655),
        selection_mark: rgb(0x77c0e0),
        error: rgb(0xffa08c),
        error_ground: rgb(0x3a2320),
        viewport_top: rgb(0x272f2e),
        viewport_bottom: rgb(0x131817),
    };

    pub const LIGHT: Self = Self {
        shade: Shade::Light,
        ground: rgb(0xdfe4e0),
        panel: rgb(0xf3f5f2),
        raised: rgb(0xffffff),
        field: rgb(0xffffff),
        line: rgb(0xc6cec9),
        outline: rgb(0x74817c),
        ink: rgb(0x181f1d),
        ink_quiet: rgb(0x505c57),
        rule: rgb(0xf2c438),
        on_rule: rgb(0x1c1a10),
        rule_ink: rgb(0x795600),
        selection: rgb(0xcbe2ed),
        selection_mark: rgb(0x1b6a8c),
        error: rgb(0xa02814),
        error_ground: rgb(0xfbe6e1),
        viewport_top: rgb(0xf5f7f5),
        viewport_bottom: rgb(0xd3dad6),
    };

    pub const fn of(shade: Shade) -> Self {
        match shade {
            Shade::Dark => Self::DARK,
            Shade::Light => Self::LIGHT,
        }
    }
}

/// Distances, in points. One step is four points.
pub mod space {
    pub const HAIR: f32 = 2.0;
    pub const S: f32 = 4.0;
    pub const M: f32 = 8.0;
    pub const L: f32 = 12.0;
    pub const XL: f32 = 16.0;
}

/// Sizes of areas and controls, in points.
pub mod size {
    pub const TITLE: f32 = 40.0;
    pub const DEFAULTS: f32 = 34.0;
    pub const STATUS: f32 = 24.0;
    pub const RULE: f32 = 30.0;
    pub const INPUT: f32 = 38.0;
    pub const RAIL_WIDE: f32 = 142.0;
    pub const RAIL_NARROW: f32 = 92.0;
    pub const STRIP: f32 = 54.0;
    pub const TOOL: f32 = 24.0;
    pub const TOOL_NARROW: f32 = 34.0;
    /// The column with tools and properties: three tools side by side.
    pub const INSPECTOR: f32 = 316.0;
    /// The column with views.
    pub const VIEWS: f32 = 152.0;
    pub const VIEWS_WIDE: f32 = 236.0;
    pub const ROW: f32 = 24.0;
    pub const FIELD: f32 = 26.0;
    pub const BUTTON: f32 = 28.0;
    pub const ICON: f32 = 20.0;
    pub const CORNER: u8 = 3;
    /// The upper part of the viewport, where the view says for a moment how it shows the model. Messages stand
    /// below it, unless the viewport is lower than four times this.
    pub const SIGNS: f32 = 56.0;
}

pub mod stroke {
    pub const LINE: f32 = 1.0;
    pub const FOCUS: f32 = 2.0;
    pub const ICON: f32 = 1.4;
}

/// Type sizes, in points.
pub mod text {
    pub const SMALL: f32 = 11.5;
    pub const BODY: f32 = 13.0;
    pub const TITLE: f32 = 14.0;
    pub const INPUT: f32 = 16.0;
}

const REGULAR: &str = "plex";
const STRONG: &str = "plex-strong";
const NARROW: &str = "plex-narrow";
/// The weight that sheets are printed with.
pub(crate) const SHEET: &str = "plex-sheet";

pub fn body() -> FontId {
    FontId::proportional(text::BODY)
}

pub fn small() -> FontId {
    FontId::proportional(text::SMALL)
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG.into()))
}

/// For headings of columns and segments, where space is short.
pub fn narrow(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(NARROW.into()))
}

/// Loads the typeface. Once per context; it takes effect with the next frame.
pub(crate) fn install_fonts(ctx: &egui::Context) {
    const FONT: &[u8] = include_bytes!("../assets/fonts/IBMPlexSans-Variable.ttf");
    let mut fonts = FontDefinitions::default();
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, family, weight, width) in [
        (REGULAR, FontFamily::Proportional, 420.0, 100.0),
        (STRONG, FontFamily::Name(STRONG.into()), 600.0, 100.0),
        (NARROW, FontFamily::Name(NARROW.into()), 500.0, 85.0),
        (SHEET, FontFamily::Name(SHEET.into()), 400.0, 100.0),
    ] {
        let tweak = FontTweak {
            coords: VariationCoords::new([(b"wght", weight), (b"wdth", width)]),
            ..FontTweak::default()
        };
        let data = FontData::from_static(FONT).tweak(tweak);
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        let chain = std::iter::once(name.to_owned())
            .chain(fallbacks.iter().cloned())
            .collect();
        fonts.families.insert(family, chain);
    }
    ctx.set_fonts(fonts);
}

/// Gives egui's own widgets the colours and sizes of the theme.
pub(crate) fn apply(ctx: &egui::Context, theme: &Theme) {
    let dark = theme.shade == Shade::Dark;
    let egui_theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    let text_styles = [
        (TextStyle::Small, small()),
        (TextStyle::Body, body()),
        (TextStyle::Button, body()),
        (TextStyle::Monospace, body()),
        (TextStyle::Heading, strong(text::TITLE)),
    ];
    let mut style = egui::Style {
        text_styles: text_styles.into(),
        ..egui::Style::default()
    };

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::new(space::M, space::S);
    spacing.button_padding = Vec2::new(space::L, space::S);
    spacing.interact_size = Vec2::new(size::BUTTON, size::BUTTON);
    spacing.menu_margin = Margin::same(6);
    spacing.scroll.floating = false;
    spacing.scroll.bar_width = 6.0;
    spacing.scroll.bar_inner_margin = 2.0;
    spacing.scroll.bar_outer_margin = 2.0;
    spacing.scroll.foreground_color = false;

    style.interaction.tooltip_delay = 0.35;
    style.interaction.selectable_labels = false;
    style.animation_time = 0.08;
    style.scroll_animation = egui::style::ScrollAnimation::none();

    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let corner = CornerRadius::same(size::CORNER);
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(theme.ink_quiet);
    visuals.hyperlink_color = theme.selection_mark;
    visuals.faint_bg_color = theme.panel;
    visuals.extreme_bg_color = theme.field;
    visuals.text_edit_bg_color = Some(theme.field);
    visuals.warn_fg_color = theme.rule_ink;
    visuals.error_fg_color = theme.error;
    visuals.window_fill = theme.panel;
    visuals.window_stroke = Stroke::new(stroke::LINE, theme.outline);
    visuals.window_corner_radius = corner;
    visuals.menu_corner_radius = corner;
    visuals.panel_fill = theme.panel;
    let shadow = Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 45 }),
    };
    visuals.window_shadow = shadow;
    visuals.popup_shadow = shadow;
    visuals.selection.bg_fill = theme.selection;
    visuals.selection.stroke = Stroke::new(stroke::LINE, theme.ink);
    visuals.text_cursor.stroke = Stroke::new(2.0, theme.rule_ink);
    visuals.disabled_alpha = 0.6;

    let widgets = &mut visuals.widgets;
    for (widget, fill, outline) in [
        (&mut widgets.noninteractive, theme.panel, theme.line),
        (&mut widgets.inactive, theme.raised, theme.line),
        (&mut widgets.hovered, theme.raised, theme.outline),
        (&mut widgets.active, theme.selection, theme.outline),
        (&mut widgets.open, theme.raised, theme.outline),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(stroke::LINE, outline);
        widget.fg_stroke = Stroke::new(stroke::LINE, theme.ink);
        widget.corner_radius = corner;
        widget.expansion = 0.0;
    }
    // Only the handles of scroll bars are filled with these.
    widgets.inactive.bg_fill = theme.outline;
    widgets.hovered.bg_fill = theme.ink_quiet;
    widgets.active.bg_fill = theme.ink;
    style.visuals = visuals;
    ctx.set_style_of(egui_theme, style);
    ctx.set_theme(egui_theme);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f64 {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(first: Color32, second: Color32) -> f64 {
        let (a, b) = (luminance(first), luminance(second));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The project promises 4.5:1 for text and 3:1 for outlines and marks.
    #[test]
    fn every_colour_keeps_the_promised_contrast() {
        for theme in [Theme::DARK, Theme::LIGHT] {
            let mut pairs = vec![
                ("on_rule on rule", theme.on_rule, theme.rule, 4.5),
                (
                    "error on error_ground",
                    theme.error,
                    theme.error_ground,
                    4.5,
                ),
                ("ink on error_ground", theme.ink, theme.error_ground, 4.5),
            ];
            for ground in [theme.ground, theme.panel, theme.raised, theme.field] {
                pairs.push(("outline", theme.outline, ground, 3.0));
                pairs.push(("selection_mark", theme.selection_mark, ground, 3.0));
            }
            for ground in [
                theme.ground,
                theme.panel,
                theme.raised,
                theme.field,
                theme.selection,
            ] {
                pairs.push(("ink", theme.ink, ground, 4.5));
                pairs.push(("ink_quiet", theme.ink_quiet, ground, 4.5));
                pairs.push(("rule_ink", theme.rule_ink, ground, 4.5));
                pairs.push(("error", theme.error, ground, 4.5));
            }
            for (name, color, ground, least) in pairs {
                let ratio = contrast(color, ground);
                assert!(
                    ratio >= least,
                    "{:?} {name} on {ground:?}: {ratio:.2}",
                    theme.shade
                );
            }
        }
    }
}
