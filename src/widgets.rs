use crate::locale;

use eframe::egui::{
    self, Color32, ComboBox, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    ProgressBar, Response, Stroke, TextEdit, TextStyle, Ui, Vec2, Visuals,
};

use crate::{
    icons::{self, Icon},
    model::{Density, Palette, Pillar, Preferences, Theme, duration},
};

pub const NAV_TEXT: Color32 = Color32::from_rgb(238, 244, 248);
pub const CARD_RADIUS: u8 = 18;
pub const FEATURE_RADIUS: u8 = 24;
pub const DIALOG_RADIUS: u8 = 18;
pub const CONTROL_RADIUS: u8 = 9;

pub struct ThemeColors {
    pub rail: Color32,
    pub hero: Color32,
    pub rest: Color32,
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
            rest: mix(rail, rgb([60, 118, 150]), 33),
            active: mix(rail, tint, 32),
            on_dark: mix(NAV_TEXT, tint, 19),
            accent,
            tint,
        }
    }
}

impl ThemeColors {
    pub fn navigation_surface(&self, dark: bool) -> Color32 {
        if dark {
            self.rail
        } else {
            mix(Color32::WHITE, self.tint, 3)
        }
    }

    pub fn navigation_active(&self, dark: bool) -> Color32 {
        if dark {
            self.active
        } else {
            mix(Color32::WHITE, self.tint, 18)
        }
    }
}

fn heading_family() -> FontFamily {
    FontFamily::Name("Study headings".into())
}

