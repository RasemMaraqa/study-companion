//! Shared Focus presentation and workflow. Every control acts on StudyApp's clock.
use crate::{
    app::{Screen, StudyApp},
    editors::Dialog,
    icons::{self, Icon},
    locale,
    model::{self, FocusMode, Id, StudyBreak},
    study::{self, FocusPreferences, Phase},
    timer::BreakClock,
    widgets,
};
use chrono::NaiveDate;
use eframe::egui::{self, Color32, FontId, Key, Modifiers, Rect, Ui, vec2};
use std::{collections::HashMap, sync::mpsc};

#[derive(Default)]
pub struct Experience {
    pub background_failed: String,
    pub immersive_sent: bool,
    pub expanded: std::collections::HashSet<Id>,
    pub completion: Option<Id>,
    pub notes_open: bool,
    pub notes_id: Option<Id>,
    pub notes: Vec<String>,
    pub notes_dirty: Option<std::time::Instant>,
    pub note: String,
    pub reflection: String,
    pub appearance_open: bool,
    pub all_deadlines: bool,
    pub daily: Option<(NaiveDate, HashMap<Id, f64>)>,
    pub timeline_sessions: Vec<model::Session>,
    pub background: Option<(String, egui::TextureHandle)>,
    pub background_job: Option<mpsc::Receiver<Option<String>>>,
}

pub fn clock_face(
    ui: &mut Ui,
    caption: &str,
    detail: &str,
    seconds: f64,
    progress: Option<(f64, f64)>,
    resting: bool,
) {
    let config = ui
        .ctx()
        .data(|d| d.get_temp::<FocusPreferences>(egui::Id::new("focus-appearance")))
        .unwrap_or_default();
    let colors = widgets::colors(ui);
    let accent = if resting {
        widgets::rgb(colors.rest.accent)
    } else {
        ui.ctx()
            .data(|d| d.get_temp::<Color32>(egui::Id::new("focus-accent")))
            .unwrap_or(widgets::accent(ui))
    };
    let width = ui.available_width();
    let size = width.min(430.0).max(120.0);
    let ring = config.appearance == 0 || config.appearance == 2;
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            vec2(size, if ring { size } else { size * 0.68 }),
            egui::Sense::hover(),
        );
        let center = rect.center();
        let radius = size * 0.44;
        if ring {
            let stroke = (size * 0.032).clamp(5.0, 13.0);
            ui.painter().circle_stroke(
                center,
                radius,
                egui::Stroke::new(stroke, widgets::rgb(colors.border)),
            );
            if config.appearance == 2 {
                for i in 0..60 {
                    let angle =
                        i as f32 / 60.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let direction = vec2(angle.cos(), angle.sin());
                    let active = progress.is_some_and(|(elapsed, target)| {
                        target > 0.0 && i as f64 / 60.0 < elapsed / target
                    });
                    ui.painter().line_segment(
                        [
                            center + direction * (radius - 6.0),
                            center + direction * (radius + 3.0),
                        ],
                        egui::Stroke::new(
                            2.0_f32,
                            if active {
                                accent
                            } else {
                                widgets::rgb(colors.border)
                            },
                        ),
                    );
                }
            } else if let Some((elapsed, target)) = progress.filter(|(_, target)| *target > 0.0) {
                let share = (elapsed / target).clamp(0.0, 1.0) as f32;
                let points: Vec<_> = (0..=120)
                    .map(|i| {
                        let a = -std::f32::consts::FRAC_PI_2
                            + share * std::f32::consts::TAU * i as f32 / 120.0;
                        center + vec2(a.cos(), a.sin()) * radius
                    })
                    .collect();
                if share > 0.0 {
                    ui.painter()
                        .add(egui::Shape::line(points, egui::Stroke::new(stroke, accent)));
                }
            }
        }
        let text = if config.hide_digits || config.appearance == 3 {
            locale::text(if resting { "Rest" } else { "Focus" })
        } else {
            super::focus::timer_digits(seconds, progress.map(|(_, target)| target))
        };
        let font_size = (size / (text.len() as f32 * 0.68)).clamp(24.0, 88.0);
        let text_color = ui.visuals().text_color();
        let title = ui.painter().layout(
            locale::user_text(caption),
            FontId::proportional((size * 0.052).clamp(14.0, 21.0)),
            text_color,
            size * 0.74,
        );
        ui.painter().galley(
            center - vec2(title.size().x / 2.0, size * 0.22),
            title,
            text_color,
        );
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            text,
            FontId::monospace(font_size),
            text_color,
        );
        let detail = ui.painter().layout(
            locale::text(detail),
            FontId::proportional(14.0),
            text_color,
            size * 0.76,
        );
        ui.painter().galley(
            center + vec2(-detail.size().x / 2.0, size * 0.18),
            detail,
            text_color,
        );
    });
}

