use eframe::egui::{self, Frame, Margin, Stroke, Ui, Vec2};

use crate::{
    app::FileAction,
    icons::{self, Icon},
    locale,
    model::Preferences,
    theme::{self, Definition, Registry, Rgb},
    widgets::{self, rgb},
};

pub struct Editor {
    definition: Definition,
    error: Option<&'static str>,
}

impl Editor {
    pub fn new(definition: Definition) -> Self {
        Self {
            definition,
            error: None,
        }
    }
}

pub fn show(
    ui: &mut Ui,
    prefs: &mut Preferences,
    editor: &mut Option<Editor>,
) -> Option<FileAction> {
    widgets::card(ui, |ui| {
        widgets::title(ui, "Color theme");
        if let Some(editing) = editor {
            if edit(ui, prefs, editing) {
                *editor = None;
            }
            return None;
        }

        pick_theme(ui, prefs);
        locale::row(ui, true, |ui| {
            let label = ui.label(locale::rich("Accent color").strong());
            ui.color_edit_button_srgb(&mut prefs.accent)
                .labelled_by(label.id);
            if icons::action(ui, Icon::Undo, "Reset to theme accent").clicked() {
                prefs.accent = Registry::new(&prefs.custom_themes)
                    .selected(&prefs.theme_id)
                    .seed;
            }
        });
        let definition = Registry::new(&prefs.custom_themes).selected(&prefs.theme_id);
        previews(ui, definition, prefs.accent);
        ui.add_space(6.0);
        let mut file = None;
        let index = prefs
            .custom_themes
            .iter()
            .position(|theme| theme.id == prefs.theme_id);
        locale::row(ui, true, |ui| {
            if icons::action(ui, Icon::Add, "New theme").clicked() {
                *editor = Some(Editor::new(Definition::new(String::new(), prefs.accent)));
            }
            if let Some(index) = index {
                if icons::action(ui, Icon::Edit, "Edit theme").clicked() {
                    *editor = Some(Editor::new(prefs.custom_themes[index].clone()));
                }
                if icons::action(ui, Icon::Delete, "Delete theme").clicked() {
                    prefs.custom_themes.remove(index);
                    restore_default(prefs);
                }
            }
            if icons::action(ui, Icon::Upload, "Import theme").clicked() {
                file = Some(FileAction::ImportTheme);
            }
            if icons::action(ui, Icon::Download, "Export theme").clicked() {
                file = Some(FileAction::ExportTheme);
            }
            if icons::action(ui, Icon::Restore, "Restore default theme").clicked() {
                restore_default(prefs);
            }
        });
        file
    })
}

fn restore_default(prefs: &mut Preferences) {
    prefs.theme_id = theme::DEFAULT_ID.to_owned();
    prefs.accent = Registry::default_theme().seed;
}

fn pick_theme(ui: &mut Ui, prefs: &mut Preferences) {
    let registry = Registry::new(&prefs.custom_themes);
    let selected = registry.selected(&prefs.theme_id);
    let label = ui.label(locale::rich("Theme preset").strong());
    egui::ComboBox::from_id_salt("appearance-color-theme")
        .width(ui.available_width().min(340.0))
        .selected_text(theme_name(
            selected,
            !prefs
                .custom_themes
                .iter()
                .any(|theme| theme.id == selected.id),
        ))
        .show_ui(ui, |ui| {
            ui.label(locale::rich("Built-in themes").small().weak());
            let mut built_in_group = true;
            for (definition, built_in) in registry.entries() {
                if !built_in && built_in_group {
                    built_in_group = false;
                    ui.separator();
                    ui.label(locale::rich("Custom themes").small().weak());
                }
                if ui
                    .selectable_label(
                        definition.id == prefs.theme_id,
                        theme_name(definition, built_in),
                    )
                    .clicked()
                    && definition.id != prefs.theme_id
                {
                    prefs.theme_id.clone_from(&definition.id);
                    prefs.accent = definition.seed;
                }
            }
        })
        .response
        .labelled_by(label.id);
}