pub fn set_typefaces(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Some(directory) = std::env::var_os("WINDIR") {
        let directory = std::path::PathBuf::from(directory).join("Fonts");
        if let Ok(bytes) = std::fs::read(directory.join("segoeui.ttf")) {
            fonts
                .font_data
                .insert("Segoe UI".into(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "Segoe UI".into());
        }
        if let Ok(bytes) = std::fs::read(directory.join("seguisb.ttf")) {
            fonts.font_data.insert(
                "Segoe UI Semibold".into(),
                FontData::from_owned(bytes).into(),
            );
        }
        if let Ok(bytes) = std::fs::read(directory.join("tahoma.ttf")) {
            fonts
                .font_data
                .insert("Tahoma".into(), FontData::from_owned(bytes).into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                let fallbacks = fonts.families.entry(family).or_default();
                fallbacks.insert(1.min(fallbacks.len()), "Tahoma".into());
            }
        }
    }
    let mut headings = fonts.families[&FontFamily::Proportional].clone();
    if fonts.font_data.contains_key("Segoe UI Semibold") {
        headings.insert(0, "Segoe UI Semibold".into());
    }
    fonts.families.insert(heading_family(), headings);
    icons::install(&mut fonts);
    ctx.set_fonts(fonts);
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
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("primary-button-color"), rgb(prefs.accent)));
    let colors = prefs.palette.colors();
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.style_mut_of(theme, |style| {
            let mut visuals = match theme {
                egui::Theme::Dark => Visuals::dark(),
                egui::Theme::Light => Visuals::light(),
            };
            let (panel, card, field, ink, weak, label) = if visuals.dark_mode {
                (
                    [19, 23, 24],
                    [29, 35, 36],
                    [23, 28, 28],
                    [237, 241, 245],
                    [183, 192, 200],
                    colors.on_dark,
                )
            } else {
                (
                    [245, 247, 247],
                    [255, 255, 255],
                    [255, 255, 255],
                    [28, 36, 34],
                    [77, 86, 81],
                    colors.rail,
                )
            };
            let tint = colors.tint;
            let dark = visuals.dark_mode;
            visuals.error_fg_color = rgb(if dark { [255, 166, 158] } else { [158, 42, 39] });
            visuals.panel_fill = mix(rgb(panel), tint, if dark { 6 } else { 3 });
            visuals.window_fill = mix(rgb(card), tint, if dark { 9 } else { 1 });
            visuals.extreme_bg_color = mix(rgb(field), tint, if dark { 8 } else { 3 });
            let ink = mix(rgb(ink), tint, 5);
            visuals.widgets.noninteractive.fg_stroke.color = ink;
            visuals.weak_text_color = Some(mix(rgb(weak), tint, 9));
            visuals.hyperlink_color = label;
            visuals.selection.bg_fill = mix(visuals.window_fill, tint, if dark { 35 } else { 21 });
            visuals.selection.stroke.color = contrast(visuals.selection.bg_fill);
            visuals.window_corner_radius = DIALOG_RADIUS.into();
            visuals.menu_corner_radius = 15.into();
            let surface = visuals.window_fill;
            let border = mix(surface, tint, if dark { 30 } else { 18 });
            visuals.window_stroke.color = border;
            visuals.widgets.noninteractive.bg_stroke.color = border;
            let focus = mix(ink, tint, 20);
            for (widget, amount) in [
                (&mut visuals.widgets.inactive, 3),
                (&mut visuals.widgets.hovered, 12),
                (&mut visuals.widgets.active, 21),
                (&mut visuals.widgets.open, 15),
            ] {
                widget.corner_radius = CONTROL_RADIUS.into();
                widget.fg_stroke.color = ink;
                widget.weak_bg_fill = mix(surface, tint, amount);
                widget.bg_fill = widget.weak_bg_fill;
                if amount == 21 {
                    widget.bg_stroke = Stroke::new(2.0_f32, focus);
                } else {
                    widget.bg_stroke = Stroke::new(
                        1.0_f32,
                        mix(surface, ink, if amount == 3 { 16 } else { 31 }),
                    );
                }
                widget.expansion = 0.0;
            }
            visuals.widgets.noninteractive.corner_radius = CONTROL_RADIUS.into();
            style.visuals = visuals;
            let compact = prefs.density == Density::Compact;
            style.spacing.item_spacing = Vec2::new(10.0, if compact { 5.0 } else { 9.0 });
            style.spacing.scroll = egui::style::ScrollStyle::solid();
            style.spacing.icon_width = 17.0;
            style.spacing.button_padding = Vec2::new(12.0, if compact { 4.0 } else { 6.0 });
            style.spacing.interact_size.y = if compact { 32.0 } else { 36.0 };
            style
                .text_styles
                .insert(TextStyle::Heading, FontId::new(36.0, heading_family()));
            if let Some(body) = style.text_styles.get_mut(&TextStyle::Body) {
                body.size = 16.0;
            }
            if let Some(button) = style.text_styles.get_mut(&TextStyle::Button) {
                button.size = 15.0;
            }
            if let Some(small) = style.text_styles.get_mut(&TextStyle::Small) {
                small.size = 13.0;
            }
        });
    }
}

pub fn accent(ui: &Ui) -> Color32 {
    ui.ctx().data(|data| {
        data.get_temp(egui::Id::new("primary-button-color"))
            .unwrap_or(ui.visuals().selection.bg_fill)
    })
}

pub fn primary_icon(ui: &mut Ui, icon: Icon, text: impl Into<String>) -> Response {
    filled_action(ui, icon, text.into(), accent(ui))
}

pub fn danger_icon(ui: &mut Ui, icon: Icon, text: &str) -> Response {
    filled_action(ui, icon, text.into(), ui.visuals().error_fg_color)
}

