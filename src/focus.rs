use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Frame, Margin, RichText, Ui};
use uuid::Uuid;

use crate::{
    app::{Screen, StudyApp, play_alert},
    editors::{Confirmation, Dialog},
    model::{self, AtZero, Data, FocusMode, Id, Palette, Pending, Session, TaskStatus},
    timer::BreakClock,
    widgets::{self, FEATURE_RADIUS},
};

pub struct FocusDraft {
    pub pillar: Option<Id>,
    pub task: Option<Id>,
    query: String,
    pub intention: String,
    pub mode: FocusMode,
    pub minutes: u16,
}

impl FocusDraft {
    pub fn new(data: &Data) -> Self {
        Self {
            pillar: None,
            task: None,
            query: String::new(),
            intention: String::new(),
            mode: data.preferences.focus_mode,
            minutes: data.settings.focus_minutes,
        }
    }
}

impl StudyApp {
    pub fn focus_pillar(&mut self, pillar: Id, task: Option<Id>) {
        self.focus.pillar = Some(pillar);
        self.focus.task = task;
        self.focus.query.clear();
        self.finish_message = None;
        self.go(Screen::Focus);
    }

    pub fn tick_timers(&mut self, ctx: &egui::Context) {
        let mut checkpoint = false;
        if let Some(clock) = &mut self.clock {
            if clock.running() {
                ctx.request_repaint_after(Duration::from_millis(150));
                checkpoint = clock.last_checkpoint.elapsed()
                    >= Duration::from_secs(u64::from(self.data.preferences.checkpoint_seconds));
            }
            let target = f64::from(clock.pending.target_minutes) * 60.0;
            if target > 0.0 && !clock.alerted && clock.seconds() >= target {
                clock.alerted = true;
                if self.data.settings.alerts {
                    play_alert(self.data.preferences.alert_sound);
                }
                match self.data.preferences.at_zero {
                    AtZero::Ask => {}
                    AtZero::Pause => {
                        clock.pause();
                        checkpoint = true;
                    }
                    AtZero::CountUp => {
                        clock.pending.continuing = true;
                        checkpoint = true;
                    }
                }
                if self.screen != Screen::Focus {
                    self.notice(
                        "Focus target reached. Open the focus timer to review your session.",
                    );
                }
            }
        }
        if checkpoint {
            self.checkpoint();
        }
        if let Some(rest) = &mut self.rest
            && !rest.alerted
        {
            if rest.remaining() <= 0.0 {
                rest.alerted = true;
                if self.data.settings.alerts {
                    play_alert(self.data.preferences.alert_sound);
                }
                if self.screen != Screen::Focus {
                    self.notice("Your break is complete.");
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    pub fn focus_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "FOCUS STUDIO",
            "Focus timer",
            "Set an intention and give one pillar your attention.",
        );
        if self.clock.is_some() {
            self.active_focus_ui(ui);
            return;
        }
        if let Some(pending) = self.data.pending.clone() {
            self.recovery_ui(ui, pending);
            return;
        }
        if self.rest.is_some() {
            self.break_ui(ui);
            return;
        }
        if let Some(message) = self.finish_message.clone() {
            widgets::card(ui, |ui| {
                widgets::overline(ui, "SESSION SAVED");
                widgets::title(ui, &message);
                ui.label("Take a short break before your next session.");
                ui.horizontal_wrapped(|ui| {
                    let minutes = self.data.settings.break_minutes;
                    if widgets::primary(ui, format!("Start {minutes}-minute break")).clicked() {
                        self.rest = Some(BreakClock {
                            started: Instant::now(),
                            minutes,
                            alerted: false,
                        });
                        self.finish_message = None;
                    }
                    if ui.button("New session").clicked() {
                        self.finish_message = None;
                    }
                    if ui.button("View activity").clicked() {
                        self.finish_message = None;
                        self.go(Screen::Activity);
                    }
                });
            });
            return;
        }
        if self.data.pillars.iter().all(|p| p.archived) {
            widgets::card(ui, |ui| {
                widgets::overline(ui, "FIRST SESSION");
                widgets::title(ui, "Give your learning a home");
                ui.label("A pillar brings together a subject’s tasks, files, and focus history.");
                if widgets::primary(ui, "Create a learning pillar").clicked() {
                    self.dialog =
                        Some(Dialog::pillar(None, Screen::Focus, self.data.pillars.len()));
                }
                if self.data.pillars.iter().any(|p| p.archived)
                    && ui.button("View archived pillars").clicked()
                {
                    self.archived_pillars = true;
                    self.go(Screen::Roadmap);
                }
            });
            return;
        }
        self.setup_focus_ui(ui);
    }

    fn setup_focus_ui(&mut self, ui: &mut Ui) {
        widgets::card(ui, |ui| {
            widgets::title(ui, "Set up your session");
            let query_changed = widgets::text_field(
                ui,
                "Find a pillar by name or description",
                &mut self.focus.query,
                false,
            )
            .changed();
            let query = self.focus.query.trim().to_lowercase();
            let mut pillars: Vec<_> = self
                .data
                .pillars
                .iter()
                .filter(|p| {
                    !p.archived
                        && (p.name.to_lowercase().contains(&query)
                            || p.description.to_lowercase().contains(&query))
                })
                .collect();
            pillars.sort_by_key(|p| p.name.to_lowercase());
            let previous = self.focus.pillar;
            if !pillars.iter().any(|p| Some(p.id) == self.focus.pillar) {
                self.focus.pillar = None;
            }
            if query_changed && pillars.len() == 1 {
                self.focus.pillar = Some(pillars[0].id);
            }
            let options: Vec<_> = std::iter::once(None)
                .chain(pillars.iter().map(|p| Some(p.id)))
                .collect();
            widgets::select(
                ui,
                "focus-pillar",
                "Learning pillar",
                &mut self.focus.pillar,
                &options,
                |id| {
                    id.map_or("Select a pillar", |id| self.data.pillar_name(id))
                        .into()
                },
            );
            if pillars.is_empty() {
                ui.label(RichText::new("No pillars match this search.").weak());
            }
            if self.focus.pillar != previous {
                self.focus.task = None;
            }
            widgets::text_field(
                ui,
                "Session intention (optional)",
                &mut self.focus.intention,
                false,
            );
            let tasks: Vec<_> = self
                .data
                .tasks
                .iter()
                .filter(|task| {
                    Some(task.pillar_id) == self.focus.pillar
                        && task.status != TaskStatus::Completed
                })
                .collect();
            let task_ids: Vec<_> = std::iter::once(None)
                .chain(tasks.iter().map(|task| Some(task.id)))
                .collect();
            if !task_ids.contains(&self.focus.task) {
                self.focus.task = None;
            }
            widgets::select(
                ui,
                "focus-task",
                "Task (optional)",
                &mut self.focus.task,
                &task_ids,
                |id| {
                    tasks
                        .iter()
                        .find(|task| Some(task.id) == id)
                        .map_or("No task", |task| &task.title)
                        .into()
                },
            );
            widgets::select(
                ui,
                "focus-mode",
                "Timer mode",
                &mut self.focus.mode,
                FocusMode::ALL,
                |mode| mode.label().into(),
            );
            let target = match self.focus.mode {
                FocusMode::Stopwatch => {
                    ui.label("Count up until you’re ready to finish.");
                    0
                }
                FocusMode::Countdown => {
                    widgets::minutes(ui, "Countdown length", &mut self.focus.minutes, 1..=1440);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Presets");
                        for minutes in self.data.preferences.presets {
                            if ui.button(format!("{minutes} min")).clicked() {
                                self.focus.minutes = minutes;
                            }
                        }
                    });
                    ui.label(
                        RichText::new(format!(
                            "At zero · {}",
                            self.data.preferences.at_zero.label()
                        ))
                        .weak(),
                    );
                    self.focus.minutes
                }
                FocusMode::DailyTarget => {
                    let remaining = self.data.daily_remaining();
                    if self.data.settings.day_minutes[model::day_index(model::today())] == 0 {
                        ui.label("No study time is scheduled for today.");
                    } else if remaining == 0 {
                        ui.label("Today’s study target is already met.");
                    } else {
                        ui.label(format!(
                            "{remaining} minute{} left toward today’s target.",
                            if remaining == 1 { "" } else { "s" }
                        ));
                    }
                    remaining
                }
            };
            ui.add_space(3.0);
            let can_start = self.focus.pillar.is_some()
                && (self.focus.mode == FocusMode::Stopwatch || target > 0);
            if ui
                .add_enabled_ui(can_start, |ui| widgets::primary(ui, "Start session"))
                .inner
                .clicked()
                && let Some(pillar_id) = self.focus.pillar
            {
                let now = model::now();
                let task = self
                    .data
                    .tasks
                    .iter()
                    .find(|t| Some(t.id) == self.focus.task && t.pillar_id == pillar_id);
                let session = Session {
                    id: Uuid::new_v4(),
                    pillar_id,
                    start: now,
                    end: now,
                    intention: self.focus.intention.trim().into(),
                    task_id: task.map(|t| t.id),
                    task_title: task.map_or(String::new(), |t| t.title.clone()),
                    spans: vec![],
                    source: "Timer".into(),
                };
                let pending = Pending {
                    session,
                    mode: self.focus.mode,
                    target_minutes: target,
                    continuing: false,
                };
                if self.commit(|data| data.pending = Some(pending.clone())) {
                    self.begin_clock(pending, false);
                }
            }
        });
    }

