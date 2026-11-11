use eframe::egui::{self, RichText, Ui};

use crate::{
    app::{FileAction, StudyApp, play_alert},
    model::{
        self, AlertSound, AtZero, Data, Density, FocusMode, HomePage, Palette, Preferences,
        Settings, Theme, TimeFormat,
    },
    widgets,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Section {
    #[default]
    Appearance,
    Focus,
    Targets,
    Data,
}

pub struct SettingsDraft {
    timer: Settings,
    preferences: Preferences,
    section: Section,
}

impl From<&Data> for SettingsDraft {
    fn from(data: &Data) -> Self {
        Self {
            timer: data.settings.clone(),
            preferences: data.preferences.clone(),
            section: Section::Appearance,
        }
    }
}

impl StudyApp {
    pub fn settings_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "PREFERENCES & DATA",
            "Settings",
            "Make the app and the study week work the way you do.",
        );
        ui.horizontal_wrapped(|ui| {
            for (section, label) in [
                (Section::Appearance, "Appearance"),
                (Section::Focus, "Focus & alerts"),
                (Section::Targets, "Study targets"),
                (Section::Data, "Backup & export"),
            ] {
                ui.selectable_value(&mut self.settings.section, section, label);
            }
        });
        ui.add_space(6.0);
        let section = self.settings.section;
        match section {
            Section::Appearance => self.appearance_ui(ui),
            Section::Focus => self.timer_settings_ui(ui),
            Section::Targets => self.targets_ui(ui),
            Section::Data => self.data_ui(ui),
        }
        if section != Section::Data {
            ui.add_space(9.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::primary(ui, "Save settings").clicked() {
                    let settings = self.settings.timer.clone();
                    let prefs = self.settings.preferences.clone();
                    let refresh_mode = prefs.focus_mode != self.data.preferences.focus_mode;
                    let refresh_length = settings.focus_minutes != self.data.settings.focus_minutes;
                    if self.commit(|data| {
                        data.settings = settings;
                        data.preferences = prefs;
                    }) {
                        widgets::appearance(ui.ctx(), &self.data.preferences);
                        if refresh_mode {
                            self.focus.mode = self.data.preferences.focus_mode;
                        }
                        if refresh_length {
                            self.focus.minutes = self.data.settings.focus_minutes;
                        }
                        self.notice("Settings saved.");
                    }
                }
                if ui.button("Revert unsaved changes").clicked() {
                    self.settings = SettingsDraft::from(&self.data);
                    self.settings.section = section;
                }
            });
        }
    }

    fn appearance_ui(&mut self, ui: &mut Ui) {
        let prefs = &mut self.settings.preferences;
        widgets::card(ui, |ui| {
            widgets::overline(ui, "LOOK & FEEL");
            widgets::title(ui, "Appearance");
            ui.label(RichText::new("Color theme").strong());
            ui.horizontal_wrapped(|ui| {
                for &palette in Palette::ALL {
                    let selected = prefs.palette == palette;
                    let colors = palette.colors();
                    let accent = widgets::rgb(colors.accent);
                    let tile = egui::Button::new(
                        RichText::new(palette.label())
                            .color(widgets::NAV_TEXT)
                            .strong(),
                    )
                    .fill(colors.rail)
                    .stroke(egui::Stroke::new(
                        if selected { 2.0_f32 } else { 1.0_f32 },
                        if selected { accent } else { colors.active },
                    ))
                    .corner_radius(widgets::CONTROL_RADIUS)
                    .min_size(egui::vec2(104.0, 36.0));
                    let response = ui.add(tile).on_hover_text(if selected {
                        format!("{} color theme selected", palette.label())
                    } else {
                        format!("{} color theme", palette.label())
                    });
                    ui.painter().circle_filled(
                        egui::pos2(response.rect.left() + 12.0, response.rect.center().y),
                        3.0,
                        accent,
                    );
                    if selected {
                        let x = response.rect.right() - 13.0;
                        let y = response.rect.center().y;
                        ui.painter().add(egui::Shape::line(
                            vec![
                                egui::pos2(x - 4.0, y),
                                egui::pos2(x - 1.0, y + 3.0),
                                egui::pos2(x + 5.0, y - 3.0),
                            ],
                            egui::Stroke::new(1.6_f32, accent),
                        ));
                    }
                    if response.clicked() && !selected {
                        prefs.palette = palette;
                        prefs.accent = colors.accent;
                    }
                }
            });
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                widgets::select(
                    &mut cols[0],
                    "theme",
                    "Display mode",
                    &mut prefs.theme,
                    Theme::ALL,
                    |v| v.label().into(),
                );
                widgets::select(
                    &mut cols[1],
                    "density",
                    "Layout spacing",
                    &mut prefs.density,
                    Density::ALL,
                    |v| v.label().into(),
                );
            });
            ui.add(
                egui::Slider::new(&mut prefs.scale_percent, 80..=150)
                    .suffix("%")
                    .step_by(5.0)
                    .text("Interface size"),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = ui.label(RichText::new("Accent color").strong());
                ui.color_edit_button_srgb(&mut prefs.accent)
                    .labelled_by(label.id);
                if ui.button("Reset to theme accent").clicked() {
                    prefs.accent = prefs.palette.colors().accent;
                }
            });
        });
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            widgets::title(ui, "Navigation & time");
            ui.columns(2, |cols| {
                widgets::select(
                    &mut cols[0],
                    "home",
                    "Startup page",
                    &mut prefs.home_page,
                    HomePage::ALL,
                    |v| v.label().into(),
                );
                widgets::select(
                    &mut cols[1],
                    "time-format",
                    "Time display",
                    &mut prefs.time_format,
                    TimeFormat::ALL,
                    |v| v.label().into(),
                );
            });
            ui.label(
                RichText::new(
                    "Keyboard shortcuts · Ctrl+1–5 opens a sidebar page. Ctrl+F opens Focus.",
                )
                .small()
                .weak(),
            );
        });
    }

    fn timer_settings_ui(&mut self, ui: &mut Ui) {
        let prefs = &mut self.settings.preferences;
        let timer = &mut self.settings.timer;
        widgets::card(ui, |ui| {
            widgets::overline(ui, "FOCUS ROUTINE");
            widgets::title(ui, "Timer defaults");
            widgets::select(
                ui,
                "default-mode",
                "Default timer mode",
                &mut prefs.focus_mode,
                FocusMode::ALL,
                |v| v.label().into(),
            );
            widgets::minutes(ui, "Default countdown", &mut timer.focus_minutes, 1..=1440);
            widgets::minutes(ui, "Default break", &mut timer.break_minutes, 1..=1440);
            ui.checkbox(
                &mut prefs.offer_break,
                "Offer a break after each saved session",
            );
            ui.label(RichText::new("Quick countdown presets").strong());
            ui.horizontal_wrapped(|ui| {
                for (i, preset) in prefs.presets.iter_mut().enumerate() {
                    widgets::minutes(ui, &format!("Preset {}", i + 1), preset, 1..=1440);
                }
            });
        });
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            widgets::title(ui, "Alerts & recovery");
            ui.checkbox(
                &mut timer.alerts,
                "Play an alert when focus or break reaches zero",
            );
            widgets::select(
                ui,
                "sound",
                "Alert sound",
                &mut prefs.alert_sound,
                AlertSound::ALL,
                |v| v.label().into(),
            );
            if ui.button("Preview sound").clicked() {
                play_alert(prefs.alert_sound);
            }
            widgets::select(
                ui,
                "at-zero",
                "At the end of a focus countdown",
                &mut prefs.at_zero,
                AtZero::ALL,
                |v| v.label().into(),
            );
            ui.add(
                egui::Slider::new(&mut prefs.checkpoint_seconds, 2..=30)
                    .suffix(" sec")
                    .text("Recovery checkpoint interval"),
            );
        });
    }

    fn targets_ui(&mut self, ui: &mut Ui) {
        let timer = &mut self.settings.timer;
        let first = &mut self.settings.preferences.week_start;
        widgets::card(ui, |ui| {
            widgets::overline(ui, "WEEKLY PLAN");
            widgets::title(ui, "Study targets");
            widgets::select(
                ui,
                "week-start",
                "Start the week on",
                first,
                &[0, 1, 2, 3, 4, 5, 6],
                |index| model::DAYS[index as usize].into(),
            );
            let mut hours = f64::from(timer.weekly_minutes) / 60.0;
            let changed = ui
                .horizontal(|ui| {
                    let label = ui.label("Weekly study target");
                    ui.add(
                        egui::DragValue::new(&mut hours)
                            .range(0.0..=168.0)
                            .speed(0.25)
                            .max_decimals(3)
                            .suffix(" hours"),
                    )
                    .labelled_by(label.id)
                    .changed()
                })
                .inner;
            let new_minutes = (hours * 60.0).round() as u16;
            if changed && new_minutes != timer.weekly_minutes {
                timer.weekly_minutes = new_minutes;
                distribute(timer, *first);
            }
            if ui.button("Distribute evenly").clicked() {
                distribute(timer, *first);
            }
            ui.label(RichText::new("Changing the weekly target divides the time across all seven days. Adjust each day before saving.").weak());
            widgets::overline(ui, "DAILY TARGETS");
            for offset in 0..7 {
                let day = (usize::from(*first) + offset) % 7;
                widgets::minutes(ui, model::DAYS[day], &mut timer.day_minutes[day], 0..=1440);
            }
            let total: u32 = timer
                .day_minutes
                .iter()
                .map(|&minutes| u32::from(minutes))
                .sum();
            ui.label(
                RichText::new(format!(
                    "Daily targets add up to {}. Weekly target is {}.",
                    model::duration(f64::from(total) * 60.0),
                    model::duration(f64::from(timer.weekly_minutes) * 60.0)
                ))
                .weak(),
            );
        });
    }

    fn data_ui(&mut self, ui: &mut Ui) {
        widgets::card(ui, |ui| {
            widgets::overline(ui, "OFFLINE STORAGE");
            widgets::title(ui, "Backup & export");
            ui.label("A database export includes pillars, tasks, study history, daily interests, preferences, and any focus checkpoint. Linked files stay in their original folders.");
            ui.horizontal_wrapped(|ui| {
                if widgets::primary(ui, "Export database").clicked() {
                    self.file(FileAction::ExportDatabase, ui.ctx());
                }
                if ui.button("Import database").clicked() {
                    self.file(FileAction::ImportDatabase, ui.ctx());
                }
            });
            ui.separator();
            ui.label("JSON backups and CSV history");
            ui.horizontal_wrapped(|ui| {
                if ui.button("Create full backup").clicked() {
                    self.file(FileAction::Backup, ui.ctx());
                }
                if ui.button("Restore backup").clicked() {
                    self.file(FileAction::Restore, ui.ctx());
                }
                if ui.button("Export history CSV").clicked() {
                    self.file(FileAction::Export, ui.ctx());
                }
            });
        });
    }
}

fn distribute(timer: &mut Settings, first: u8) {
    for offset in 0..7 {
        let index = (usize::from(first) + offset) % 7;
        timer.day_minutes[index] =
            timer.weekly_minutes / 7 + u16::from(offset < usize::from(timer.weekly_minutes % 7));
    }
}