fn filled_action(ui: &mut Ui, icon: Icon, text: String, fill: Color32) -> Response {
    let ink = contrast(fill);
    ui.scope(|ui| {
        let visuals = &mut ui.visuals_mut().widgets;
        visuals.inactive.weak_bg_fill = fill;
        visuals.inactive.bg_stroke = Stroke::NONE;
        visuals.hovered.weak_bg_fill = mix(fill, ink, 5);
        visuals.hovered.bg_stroke = Stroke::NONE;
        visuals.active.weak_bg_fill = mix(fill, ink, 8);
        visuals.active.bg_stroke = Stroke::NONE;
        for state in [
            &mut visuals.inactive,
            &mut visuals.hovered,
            &mut visuals.active,
        ] {
            state.fg_stroke.color = ink;
        }
        let label = locale::rich(text)
            .font(FontId::new(15.0, heading_family()))
            .color(ink);
        let min_size = Vec2::new(0.0, 43.0);
        let response = icons::button(ui, icon, Some(label), min_size, false);
        if response.has_focus() {
            ui.painter().rect_stroke(
                response.rect.shrink(3.0),
                CONTROL_RADIUS - 2,
                Stroke::new(2.0_f32, ink),
                egui::StrokeKind::Inside,
            );
        }
        response
    })
    .inner
}

pub fn heading(ui: &mut Ui, title: &str, detail: &str) {
    ui.heading(locale::text(title));
    if !detail.is_empty() {
        ui.label(locale::rich(detail).weak());
    }
    ui.add_space(12.0);
}

pub fn overline(ui: &mut Ui, text: &str) {
    let color = ui.visuals().hyperlink_color;
    ui.label(locale::rich(text).size(11.0).color(color).strong());
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(locale::rich(text).heading().size(21.0).strong());
}

pub fn subject_dot(ui: &mut Ui, pillar: &Pillar) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 4.5, pillar_color(pillar));
}

pub fn subject_totals(ui: &mut Ui, totals: Vec<(&Pillar, f64)>, empty: &str) {
    if totals.is_empty() {
        ui.label(locale::rich(empty).weak());
    }
    for (pillar, seconds) in totals {
        locale::row(ui, true, |ui| {
            subject_dot(ui, pillar);
            ui.label(locale::user_text(format!(
                "{}{} · {}",
                pillar.name,
                if pillar.archived {
                    locale::translate(" (archived)")
                } else {
                    ""
                },
                duration(seconds),
            )));
        });
    }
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
            let content_width = (width - f32::from(inset) * 2.0 - 2.0).max(0.0);
            ui.set_min_width(content_width);
            if locale::rtl() {
                ui.with_layout(egui::Layout::top_down(egui::Align::RIGHT), |ui| {
                    ui.set_width(content_width);
                    draw(ui)
                })
                .inner
            } else {
                draw(ui)
            }
        })
        .inner
}

pub fn text_field(ui: &mut Ui, label: &str, text: &mut String, multiline: bool) -> Response {
    edit_field(ui, label, text, multiline, None)
}

pub fn search_field(ui: &mut Ui, label: &str, text: &mut String) -> Response {
    edit_field(ui, label, text, false, Some(Icon::Search))
}

