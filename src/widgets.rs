use eframe::egui::{
    self, Button, Color32, ComboBox, Frame, Margin, ProgressBar, Response, RichText, Stroke,
    TextEdit, TextStyle, Ui, Vec2, Visuals,
};

use crate::model::{Density, Palette, Pillar, Preferences, Theme, duration};

pub const NAV_TEXT: Color32 = Color32::from_rgb(238, 244, 248);
pub const CARD_RADIUS: u8 = 19;
pub const FEATURE_RADIUS: u8 = 24;
pub const DIALOG_RADIUS: u8 = 22;
pub const CONTROL_RADIUS: u8 = 11;

pub struct ThemeColors {
    pub rail: Color32,
    pub hero: Color32,
    pub active: Color32,
    pub on_dark: Color32,
    pub accent: [u8; 3],
    tint: Color32,
}

impl Palette {
    pub fn colors(self) -> ThemeColors {
        let (rail, tint, accent) = match self {
            Self::Forest => ([27, 47, 39], [69, 146, 106], [224, 158, 111]),
            Self::Ocean => ([19, 36, 61], [61, 139, 211], [123, 189, 241]),
            Self::Plum => ([42, 29, 63], [147, 94, 192], [199, 160, 244]),
            Self::Rose => ([54, 24, 39], [200, 80, 126], [245, 157, 187]),
            Self::Amber => ([52, 35, 22], [197, 133, 54], [244, 190, 102]),
            Self::Slate => ([31, 37, 47], [118, 132, 158], [169, 192, 225]),
        };
        let rail = rgb(rail);
        let tint = rgb(tint);
        ThemeColors {
            rail,
            hero: mix(rail, tint, 24),
            active: mix(rail, tint, 32),
            on_dark: mix(NAV_TEXT, tint, 19),
            accent,
            tint,
        }
    }
}

fn mix(base: Color32, tint: Color32, percent: u16) -> Color32 {
    let blend =
        |a: u8, b: u8| ((u16::from(a) * (100 - percent) + u16::from(b) * percent + 50) / 100) as u8;
    Color32::from_rgb(
        blend(base.r(), tint.r()),
        blend(base.g(), tint.g()),
        blend(base.b(), tint.b()),
    )
}

pub const PILLAR_COLORS: [[u8; 3]; 8] = [
    [66, 130, 102],
    [183, 89, 64],
    [94, 115, 169],
    [139, 90, 145],
    [164, 119, 39],
    [60, 129, 140],
    [161, 79, 116],
    [104, 116, 61],
];

pub fn rgb(color: [u8; 3]) -> Color32 {
    Color32::from_rgb(color[0], color[1], color[2])
}

pub fn pillar_color(pillar: &Pillar) -> Color32 {
    rgb(pillar
        .custom_color
        .unwrap_or(PILLAR_COLORS[pillar.color % PILLAR_COLORS.len()]))
}

pub fn contrast(color: Color32) -> Color32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance =
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b());
    if luminance > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub fn appearance(ctx: &egui::Context, prefs: &Preferences) {
    let theme = match prefs.theme {
        Theme::System => egui::ThemePreference::System,
        Theme::Light => egui::ThemePreference::Light,
        Theme::Dark => egui::ThemePreference::Dark,
    };
    ctx.set_theme(theme);
    ctx.set_zoom_factor(f32::from(prefs.scale_percent) / 100.0);
    let colors = prefs.palette.colors();
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.style_mut_of(theme, |style| {
            let mut visuals = match theme {
                egui::Theme::Dark => Visuals::dark(),
                egui::Theme::Light => Visuals::light(),
            };
            let (panel, card, field, ink, weak, label) = if visuals.dark_mode {
                (
                    [22, 25, 29],
                    [32, 36, 42],
                    [25, 29, 34],
                    [237, 241, 245],
                    [183, 192, 200],
                    colors.on_dark,
                )
            } else {
                (
                    [250, 249, 248],
                    [255, 255, 255],
                    [255, 255, 255],
                    [25, 33, 43],
                    [72, 80, 91],
                    colors.rail,
                )
            };
            let tint = colors.tint;
            let dark = visuals.dark_mode;
            visuals.panel_fill = mix(rgb(panel), tint, if dark { 9 } else { 6 });
            visuals.window_fill = mix(rgb(card), tint, if dark { 12 } else { 3 });
            visuals.extreme_bg_color = mix(rgb(field), tint, if dark { 10 } else { 4 });
            let ink = mix(rgb(ink), tint, 5);
            visuals.widgets.noninteractive.fg_stroke.color = ink;
            visuals.weak_text_color = Some(mix(rgb(weak), tint, 9));
            visuals.hyperlink_color = label;
            visuals.selection.bg_fill = rgb(prefs.accent);
            visuals.selection.stroke.color = contrast(visuals.selection.bg_fill);
            visuals.window_corner_radius = DIALOG_RADIUS.into();
            visuals.menu_corner_radius = 15.into();
            let surface = visuals.window_fill;
            let border = mix(surface, tint, 28);
            visuals.window_stroke.color = border;
            visuals.widgets.noninteractive.bg_stroke.color = border;
            for (widget, amount) in [
                (&mut visuals.widgets.inactive, 14),
                (&mut visuals.widgets.hovered, 23),
                (&mut visuals.widgets.active, 32),
                (&mut visuals.widgets.open, 23),
            ] {
                widget.corner_radius = CONTROL_RADIUS.into();
                widget.fg_stroke.color = ink;
                widget.weak_bg_fill = mix(surface, tint, amount);
                widget.bg_fill = widget.weak_bg_fill;
                if amount == 14 {
                    widget.bg_stroke.color = border;
                }
            }
            visuals.widgets.noninteractive.corner_radius = CONTROL_RADIUS.into();
            style.visuals = visuals;
            let compact = prefs.density == Density::Compact;
            style.spacing.item_spacing = Vec2::new(8.0, if compact { 5.0 } else { 8.0 });
            style.spacing.button_padding = Vec2::new(10.0, if compact { 3.0 } else { 5.0 });
            style.spacing.interact_size.y = if compact { 24.0 } else { 29.0 };
            if let Some(body) = style.text_styles.get_mut(&TextStyle::Body) {
                body.size = 15.0;
            }
            if let Some(button) = style.text_styles.get_mut(&TextStyle::Button) {
                button.size = 14.0;
            }
            if let Some(small) = style.text_styles.get_mut(&TextStyle::Small) {
                small.size = 12.0;
            }
        });
    }
}