impl StudyApp {
    pub fn toggle_floating_timer(&mut self) {
        self.floating_timer = !self.floating_timer;
        if !self.floating_timer {
            let position = self.floating_timer_position.map(|p| [p.x, p.y]);
            self.commit(|d| d.preferences.focus.floating_position = position);
        }
    }
    pub fn flush_notes(&mut self) -> bool {
        let Some(id) = self.experience.notes_id else {
            return true;
        };
        if !self.experience.notes_open {
            return true;
        }
        let mut notes = self.experience.notes.clone();
        if !self.experience.note.trim().is_empty() {
            notes.push(self.experience.note.clone());
        }
        if self
            .data
            .workspace
            .journal
            .get(&id)
            .is_some_and(|j| j.notes == notes)
        {
            return true;
        }
        self.commit(|d| d.workspace.journal.entry(id).or_default().notes = notes)
    }
    pub fn toggle_rest_pause(&mut self) {
        let Some(rest) = &self.rest else {
            return;
        };
        if rest.remaining() <= 0.0 {
            return;
        }
        if rest.running() {
            let paused = study::PausedBreak {
                entry: rest.entry.clone(),
                remaining: rest.remaining(),
                total: rest.total(),
            };
            let id = rest.entry.id;
            let end = model::now().min(rest.entry.end);
            if self.commit(|d| {
                d.workspace.paused_break = Some(paused.clone());
                if let Some(e) = d.breaks.iter_mut().find(|e| e.id == id) {
                    e.end = end.max(e.start + chrono::Duration::microseconds(1));
                }
            }) {
                self.rest = Some(BreakClock::paused(
                    paused.entry,
                    paused.remaining,
                    paused.total,
                ));
            }
        } else {
            let start = model::now();
            let entry = StudyBreak {
                id: Id::new_v4(),
                start,
                end: start + chrono::Duration::milliseconds((rest.remaining() * 1000.0) as i64),
            };
            if self.commit(|d| {
                d.workspace.paused_break = None;
                d.breaks.push(entry.clone());
            }) {
                self.rest = Some(BreakClock::new(entry));
            }
        }
    }
    pub fn focus_available(&self) -> bool {
        self.clock.is_some()
            || self.rest.is_some()
            || self.data.pending.is_some()
            || self.data.workspace.cycle.is_some()
    }

    pub fn active_accent(&self, ui: &Ui) -> Color32 {
        if self.rest.is_some() {
            return widgets::rgb(widgets::colors(ui).rest.accent);
        }
        self.clock
            .as_ref()
            .map(|c| c.pending.session.pillar_id)
            .or(self.focus.pillar)
            .and_then(|id| self.data.pillar(id))
            .map(widgets::pillar_color)
            .unwrap_or(widgets::accent(ui))
    }