fn edit_field(
    ui: &mut Ui,
    label: &str,
    text: &mut String,
    multiline: bool,
    icon: Option<Icon>,
) -> Response {
    let label = field_label(ui, label);
    let id = label.id.with("text-entry");
    let focused = ui.memory(|memory| memory.has_focus(id));
    let rtl = locale::rtl();
    let mut layout_text = |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width| {
        let text = text.as_str();
        let shown = if focused {
            std::borrow::Cow::Borrowed(text)
        } else {
            locale::visual(text)
        };
        let mut job = egui::text::LayoutJob::simple(
            shown.into_owned(),
            TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
            wrap_width,
        );
        job.halign = if rtl {
            egui::Align::RIGHT
        } else {
            egui::Align::LEFT
        };
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let edit = if multiline {
        TextEdit::multiline(text).desired_rows(2)
    } else {
        TextEdit::singleline(text)
    };
    let response = field_style(ui, |ui| {
        let margin = Margin {
            left: if icon.is_some() { 40 } else { 12 },
            right: 12,
            top: 10,
            bottom: 10,
        };
        ui.add(
            edit.id(id)
                .horizontal_align(locale::align())
                .layouter(&mut layout_text)
                .margin(margin)
                .desired_width(f32::INFINITY),
        )
        .labelled_by(label.id)
    });
    if focused && matches!(locale::visual(text), std::borrow::Cow::Owned(_)) {
        ui.label(
            locale::rich(format!(
                "{} · {}",
                locale::translate("Arabic text preview"),
                text
            ))
            .weak()
            .small(),
        );
    }
    if let Some(icon) = icon {
        icon.paint(
            ui,
            response.rect.left_center() + Vec2::new(20.0, 0.0),
            17.0,
            ui.visuals().weak_text_color(),
        );
    }
    response
}

pub fn date_picker(ui: &mut Ui, day: &mut chrono::NaiveDate, id: &str, week_start: u8) -> Response {
    use crate::model::{add_days, week_start as start_of_week};
    use chrono::Datelike;
    const SHORT_DAYS: [&str; 7] = ["ن", "ث", "ر", "خ", "ج", "س", "ح"];

    if !locale::rtl() {
        return ui.add(
            egui_extras::DatePickerButton::new(day)
                .id_salt(id)
                .show_icon(false)
                .format("%d %b %Y"),
        );
    }
    let mut response = ui
        .push_id(id, |ui| {
            icons::action(ui, Icon::Calendar, locale::date(*day, "%d %b %Y"))
        })
        .inner;
    let month_id = response.id.with("month");
    let selected_month = day.with_day(1).expect("first of month");
    let mut month = ui
        .data(|data| data.get_temp(month_id))
        .unwrap_or(selected_month);
    if response.clicked() {
        month = selected_month;
    }
    let mut picked = None;
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(280.0);
            locale::row(ui, false, |ui| {
                if icons::only(ui, Icon::Next, "Previous month").clicked() {
                    if let Some(previous) = month
                        .checked_sub_months(chrono::Months::new(1))
                        .filter(|d| d.year() >= 1900)
                    {
                        month = previous;
                    }
                }
                ui.label(locale::rich(locale::month_year(month)).strong());
                if icons::only(ui, Icon::Previous, "Next month").clicked() {
                    if let Some(next) = month
                        .checked_add_months(chrono::Months::new(1))
                        .filter(|d| d.year() <= 9998)
                    {
                        month = next;
                    }
                }
            });
            locale::row(ui, false, |ui| {
                for offset in 0..7 {
                    ui.add_sized(
                        [32.0, 22.0],
                        egui::Label::new(SHORT_DAYS[(usize::from(week_start) + offset) % 7]),
                    );
                }
            });
            let first = start_of_week(month, week_start);
            for row in 0..6 {
                locale::row(ui, false, |ui| {
                    for offset in 0..7 {
                        let date = add_days(first, row * 7 + offset);
                        let button = egui::Button::new(date.day().to_string())
                            .small()
                            .selected(date == *day);
                        if ui
                            .add_enabled(
                                date.month() == month.month(),
                                button.min_size(egui::vec2(32.0, 25.0)),
                            )
                            .clicked()
                        {
                            picked = Some(date);
                            ui.close();
                        }
                    }
                });
            }
        });
    ui.data_mut(|data| data.insert_temp(month_id, month));
    if let Some(date) = picked.filter(|date| *date != *day) {
        *day = date;
        response.mark_changed();
    }
    response
}

fn field_label(ui: &mut Ui, text: &str) -> Response {
    ui.label(locale::rich(text).font(FontId::new(14.0, heading_family())))
}