    fn active_focus_ui(&mut self, ui: &mut Ui) {
        let Some(clock) = &self.clock else { return };
        let seconds = clock.seconds();
        let target = f64::from(clock.pending.target_minutes) * 60.0;
        let countdown = target > 0.0 && !clock.pending.continuing;
        let reached = countdown && seconds >= target;
        let running = clock.running();
        let caption = match (reached, running, countdown) {
            (true, false, _) => "TARGET REACHED · PAUSED",
            (true, true, _) => "TARGET REACHED",
            (false, false, _) => "PAUSED",
            (false, true, true) if clock.pending.mode == FocusMode::DailyTarget => "DAILY TARGET",
            (false, true, true) => "COUNTDOWN",
            _ => "FOCUS IN PROGRESS",
        };
        let display = if countdown {
            (target - seconds).max(0.0).ceil()
        } else {
            seconds
        };
        let note = if reached {
            format!(
                "{} studied · Finish or keep studying",
                model::clock(seconds)
            )
        } else if countdown {
            format!("{} studied", model::clock(seconds))
        } else {
            "Active study time".into()
        };
        let session = clock.pending.session.clone();
        timer_face(
            ui,
            self.data.preferences.palette,
            caption,
            display,
            &note,
            countdown.then_some(seconds / target),
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if running { "Pause" } else { "Resume" })
                .clicked()
            {
                if let Some(clock) = &mut self.clock {
                    if running {
                        clock.pause();
                    } else {
                        clock.resume();
                    }
                }
                self.checkpoint();
            }
            if widgets::primary(ui, "Finish session").clicked()
                && let Some(clock) = &self.clock
            {
                let mut session = clock.snapshot().session;
                session.end = session.end.max(model::now());
                self.save_session(session);
            }
            if reached && ui.button("Keep studying").clicked() {
                if let Some(clock) = &mut self.clock {
                    clock.pending.continuing = true;
                    clock.resume();
                }
                self.checkpoint();
            }
        });
        widgets::card(ui, |ui| {
            widgets::overline(ui, "NOW STUDYING");
            widgets::title(ui, self.data.pillar_name(session.pillar_id));
            if !session.intention.is_empty() {
                ui.label(&session.intention);
            }
            let task = self.data.task_name(&session);
            if !task.is_empty() {
                ui.label(format!("Task · {task}"));
            }
        });
    }

    fn recovery_ui(&mut self, ui: &mut Ui, pending: Pending) {
        widgets::card(ui, |ui| {
            widgets::overline(ui, "SESSION RECOVERY");
            widgets::title(ui, "Pick up where you left off");
            ui.label(format!(
                "{} · {} saved",
                self.data.pillar_name(pending.session.pillar_id),
                model::clock(pending.session.seconds())
            ));
            ui.label("The app recovered your last checkpoint. Time while the app was closed is excluded.");
            ui.horizontal_wrapped(|ui| {
                if widgets::primary(ui, "Resume session").clicked() {
                    self.begin_clock(pending.clone(), true);
                }
                if ui
                    .add_enabled(
                        pending.session.seconds() > 0.0,
                        egui::Button::new("Save recovered time"),
                    )
                    .clicked()
                {
                    let mut session = pending.session.clone();
                    session.source = "Recovered".into();
                    self.save_session(session);
                }
                if ui.button("Discard session").clicked() {
                    self.dialog = Some(Dialog::confirm(Confirmation::Discard));
                }
            });
        });
    }

    fn break_ui(&mut self, ui: &mut Ui) {
        let Some(rest) = &self.rest else { return };
        let remaining = rest.remaining();
        timer_face(
            ui,
            self.data.preferences.palette,
            if remaining > 0.0 {
                "BREAK TIME"
            } else {
                "BREAK COMPLETE"
            },
            remaining.ceil(),
            "Take a breath, stretch, or get some water.",
            Some(1.0 - remaining / (f64::from(rest.minutes) * 60.0)),
        );
        if widgets::primary(ui, if remaining > 0.0 { "End break" } else { "Done" }).clicked() {
            self.rest = None;
        }
    }
}

fn timer_face(
    ui: &mut Ui,
    palette: Palette,
    caption: &str,
    seconds: f64,
    note: &str,
    progress: Option<f64>,
) {
    let width = ui.available_width();
    let colors = palette.colors();
    Frame::new()
        .fill(colors.hero)
        .corner_radius(FEATURE_RADIUS)
        .inner_margin(Margin::symmetric(20, 25))
        .show(ui, |ui| {
            ui.set_min_width((width - 40.0).max(0.0));
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(caption)
                        .color(colors.on_dark)
                        .size(12.0)
                        .strong(),
                );
                ui.label(
                    RichText::new(model::clock(seconds))
                        .monospace()
                        .color(Color32::WHITE)
                        .size(58.0),
                );
                ui.label(RichText::new(note).color(colors.on_dark));
                if let Some(progress) = progress {
                    ui.add_space(8.0);
                    let width = ui.available_width().min(260.0);
                    ui.add(
                        egui::ProgressBar::new(progress.clamp(0.0, 1.0) as f32)
                            .desired_width(width)
                            .desired_height(7.0)
                            .fill(widgets::accent(ui)),
                    );
                }
            });
        });
}