    pub fn focus_drawer(&mut self, ctx: &egui::Context) {
        if self.screen == Screen::Focus
            || self.focus_only
            || self.calendar.expanded
            || !self.focus_available()
            || !self.data.preferences.focus.drawer_visible
            || ctx.content_rect().width() < 1120.0
        {
            return;
        }
        let preferred = self.data.preferences.focus.drawer_width.clamp(290.0, 480.0);
        let panel = if locale::rtl() {
            egui::SidePanel::left("focus-drawer")
        } else {
            egui::SidePanel::right("focus-drawer")
        };
        let result = panel
            .resizable(true)
            .default_width(preferred)
            .width_range(290.0..=480.0)
            .show(ctx, |ui| {
                ui.add_enabled_ui(self.dialog.is_none(), |ui| {
                    locale::row(ui, true, |ui| {
                        widgets::title(ui, "Focus");
                        if icons::only(ui, Icon::Open, "Open Focus").clicked() {
                            self.go(Screen::Focus);
                        }
                        if icons::only(ui, Icon::Close, "Collapse Focus drawer").clicked() {
                            self.commit(|d| d.preferences.focus.drawer_visible = false);
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("focus-drawer-scroll")
                        .show(ui, |ui| {
                            if self.clock.is_some() || self.rest.is_some() {
                                self.session_environment(ui, true);
                            } else if let Some(pending) = self.data.pending.clone() {
                                self.recovery_ui(ui, pending);
                            } else {
                                self.cycle_transition_ui(ui);
                            }
                        });
                });
            });
        let width = result.response.rect.width();
        if ctx.input(|i| i.pointer.any_released()) && (width - preferred).abs() > 1.0 {
            self.commit(|d| d.preferences.focus.drawer_width = width.clamp(290.0, 480.0));
        }
    }

    pub fn mini_timer(&mut self, ui: &mut Ui) {
        if self.screen == Screen::Focus || !self.focus_available() {
            return;
        }
        ui.vertical(|ui| {
            widgets::card(ui, |ui| {
                if let Some(clock) = &self.clock {
                    let reading = clock.reading();
                    ui.label(
                        locale::rich(if reading.running {
                            "Active session"
                        } else {
                            "Session paused"
                        })
                        .small()
                        .color(self.active_accent(ui)),
                    );
                    ui.add(
                        egui::Label::new(locale::user_text(
                            self.data.pillar_name(clock.pending.session.pillar_id),
                        ))
                        .truncate(),
                    );
                    let text = if self.data.preferences.focus.hide_digits {
                        locale::text("Focus")
                    } else {
                        super::focus::timer_digits(reading.displayed_seconds(), reading.target)
                    };
                    ui.label(egui::RichText::new(text).monospace().size(26.0));
                } else if let Some(rest) = &self.rest {
                    ui.label(locale::text("Break"));
                    ui.label(
                        egui::RichText::new(model::clock(rest.remaining().ceil()))
                            .monospace()
                            .size(26.0),
                    );
                } else if let Some(cycle) = &self.data.workspace.cycle {
                    ui.label(locale::text("Pomodoro"));
                    ui.label(
                        locale::rich(if cycle.phase == Phase::Complete {
                            "Cycle complete"
                        } else {
                            "Ready for next phase"
                        })
                        .small(),
                    );
                } else {
                    ui.label(locale::text("Session ready to recover"));
                }
                locale::row(ui, true, |ui| {
                    if self.clock.is_some() || self.rest.is_some() {
                        let running = self
                            .clock
                            .as_ref()
                            .map(|c| c.running())
                            .or_else(|| self.rest.as_ref().map(|r| r.running()))
                            .unwrap_or(false);
                        if icons::only(
                            ui,
                            if running { Icon::Pause } else { Icon::Play },
                            "Pause or resume",
                        )
                        .clicked()
                        {
                            self.toggle_focus_pause();
                        }
                        if icons::only(ui, Icon::Stop, "Finish session").clicked() {
                            self.finish_active();
                        }
                    }
                    if icons::only(ui, Icon::Open, "Expand Focus drawer").clicked() {
                        if ui.ctx().content_rect().width() < 1120.0 {
                            self.go(Screen::Focus);
                        } else {
                            self.commit(|d| d.preferences.focus.drawer_visible = true);
                        }
                    }
                    if icons::only(ui, Icon::Float, "Floating timer").clicked() {
                        self.toggle_floating_timer();
                    }
                });
            });
        });
    }

    pub fn session_environment(&mut self, ui: &mut Ui, drawer: bool) {
        let (caption, detail, seconds, progress, intention, task, resting, running) =
            if let Some(c) = &self.clock {
                let r = c.reading();
                (
                    self.data
                        .pillar_name(c.pending.session.pillar_id)
                        .to_owned(),
                    if !r.running {
                        "Paused"
                    } else if r.reached() {
                        "Time's up"
                    } else if r.target.is_some() {
                        "Remaining"
                    } else {
                        "Time studied"
                    },
                    r.displayed_seconds(),
                    r.target.map(|t| (r.elapsed, t)),
                    c.pending.session.intention.clone(),
                    self.data.task_name(&c.pending.session).to_owned(),
                    false,
                    r.running,
                )
            } else if let Some(rest) = &self.rest {
                let remaining = rest.remaining();
                let total = rest.total();
                (
                    locale::text("Break"),
                    if remaining <= 0.0 {
                        "Break complete. Return when you're ready."
                    } else if !rest.running() {
                        "Paused"
                    } else {
                        "Rest time"
                    },
                    remaining.ceil(),
                    Some((total - remaining, total)),
                    String::new(),
                    String::new(),
                    true,
                    rest.running(),
                )
            } else {
                return;
            };
        self.load_background(ui.ctx());
        let accent = self.active_accent(ui);
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("focus-accent"), accent));
        let config = self.data.preferences.focus.clone();
        let surface = widgets::colors(ui).surface;
        egui::Frame::new()
            .fill(widgets::rgb(surface))
            .corner_radius(widgets::FEATURE_RADIUS)
            .inner_margin(egui::Margin::same(if drawer { 12 } else { 24 }))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();
                let background_rect = Rect::from_min_size(
                    rect.min,
                    vec2(rect.width(), rect.width().min(500.0) + 170.0),
                );
                if config.backdrop == 3 {
                    if let Some((_, texture)) = &self.experience.background {
                        ui.painter().image(
                            texture.id(),
                            background_rect,
                            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.painter().rect_filled(
                            background_rect,
                            0,
                            Color32::from_black_alpha((config.dim.max(0.55) * 255.0) as u8),
                        );
                        ui.visuals_mut().override_text_color = Some(Color32::WHITE);
                        let visuals = ui.visuals_mut();
                        for state in [
                            &mut visuals.widgets.inactive,
                            &mut visuals.widgets.hovered,
                            &mut visuals.widgets.active,
                        ] {
                            state.bg_fill = Color32::from_black_alpha(190);
                            state.weak_bg_fill = state.bg_fill;
                            state.fg_stroke.color = Color32::WHITE;
                        }
                    }
                } else if !resting && config.backdrop > 0 {
                    let r = background_rect.center();
                    for i in (1..=6).rev() {
                        ui.painter().circle_filled(
                            r,
                            background_rect.width() * i as f32 / 12.0,
                            accent.linear_multiply(if config.backdrop == 2 {
                                0.025
                            } else {
                                0.012
                            }),
                        );
                    }
                }
                clock_face(ui, &caption, detail, seconds, progress, resting);
                if !resting && (!task.is_empty() || !intention.is_empty()) {
                    ui.vertical_centered(|ui| {
                        if !task.is_empty() {
                            ui.label(locale::rich(&task).strong());
                        }
                        if !intention.is_empty() && intention != task {
                            ui.add(egui::Label::new(locale::user_text(&intention)).wrap());
                        }
                    });
                }
                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    locale::row(ui, true, |ui| {
                        if widgets::primary_icon(
                            ui,
                            if running { Icon::Pause } else { Icon::Play },
                            if running { "Pause" } else { "Resume" },
                        )
                        .clicked()
                        {
                            self.toggle_focus_pause();
                        }
                        if icons::action(
                            ui,
                            Icon::Stop,
                            if resting {
                                "End break"
                            } else {
                                "Finish session"
                            },
                        )
                        .clicked()
                        {
                            self.finish_active();
                        }
                        if !resting
                            && progress.is_some_and(|(e, t)| e >= t)
                            && icons::action(ui, Icon::Play, "Keep studying").clicked()
                        {
                            if let Some(c) = &mut self.clock {
                                c.pending.continuing = true;
                                c.resume();
                            }
                            self.checkpoint();
                        }
                    });
                });
                if resting {
                    locale::row(ui, true, |ui| {
                        if icons::action(ui, Icon::Add, "Extend break by 5m").clicked() {
                            self.extend_break();
                        }
                    });
                }
            });
        if let Some(cycle) = &self.data.workspace.cycle {
            ui.label(
                locale::rich(locale::message(
                    "Pomodoro · {} of {} intervals recorded",
                    &[&cycle.completed, &config.intervals],
                ))
                .small()
                .weak(),
            );
            if icons::action(ui, Icon::Close, "End cycle").clicked() {
                self.commit(|d| d.workspace.cycle = None);
                if self.clock.is_some() {
                    self.finish_active();
                } else if self.rest.is_some() {
                    self.end_rest();
                }
            }
        }
        ui.add_space(10.0);
        locale::row(ui, true, |ui| {
            if !resting && icons::action(ui, Icon::Edit, "Notes").clicked() {
                self.open_notes();
            }
            if icons::action(
                ui,
                Icon::Timer,
                if config.hide_digits {
                    "Show timer"
                } else {
                    "Hide timer"
                },
            )
            .clicked()
            {
                self.commit(|d| d.preferences.focus.hide_digits = !d.preferences.focus.hide_digits);
            }
            if icons::action(ui, Icon::Theme, "Appearance").clicked() {
                self.experience.appearance_open = true;
            }
            if icons::only(ui, Icon::Maximize, "Immersive Focus").clicked() {
                self.go(Screen::Focus);
                self.set_immersive(ui.ctx(), true);
            }
        });
    }

    pub fn finish_active(&mut self) {
        if let Some(clock) = &self.clock {
            let mut session = clock.snapshot().session;
            session.end = session.end.max(model::now());
            self.save_session(session);
        } else if self.rest.is_some() {
            self.end_rest();
        }
    }

    pub fn start_rest(&mut self, minutes: u16) {
        if self.clock.is_some() || self.rest.is_some() || self.data.pending.is_some() {
            return;
        }
        let start = model::now();
        let entry = StudyBreak {
            id: Id::new_v4(),
            start,
            end: start + chrono::Duration::minutes(i64::from(minutes.clamp(1, 1440))),
        };
        if self.commit(|d| d.breaks.push(entry.clone())) {
            self.rest = Some(BreakClock::new(entry));
            self.experience.completion = None;
        }
    }

    pub fn end_rest(&mut self) {
        let Some(rest) = &self.rest else {
            return;
        };
        let id = rest.entry.id;
        let end = if rest.running() {
            model::now().min(rest.entry.end)
        } else {
            rest.entry.start
        };
        let paused = !rest.running();
        if self.commit(|d| {
            d.workspace.paused_break = None;
            if !paused {
                if let Some(entry) = d.breaks.iter_mut().find(|e| e.id == id) {
                    entry.end = end.max(entry.start + chrono::Duration::microseconds(1));
                }
            }
            if let Some(c) = &mut d.workspace.cycle {
                c.after_break(&d.preferences.focus);
            }
        }) {
            self.rest = None;
            self.break_selected = false;
        }
    }

    fn extend_break(&mut self) {
        let Some(rest) = &self.rest else {
            return;
        };
        if !rest.running() {
            let entry = rest.entry.clone();
            let remaining = (rest.remaining() + 300.0).min(86400.0);
            let total = (rest.total() + 300.0).min(86400.0);
            if self.commit(|d| {
                d.workspace.paused_break = Some(study::PausedBreak {
                    entry: entry.clone(),
                    remaining,
                    total,
                })
            }) {
                self.rest = Some(BreakClock::paused(entry, remaining, total));
            }
            return;
        }
        let id = rest.entry.id;
        let was_running = rest.running();
        let start = model::now();
        let mut entry = rest.entry.clone();
        entry.end = start
            + chrono::Duration::milliseconds((rest.remaining() * 1000.0) as i64)
            + chrono::Duration::minutes(5);
        entry.end = entry.end.min(entry.start + chrono::Duration::days(1));
        if self.commit(|d| {
            if let Some(e) = d.breaks.iter_mut().find(|e| e.id == id) {
                *e = entry.clone();
            }
        }) {
            let mut clock = BreakClock::new(entry);
            if !was_running {
                clock.pause();
            }
            self.rest = Some(clock);
        }
    }

    pub fn tick_pomodoro(&mut self) {
        if self.clock.as_ref().is_some_and(|c| {
            c.pending.mode == FocusMode::Pomodoro && !c.pending.continuing && c.reading().reached()
        }) {
            let session = self.clock.as_ref().unwrap().snapshot().session;
            let id = session.id;
            if self.commit(|d| {
                if !d.sessions.iter().any(|s| s.id == id) {
                    d.sessions.push(session.clone());
                }
                d.pending = None;
                if let Some(c) = &mut d.workspace.cycle {
                    c.completed = c.completed.saturating_add(1);
                    c.phase = Phase::Break;
                }
            }) {
                self.clock = None;
                if self.data.settings.alerts {
                    crate::app::play_alert(self.data.preferences.alert_sound);
                }
                if self.data.preferences.focus.auto_continue {
                    let minutes = self.cycle_break_minutes();
                    self.start_rest(minutes);
                }
            }
        }
        if self.rest.as_ref().is_some_and(|r| r.remaining() <= 0.0)
            && self.data.workspace.cycle.is_some()
        {
            self.end_rest();
            if self.data.preferences.focus.auto_continue
                && self
                    .data
                    .workspace
                    .cycle
                    .as_ref()
                    .is_some_and(|c| c.phase == Phase::Ready)
            {
                self.continue_cycle();
            }
        }
    }

    fn cycle_break_minutes(&self) -> u16 {
        let prefs = &self.data.preferences.focus;
        if self
            .data
            .workspace
            .cycle
            .as_ref()
            .is_some_and(|c| c.completed >= prefs.intervals)
        {
            prefs.long_break
        } else {
            prefs.short_break
        }
    }

    fn continue_cycle(&mut self) {
        let Some(c) = self.data.workspace.cycle.clone() else {
            return;
        };
        self.focus.pillar = Some(c.subject);
        self.focus.task = c.task;
        self.focus.intention = c.intention;
        self.focus.mode = FocusMode::Pomodoro;
        let target = self.data.preferences.focus.study_minutes;
        self.start_focus(c.subject, target);
    }

    pub fn cycle_transition_ui(&mut self, ui: &mut Ui) {
        let Some(c) = self.data.workspace.cycle.clone() else {
            return;
        };
        widgets::card(ui, |ui| {
            widgets::title(
                ui,
                if c.phase == Phase::Complete {
                    "Cycle complete"
                } else {
                    "Interval saved"
                },
            );
            ui.label(locale::rich(self.data.pillar_name(c.subject)).strong());
            ui.label(locale::text(
                "Continue when you're ready. Recorded study time has been saved.",
            ));
            if c.phase == Phase::Break {
                if widgets::primary_icon(ui, Icon::Break, "Start break").clicked() {
                    self.start_rest(self.cycle_break_minutes());
                }
                if icons::action(ui, Icon::Next, "Skip break").clicked() {
                    self.commit(|d| {
                        if let Some(c) = &mut d.workspace.cycle {
                            c.after_break(&d.preferences.focus);
                        }
                    });
                }
            } else if c.phase != Phase::Complete
                && widgets::primary_icon(ui, Icon::Play, "Next study interval").clicked()
            {
                self.continue_cycle();
            }
            if icons::action(ui, Icon::Done, "Finish cycle").clicked() {
                self.commit(|d| d.workspace.cycle = None);
            }
        });
    }

    pub fn completion_ui(&mut self, ui: &mut Ui) -> bool {
        let Some(id) = self.experience.completion else {
            return false;
        };
        let Some(session) = self.data.sessions.iter().find(|s| s.id == id).cloned() else {
            self.experience.completion = None;
            return false;
        };
        widgets::card(ui, |ui| {
            widgets::title(ui, "Session saved");
            ui.label(
                locale::rich(self.data.pillar_name(session.pillar_id))
                    .heading()
                    .size(26.0),
            );
            ui.label(
                locale::rich(model::duration(session.seconds()))
                    .size(38.0)
                    .strong(),
            );
            ui.label(locale::user_text(format!(
                "{} – {}",
                time_label(session.start, self.data.preferences.time_format),
                time_label(session.end, self.data.preferences.time_format)
            )));
            let task = self.data.task_name(&session);
            if !task.is_empty() {
                ui.label(locale::user_text(task));
            }
            if !session.intention.is_empty() && session.intention != task {
                ui.label(locale::user_text(&session.intention));
            }
            ui.collapsing(locale::text("Reflection (optional)"), |ui| {
                ui.label(locale::text(
                    "What did you work on or want to continue later?",
                ));
                ui.add(
                    egui::TextEdit::multiline(&mut self.experience.reflection)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                if icons::action(ui, Icon::Save, "Save reflection").clicked() {
                    let text = self.experience.reflection.clone();
                    self.commit(|d| d.workspace.journal.entry(id).or_default().reflection = text);
                }
            });
            if let Some(journal) = self.data.workspace.journal.get(&id) {
                for note in &journal.notes {
                    ui.label(locale::user_text(note));
                }
            }
            locale::row(ui, true, |ui| {
                if self.data.preferences.offer_break
                    && icons::action(ui, Icon::Break, "Take a break").clicked()
                {
                    self.start_rest(self.data.settings.break_minutes);
                }
                if icons::action(ui, Icon::Play, "Continue this subject").clicked() {
                    self.experience.completion = None;
                    self.focus_pillar(session.pillar_id, session.task_id);
                }
                if let Some(next) = study::next_after(&self.data, session.pillar_id)
                    && icons::action(ui, Icon::Next, "Next planned subject").clicked()
                {
                    self.experience.completion = None;
                    self.focus_plan(
                        next,
                        self.data.daily_interests[&model::today()][&next].planned_minutes,
                    );
                }
                if icons::action(ui, Icon::Calendar, "Return to Today").clicked() {
                    self.experience.completion = None;
                    self.go(Screen::Dashboard);
                }
            });
            if icons::action(ui, Icon::Edit, "Review notes").clicked() {
                self.open_notes_for(id);
            }
        });
        true
    }

    pub fn open_notes(&mut self) {
        if let Some(id) = self.clock.as_ref().map(|c| c.pending.session.id).or(self
            .data
            .pending
            .as_ref()
            .map(|p| p.session.id))
        {
            self.open_notes_for(id);
        }
    }
    fn open_notes_for(&mut self, id: Id) {
        self.experience.notes_id = Some(id);
        self.experience.notes = self
            .data
            .workspace
            .journal
            .get(&id)
            .map(|j| j.notes.clone())
            .unwrap_or_default();
        self.experience.notes_open = true;
    }

    pub fn focus_overlays(&mut self, ctx: &egui::Context) {
        if self.experience.notes_open {
            let mut open = true;
            let mut save = false;
            let mut dirty = false;
            let mut remove = None;
            let mut convert = None;
            egui::Window::new(locale::text("Distraction notes"))
                .id(egui::Id::new("distraction-notes"))
                .open(&mut open)
                .default_width(430.0)
                .show(ctx, |ui| {
                    ui.label(locale::text("Capture a thought, then return to studying."));
                    ui.add(
                        egui::TextEdit::multiline(&mut self.experience.note)
                            .hint_text(locale::text("A thought for later…"))
                            .desired_width(f32::INFINITY)
                            .desired_rows(2),
                    );
                    if icons::action(ui, Icon::Add, "Capture note").clicked()
                        && !self.experience.note.trim().is_empty()
                    {
                        self.experience
                            .notes
                            .push(std::mem::take(&mut self.experience.note));
                        save = true;
                    }
                    for (i, note) in self.experience.notes.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            if ui
                                .add(
                                    egui::TextEdit::multiline(note)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(2),
                                )
                                .changed()
                            {
                                dirty = true;
                            }
                            locale::row(ui, true, |ui| {
                                if icons::action(ui, Icon::Plan, "Make task").clicked() {
                                    convert = Some(note.clone());
                                    save = true;
                                }
                                if icons::only(ui, Icon::Delete, "Delete note").clicked() {
                                    remove = Some(i);
                                    save = true;
                                }
                            });
                        });
                    }
                    if icons::action(ui, Icon::Save, "Save notes").clicked() {
                        save = true;
                    }
                });
            if let Some(i) = remove {
                self.experience.notes.remove(i);
            }
            if dirty {
                self.experience.notes_dirty = Some(std::time::Instant::now());
            }
            if let Some(changed) = self.experience.notes_dirty {
                if changed.elapsed() >= std::time::Duration::from_millis(800) {
                    save = true;
                    self.experience.notes_dirty = None;
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(800));
                }
            }

            if (save || !open)
                && let Some(id) = self.experience.notes_id
            {
                if !open && !self.experience.note.trim().is_empty() {
                    self.experience
                        .notes
                        .push(std::mem::take(&mut self.experience.note));
                }
                let notes = self.experience.notes.clone();
                if !self.commit(|d| d.workspace.journal.entry(id).or_default().notes = notes) {
                    open = true;
                }
            }
            self.experience.notes_open = open;
            if let Some(title) = convert {
                let subject = self
                    .clock
                    .as_ref()
                    .map(|c| c.pending.session.pillar_id)
                    .or_else(|| {
                        self.experience.notes_id.and_then(|id| {
                            self.data
                                .sessions
                                .iter()
                                .find(|s| s.id == id)
                                .map(|s| s.pillar_id)
                        })
                    });
                if let Some(id) = subject {
                    let mut dialog = Dialog::task(id, None);
                    if let Dialog::Task { draft, .. } = &mut dialog {
                        draft.title = title;
                    }
                    self.dialog = Some(dialog);
                }
            }
        }
        if self.experience.appearance_open {
            let mut open = true;
            egui::Window::new(locale::text("Focus appearance"))
                .open(&mut open)
                .default_width(430.0)
                .show(ctx, |ui| {
                    self.focus_preferences_ui(ui);
                });
            self.experience.appearance_open = open;
        }
    }

    pub fn focus_preferences_ui(&mut self, ui: &mut Ui) {
        let mut prefs = self.data.preferences.focus.clone();
        let old = prefs.clone();
        widgets::select(
            ui,
            "timer-appearance",
            "Timer appearance",
            &mut prefs.appearance,
            &[0, 1, 2, 3],
            |v| {
                locale::text(
                    ["Progress ring", "Digital timer", "Radial dial", "Timeless"][v as usize],
                )
            },
        );
        widgets::select(
            ui,
            "focus-backdrop",
            "Background",
            &mut prefs.backdrop,
            &[0, 1, 2, 3],
            |v| {
                locale::text(
                    ["Neutral", "Subject glow", "Ambient glow", "Custom image"][v as usize],
                )
            },
        );
        if prefs.backdrop == 3 {
            if icons::action(ui, Icon::Folder, "Choose PNG background").clicked()
                && self.experience.background_job.is_none()
            {
                let (send, receive) = mpsc::channel();
                self.experience.background_job = Some(receive);
                std::thread::spawn(move || {
                    let path = rfd::FileDialog::new()
                        .add_filter("PNG image", &["png"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().into_owned());
                    let _ = send.send(path);
                });
            }
            ui.add(
                egui::Slider::new(&mut prefs.dim, 0.25..=0.9)
                    .text(locale::text("Background dimming")),
            );
        }
        widgets::checkbox(ui, &mut prefs.hide_digits, "Hide timer digits");
        ui.collapsing(locale::text("Pomodoro"), |ui| {
            widgets::minutes(ui, "Study interval", &mut prefs.study_minutes, 1..=180);
            widgets::minutes(ui, "Short break", &mut prefs.short_break, 1..=60);
            widgets::minutes(ui, "Long break", &mut prefs.long_break, 1..=120);
            ui.add(
                egui::Slider::new(&mut prefs.intervals, 1..=12)
                    .text(locale::text("Study intervals per cycle")),
            );
            widgets::checkbox(
                ui,
                &mut prefs.auto_continue,
                "Automatically continue to the next phase",
            );
            widgets::checkbox(ui, &mut prefs.repeat, "Repeat cycles");
        });
        ui.collapsing(locale::text("Floating timer"), |ui| {
            widgets::select(
                ui,
                "floating-style",
                "Presentation",
                &mut prefs.floating_style,
                &[0, 1, 2],
                |v| locale::text(["Minimal", "Compact", "Expanded"][v as usize]),
            );
            ui.add(
                egui::Slider::new(&mut prefs.floating_opacity, 0.35..=1.0)
                    .text(locale::text("Opacity")),
            );
            widgets::checkbox(ui, &mut prefs.always_on_top, "Always on top");
        });
        ui.collapsing(locale::text("Keyboard shortcuts"), |ui| {
            for (i, (normal, alternative)) in [
                ("Space: pause/resume", "Ctrl+Space: pause/resume"),
                ("Ctrl+Enter: finish/start", "Ctrl+Shift+Enter: finish/start"),
                ("F11: immersive Focus", "Ctrl+F11: immersive Focus"),
                ("H: hide timer", "Ctrl+H: hide timer"),
                ("N: distraction notes", "Ctrl+N: distraction notes"),
                ("Ctrl+Shift+F: floating timer", "Ctrl+Alt+F: floating timer"),
            ]
            .iter()
            .enumerate()
            {
                ui.push_id(i, |ui| {
                    let action = [
                        "Pause or resume",
                        "Finish session",
                        "Immersive Focus",
                        "Hide timer",
                        "Notes",
                        "Floating timer",
                    ][i];
                    widgets::select(
                        ui,
                        "shortcut",
                        action,
                        &mut prefs.shortcuts[i],
                        &[false, true],
                        |alternative_key| {
                            locale::text(if alternative_key { alternative } else { normal })
                        },
                    );
                });
            }
            ui.label(
                locale::rich("Shortcuts are disabled while typing or editing.")
                    .small()
                    .weak(),
            );
        });
        widgets::checkbox(
            ui,
            &mut prefs.return_to_today,
            "Return to Today after saving a session",
        );
        if let Some(receiver) = &self.experience.background_job
            && let Ok(path) = receiver.try_recv()
        {
            if let Some(path) = path {
                prefs.background = path;
            }
            self.experience.background_job = None;
        }
        if prefs != old {
            if self.commit(|d| d.preferences.focus = prefs.clone()) {
                self.settings.preferences.focus = prefs;
            }
        }
    }

    fn load_background(&mut self, ctx: &egui::Context) {
        let path = &self.data.preferences.focus.background;
        if path.is_empty()
            || self.experience.background_failed == *path
            || self
                .experience
                .background
                .as_ref()
                .is_some_and(|(loaded, _)| loaded == path)
        {
            return;
        }
        let texture = std::fs::read(path)
            .ok()
            .filter(|bytes| bytes.len() <= 16 * 1024 * 1024)
            .and_then(|bytes| eframe::icon_data::from_png_bytes(&bytes).ok())
            .filter(|img| img.width <= 8192 && img.height <= 8192)
            .map(|image| {
                ctx.load_texture(
                    "focus-background",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [image.width as usize, image.height as usize],
                        &image.rgba,
                    ),
                    egui::TextureOptions::LINEAR,
                )
            });
        if let Some(texture) = texture {
            self.experience.background = Some((path.clone(), texture));
            self.experience.background_failed.clear();
        } else {
            self.experience.background_failed = path.clone();
            self.experience.background = None;
        }
    }

    pub fn set_immersive(&mut self, ctx: &egui::Context, value: bool) {
        self.focus_only = value;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(value));
    }

    pub fn focus_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input()
            || self.dialog.is_some()
            || self.experience.notes_open
            || self.experience.appearance_open
            || self.in_welcome_tour()
        {
            return;
        }
        let prefs = &self.data.preferences.focus;
        let keys = [
            (Key::Space, Modifiers::NONE, Modifiers::CTRL),
            (
                Key::Enter,
                Modifiers::CTRL,
                Modifiers::CTRL | Modifiers::SHIFT,
            ),
            (Key::F11, Modifiers::NONE, Modifiers::CTRL),
            (Key::H, Modifiers::NONE, Modifiers::CTRL),
            (Key::N, Modifiers::NONE, Modifiers::CTRL),
            (
                Key::F,
                Modifiers::CTRL | Modifiers::SHIFT,
                Modifiers::CTRL | Modifiers::ALT,
            ),
        ];
        let mut pressed = [false; 6];
        for (i, (key, normal, alternative)) in keys.into_iter().enumerate() {
            if i == 2 && self.screen != Screen::Focus {
                continue;
            }
            pressed[i] = ctx.input_mut(|input| {
                input.consume_key(
                    if prefs.shortcuts[i] {
                        alternative
                    } else {
                        normal
                    },
                    key,
                )
            });
        }
        if pressed[0] {
            if self.clock.is_some() || self.rest.is_some() {
                self.toggle_focus_pause();
            } else if self.screen == Screen::Focus {
                self.start_configured();
            }
        }
        if pressed[1] {
            if self.clock.is_some() || self.rest.is_some() {
                self.finish_active();
            } else if self.screen == Screen::Focus {
                self.start_configured();
            }
        }
        if pressed[2] && self.screen == Screen::Focus {
            self.set_immersive(ctx, !self.focus_only);
        }
        if pressed[3] && self.focus_available() {
            self.commit(|d| d.preferences.focus.hide_digits = !d.preferences.focus.hide_digits);
        }
        if pressed[4] {
            self.open_notes();
        }
        if pressed[5] {
            self.toggle_floating_timer();
        }
        if self.focus_only && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.set_immersive(ctx, false);
        }
    }

    pub fn start_configured(&mut self) {
        if self.focus_available() {
            return;
        }
        if let Some(id) = self.focus.pillar {
            let target = match self.focus.mode {
                FocusMode::Stopwatch => 0,
                FocusMode::Countdown => self.focus.minutes,
                FocusMode::DailyTarget => self.data.daily_remaining(),
                FocusMode::Pomodoro => self.data.preferences.focus.study_minutes,
            };
            if self.focus.mode == FocusMode::Stopwatch || target > 0 {
                self.start_focus(id, target);
            }
        }
    }
}