pub fn accent(ui: &Ui) -> Color32 {
    ui.visuals().selection.bg_fill
}

pub fn primary(ui: &mut Ui, text: impl Into<String>) -> Response {
    let fill = accent(ui);
    ui.add(
        Button::new(RichText::new(text.into()).color(contrast(fill)).strong())
            .fill(fill)
            .corner_radius(CONTROL_RADIUS),
    )
}

pub fn heading(ui: &mut Ui, tag: &str, title: &str, detail: &str) {
    overline(ui, tag);
    ui.label(RichText::new(title).size(34.0).strong());
    ui.label(RichText::new(detail).weak());
    ui.add_space(10.0);
}

pub fn overline(ui: &mut Ui, text: &str) {
    let color = ui.visuals().hyperlink_color;
    ui.label(RichText::new(text).size(11.0).color(color).strong());
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(20.0).strong());
}

pub fn card<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
    let inset = 16;
    let width = ui.available_width();
    Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(Stroke::new(
            1.0_f32,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ))
        .corner_radius(CARD_RADIUS)
        .inner_margin(Margin::same(inset))
        .show(ui, |ui| {
            ui.set_min_width((width - f32::from(inset) * 2.0 - 2.0).max(0.0));
            draw(ui)
        })
        .inner
}

pub fn text_field(ui: &mut Ui, label: &str, text: &mut String, multiline: bool) -> Response {
    let label = ui.label(RichText::new(label).strong());
    let edit = if multiline {
        TextEdit::multiline(text).desired_rows(2)
    } else {
        TextEdit::singleline(text)
    };
    ui.add(edit.desired_width(f32::INFINITY))
        .labelled_by(label.id)
}

pub fn select<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut T,
    options: &[T],
    name: impl Fn(T) -> String,
) -> Response {
    let label = ui.label(RichText::new(label).strong());
    ComboBox::from_id_salt(id)
        .width(ui.available_width().min(340.0))
        .selected_text(name(*value))
        .show_ui(ui, |ui| {
            for &option in options {
                ui.selectable_value(value, option, name(option));
            }
        })
        .response
        .labelled_by(label.id)
}

pub fn minutes(
    ui: &mut Ui,
    label: &str,
    value: &mut u16,
    range: std::ops::RangeInclusive<u16>,
) -> Response {
    ui.horizontal(|ui| {
        let label = ui.label(label);
        ui.add(egui::DragValue::new(value).range(range).suffix(" min"))
            .labelled_by(label.id)
    })
    .inner
}

pub fn meter(ui: &mut Ui, ratio: f64, fill: Color32) {
    ui.add(
        ProgressBar::new(ratio.clamp(0.0, 1.0) as f32)
            .desired_height(7.0)
            .fill(fill)
            .corner_radius(3.0),
    );
}

pub fn target(ui: &mut Ui, label: &str, seconds: f64, minutes: u16) {
    let goal = f64::from(minutes) * 60.0;
    let amount = if minutes == 0 {
        format!("{} studied · No target", duration(seconds))
    } else if seconds >= goal {
        format!("{} / {} · Met", duration(seconds), duration(goal))
    } else {
        format!("{} / {}", duration(seconds), duration(goal))
    };
    ui.label(RichText::new(label).strong());
    ui.label(RichText::new(amount).small().weak());
    meter(
        ui,
        if goal > 0.0 { seconds / goal } else { 0.0 },
        accent(ui),
    );
}

pub fn two(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 620.0 {
        left(ui);
        ui.add_space(8.0);
        right(ui);
    } else {
        ui.columns(2, |cols| {
            left(&mut cols[0]);
            right(&mut cols[1]);
        });
    }
}

pub fn due_label(day: Option<chrono::NaiveDate>, today: chrono::NaiveDate) -> String {
    match day {
        Some(d) if d < today => format!("Overdue · {}", d.format("%d %b %Y")),
        Some(d) if d == today => "Due today".into(),
        Some(d) => format!("Due {}", d.format("%d %b %Y")),
        None => "No due date".into(),
    }
}