fn theme_name(definition: &Definition, built_in: bool) -> String {
    if built_in {
        locale::text(&definition.name)
    } else {
        locale::user_text(&definition.name)
    }
}

fn edit(ui: &mut Ui, prefs: &mut Preferences, editor: &mut Editor) -> bool {
    let definition = &mut editor.definition;
    let index = prefs
        .custom_themes
        .iter()
        .position(|theme| theme.id == definition.id);
    ui.label(
        locale::rich(if index.is_some() {
            "Edit theme"
        } else {
            "New theme"
        })
        .strong(),
    );
    if widgets::text_field(ui, "Theme name", &mut definition.name, false).changed() {
        editor.error = None;
    }
    locale::row(ui, true, |ui| {
        let label = ui.label(locale::rich("Seed color").strong());
        let mut seed = definition.seed;
        if ui
            .color_edit_button_srgb(&mut seed)
            .labelled_by(label.id)
            .changed()
        {
            definition.set_seed(seed);
            editor.error = None;
        }
    });
    let accent = index
        .filter(|&index| {
            prefs.theme_id == definition.id && prefs.accent != prefs.custom_themes[index].seed
        })
        .map_or(definition.seed, |_| prefs.accent);
    previews(ui, definition, accent);
    ui.add_space(6.0);
    if let Some(error) = editor.error {
        ui.colored_label(ui.visuals().error_fg_color, locale::text(error));
    }
    locale::row(ui, true, |ui| {
        if widgets::primary_icon(ui, Icon::Done, "Use this theme").clicked() {
            definition.name = definition.name.trim().to_owned();
            if let Err(error) = definition.validate() {
                editor.error = Some(error);
            } else {
                if let Some(index) = index {
                    prefs.custom_themes[index] = definition.clone();
                } else {
                    prefs.custom_themes.push(definition.clone());
                }
                prefs.theme_id.clone_from(&definition.id);
                prefs.accent = accent;
                return true;
            }
        }
        icons::action(ui, Icon::Close, "Cancel").clicked()
    })
    .inner
}

fn previews(ui: &mut Ui, definition: &Definition, accent: Rgb) {
    ui.add_space(5.0);
    widgets::two(
        ui,
        |ui| preview(ui, definition, accent, false),
        |ui| preview(ui, definition, accent, true),
    );
}

fn preview(ui: &mut Ui, definition: &Definition, accent: Rgb, dark: bool) {
    let colors = definition.colors(dark, accent);
    let width = ui.available_width();
    Frame::new()
        .fill(rgb(colors.background))
        .stroke(Stroke::new(1.0_f32, rgb(colors.border)))
        .corner_radius(widgets::CONTROL_RADIUS)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width((width - 26.0).max(0.0));
            ui.style_mut().visuals = widgets::theme_visuals(colors, dark);
            ui.label(
                locale::rich(if dark {
                    "Dark preview"
                } else {
                    "Light preview"
                })
                .strong(),
            );
            locale::row(ui, true, |ui| {
                for (color, label) in [
                    (colors.surface, "Surface"),
                    (colors.field, "Field"),
                    (colors.text, "Text"),
                    (colors.field_border, "Border"),
                    (colors.primary.fill, "Accent color"),
                ] {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(24.0, 22.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, rgb(color));
                    ui.painter().rect_stroke(
                        rect,
                        4.0,
                        Stroke::new(1.0_f32, rgb(colors.field_border)),
                        egui::StrokeKind::Inside,
                    );
                    response.on_hover_text(locale::text(label));
                }
            });
            Frame::new()
                .fill(rgb(colors.primary.fill))
                .corner_radius(widgets::CONTROL_RADIUS)
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.label(
                        locale::rich("Start studying")
                            .color(rgb(colors.primary.text))
                            .strong(),
                    );
                });
        });
}