pub fn time_label(time: model::Timestamp, format: model::TimeFormat) -> String {
    model::time_label(time, format)
}

pub fn subject_badge(ui: &mut Ui, pillar: &model::Pillar) {
    let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
    let color = widgets::pillar_color(pillar);
    ui.painter()
        .rect_filled(rect, 7, color.linear_multiply(0.2));
    Icon::Book.paint(ui, rect.center(), 18.0, color);
}

pub fn subject_card(
    ui: &mut Ui,
    pillar: &model::Pillar,
    label: String,
    selected: bool,
) -> egui::Response {
    let id = ui.id().with(("subject-icon", pillar.id));
    let slot = egui::Atom::custom(id, vec2(30.0, 38.0));
    let text = locale::rich(label);
    let button = if locale::rtl() {
        egui::Button::new((text, slot))
    } else {
        egui::Button::new((slot, text))
    };
    let result = button
        .selected(selected)
        .min_size(vec2(ui.available_width(), 68.0))
        .wrap()
        .atom_ui(ui);
    if let Some(rect) = result.rect(id) {
        let color = widgets::pillar_color(pillar);
        ui.painter()
            .rect_filled(rect.shrink(2.0), 6, color.linear_multiply(0.2));
        Icon::Book.paint(ui, rect.center(), 20.0, color);
    }
    result.response
}
