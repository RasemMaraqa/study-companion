use crate::locale;

use eframe::egui::{self, Ui};

use crate::{
    app::{FileAction, StudyApp, play_alert},
    icons::{self, Icon},
    model::{
        self, AlertSound, AtZero, Data, Density, FocusMode, HomePage, Language, Palette,
        Preferences, Settings, Theme, TimeFormat,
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
    sound_preview_failed: bool,
}

impl From<&Data> for SettingsDraft {
    fn from(data: &Data) -> Self {
        let mut preferences = data.preferences.clone();
        if preferences.home_page == HomePage::Workspace {
            preferences.home_page = HomePage::Roadmap;
        }
        Self {
            timer: data.settings.clone(),
            preferences,
            section: Section::Appearance,
            sound_preview_failed: false,
        }
    }
}

impl StudyApp {
    pub fn settings_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "Settings",
            "Customize how you study and manage your data.",
        );
        locale::row(ui, true, |ui| {
            for (section, icon, label) in [
                (Section::Appearance, Icon::Theme, "Appearance"),
                (Section::Focus, Icon::Timer, "Focus & alerts"),
                (Section::Targets, Icon::Target, "Study targets"),
                (Section::Data, Icon::Download, "Backup & export"),
            ] {
                if icons::tab(ui, icon, label, self.settings.section == section).clicked() {
                    self.settings.section = section;
                }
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
            locale::row(ui, true, |ui| {
                if widgets::primary_icon(ui, Icon::Save, "Save settings").clicked() {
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
                if icons::action(ui, Icon::Undo, "Revert unsaved changes").clicked() {
                    self.settings = SettingsDraft::from(&self.data);
                    self.settings.section = section;
                }
            });
        }
    }

    fn appearance_ui(&mut self, ui: &mut Ui) {
        let prefs = &mut self.settings.preferences;
        widgets::card(ui, |ui| {
            widgets::title(ui, "Appearance");
            widgets::select(
                ui,
                "language",
                "Language / اللغة",
                &mut prefs.language,
                Language::ALL,
                |language| language.label().into(),
            );
            ui.add_space(7.0);
            ui.label(locale::rich("Color theme").strong());
            locale::row(ui, true, |ui| {
                for &palette in Palette::ALL {
                    let selected = prefs.palette == palette;
                    let colors = palette.colors();
                    let accent = widgets::rgb(colors.accent);
                    let tile = egui::Button::new(
                        locale::rich(palette.label())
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
                        locale::message("{} color theme selected", &[&(palette.label())])
                    } else {
                        locale::message("{} color theme", &[&(palette.label())])
                    });
                    ui.painter().circle_filled(
                        egui::pos2(response.rect.left() + 12.0, response.rect.center().y),
                        3.0,
                        accent,
                    );
                    if selected {
                        let x = response.rect.right() - 13.0;
                        let y = response.rect.center().y;
                        Icon::Done.paint(ui, egui::pos2(x, y), 14.0, accent);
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
                    .text(locale::text("Interface size")),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = ui.label(locale::rich("Accent color").strong());
                ui.color_edit_button_srgb(&mut prefs.accent)
                    .labelled_by(label.id);
                if icons::action(ui, Icon::Undo, "Reset to theme accent").clicked() {
                    prefs.accent = prefs.palette.colors().accent;
                }
            });
        });
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            widgets::title(ui, "Navigation & time");
            ui.columns(2, |cols| {
                let home_pages: Vec<_> = HomePage::ALL
                    .iter()
                    .copied()
                    .filter(|page| *page != HomePage::Workspace)
                    .collect();
                widgets::select(
                    &mut cols[0],
                    "home",
                    "Startup page",
                    &mut prefs.home_page,
                    &home_pages,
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
                locale::rich(
                    "Keyboard shortcuts · Ctrl+1–5 opens a sidebar page. Ctrl+F opens Focus.",
                )
                .small()
                .weak(),
            );
        });
        egui::CollapsingHeader::new(locale::text("Icon credits")).show(ui, |ui| {
            ui.hyperlink_to("Lucide icon library", "https://lucide.dev/");
            ui.label(locale::rich(icons::LICENSE).small());
        });
    }

    fn timer_settings_ui(&mut self, ui: &mut Ui) {
        let prefs = &mut self.settings.preferences;
        let timer = &mut self.settings.timer;
        widgets::card(ui, |ui| {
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
            widgets::checkbox(
                ui,
                &mut prefs.offer_break,
                "Offer a break after each saved session",
            );
            ui.label(locale::rich("Quick countdown presets").strong());
            locale::row(ui, true, |ui| {
                for (i, preset) in prefs.presets.iter_mut().enumerate() {
                    widgets::minutes(
                        ui,
                        &locale::message("Preset {}", &[&(i + 1)]),
                        preset,
                        1..=1440,
                    );
                }
            });
        });
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            widgets::title(ui, "Study plan presets");
            ui.label(locale::text(
                "These times are shown when you set a duration for a subject in your study plan.",
            ));
            locale::row(ui, true, |ui| {
                for (index, preset) in prefs.plan_presets.iter_mut().enumerate() {
                    widgets::minutes(
                        ui,
                        &locale::message("Preset {}", &[&(index + 1)]),
                        preset,
                        1..=1440,
                    );
                }
            });
        });
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            widgets::title(ui, "Alerts & recovery");
            widgets::checkbox(
                ui,
                &mut timer.alerts,
                "Play an alert when focus or break reaches zero",
            );
            let previous_sound = prefs.alert_sound;
            widgets::select(
                ui,
                "sound",
                "Timer sound",
                &mut prefs.alert_sound,
                AlertSound::ALL,
                |v| v.label().into(),
            );
            if prefs.alert_sound != previous_sound {
                self.settings.sound_preview_failed = false;
            }
            if icons::action(ui, Icon::Sound, "Preview sound").clicked() {
                self.settings.sound_preview_failed = !play_alert(prefs.alert_sound);
            }
            if self.settings.sound_preview_failed {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    locale::text(
                        "Couldn’t play the preview. Check your audio output and try again.",
                    ),
                );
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
                    .suffix(locale::text(" sec"))
                    .text(locale::text("Recovery checkpoint interval")),
            );
        });
    }

    fn targets_ui(&mut self, ui: &mut Ui) {
        let timer = &mut self.settings.timer;
        let first = &mut self.settings.preferences.week_start;
        widgets::card(ui, |ui| {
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
                    let label = ui.label(locale::text("Weekly study target"));
                    ui.add(
                        egui::DragValue::new(&mut hours)
                            .range(0.0..=168.0)
                            .speed(0.25)
                            .max_decimals(3)
                            .suffix(locale::text(" hours")),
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
            if icons::action(ui, Icon::Target, "Distribute evenly").clicked() {
                distribute(timer, *first);
            }
            ui.label(locale::rich("Changing the weekly target divides the time across all seven days. Adjust each day before saving.").weak());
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
                locale::rich(locale::message(
                    "Daily targets add up to {}. Weekly target is {}.",
                    &[
                        &(model::duration(f64::from(total) * 60.0)),
                        &(model::duration(f64::from(timer.weekly_minutes) * 60.0)),
                    ],
                ))
                .weak(),
            );
        });
    }

    fn data_ui(&mut self, ui: &mut Ui) {
        widgets::card(ui, |ui| {
            widgets::title(ui, "Backup & export");
            ui.label(locale::text("A database export includes subjects, tasks, study history, breaks, study plans, preferences, and any focus checkpoint. Linked files stay in their original folders."));
            locale::row(ui, true, |ui| {
                if widgets::primary_icon(ui, Icon::Download, "Export database").clicked() {
                    self.file(FileAction::ExportDatabase, ui.ctx());
                }
                if icons::action(ui, Icon::Upload, "Import database").clicked() {
                    self.file(FileAction::ImportDatabase, ui.ctx());
                }
            });
            ui.separator();
            ui.label(locale::text("JSON backups and CSV history"));
            locale::row(ui, true, |ui| {
                if icons::action(ui, Icon::Download, "Create full backup").clicked() {
                    self.file(FileAction::Backup, ui.ctx());
                }
                if icons::action(ui, Icon::Restore, "Restore backup").clicked() {
                    self.file(FileAction::Restore, ui.ctx());
                }
                if icons::action(ui, Icon::Download, "Export history CSV").clicked() {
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