fn field_style<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
    let border = field_outline(ui);
    let focus = ui.visuals().hyperlink_color;
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        let fill = visuals.extreme_bg_color;
        visuals.selection.stroke = Stroke::new(2.0_f32, focus);
        for (widget, stroke) in [
            (&mut visuals.widgets.inactive, Stroke::new(1.0_f32, border)),
            (&mut visuals.widgets.hovered, Stroke::new(1.0_f32, focus)),
            (&mut visuals.widgets.active, Stroke::new(2.0_f32, focus)),
            (&mut visuals.widgets.open, Stroke::new(2.0_f32, focus)),
        ] {
            widget.bg_stroke = stroke;
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
        }
        draw(ui)
    })
    .inner
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: impl AsRef<str>) -> Response {
    let outline = field_outline(ui);
    ui.scope(|ui| {
        let visuals = &mut ui.visuals_mut().widgets;
        for widget in [
            &mut visuals.inactive,
            &mut visuals.hovered,
            &mut visuals.active,
        ] {
            widget.corner_radius = 4.into();
            if widget.bg_stroke.width < 2.0 {
                widget.bg_stroke = Stroke::new(1.0_f32, outline);
            }
        }
        ui.checkbox(checked, locale::text(label))
    })
    .inner
}

fn field_outline(ui: &Ui) -> Color32 {
    mix(ui.visuals().window_fill, ui.visuals().text_color(), 45)
}

pub fn select<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut T,
    options: &[T],
    name: impl Fn(T) -> String,
) -> Response {
    let label = field_label(ui, label);
    field_style(ui, |ui| {
        ComboBox::from_id_salt(id)
            .width(ui.available_width().min(340.0))
            .selected_text(locale::text(name(*value)))
            .show_ui(ui, |ui| {
                for &option in options {
                    ui.selectable_value(value, option, locale::text(name(option)));
                }
            })
            .response
            .labelled_by(label.id)
    })
}

pub fn minutes(
    ui: &mut Ui,
    label: &str,
    value: &mut u16,
    range: std::ops::RangeInclusive<u16>,
) -> Response {
    locale::row(ui, false, |ui| {
        let label = field_label(ui, label);
        field_style(ui, |ui| {
            ui.add(
                egui::DragValue::new(value)
                    .range(range)
                    .suffix(locale::text(" min")),
            )
        })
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
        locale::message("{} studied · No target", &[&(duration(seconds))])
    } else if seconds >= goal {
        locale::message("{} / {} · Met", &[&(duration(seconds)), &(duration(goal))])
    } else {
        format!("{} / {}", duration(seconds), duration(goal))
    };
    ui.label(locale::rich(label).strong());
    ui.label(locale::rich(amount).small().weak());
    if goal > 0.0 {
        meter(ui, seconds / goal, accent(ui));
    }
}

pub fn two(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 620.0 {
        left(ui);
        ui.add_space(8.0);
        right(ui);
    } else {
        ui.columns(2, |cols| {
            let first = usize::from(locale::rtl());
            left(&mut cols[first]);
            right(&mut cols[1 - first]);
        });
    }
}

pub fn adaptive_panels(
    ui: &mut Ui,
    breakpoint: f32,
    left_share: f32,
    mut draw: impl FnMut(&mut Ui, bool),
) {
    let available = ui.available_width();
    if available < breakpoint {
        draw(ui, true);
        ui.add_space(10.0);
        draw(ui, false);
        return;
    }

    let gap = 16.0;
    let left = (available - gap) * left_share;
    let item_gap = ui.spacing().item_spacing.x;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
            ui.spacing_mut().item_spacing.x = item_gap;
            ui.set_width(left);
            draw(ui, true);
        });
        ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
            ui.spacing_mut().item_spacing.x = item_gap;
            ui.set_width(available - left - gap);
            draw(ui, false);
        });
    });
}

pub fn due_label(day: Option<chrono::NaiveDate>, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let date = |day: chrono::NaiveDate| {
        locale::date(
            day,
            if day.year() == today.year() {
                "%b %-d"
            } else {
                "%b %-d, %Y"
            },
        )
    };
    match day {
        Some(d) if d < today => locale::message("Overdue since {}", &[&(date(d))]),
        Some(d) if d == today => "Due today".into(),
        Some(d) => locale::message("Due {}", &[&(date(d))]),
        None => "No due date".into(),
    }
}
