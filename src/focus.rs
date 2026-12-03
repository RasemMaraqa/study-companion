use crate::locale;

use std::{collections::HashSet, time::Duration};

use eframe::egui::{self, Frame, Margin, Ui};

use uuid::Uuid;

use crate::{
    app::{Screen, StudyApp, play_alert},
    editors::{Confirmation, Dialog, SubjectPickerFor},
    icons::{self, Icon},
    model::{self, AtZero, Data, FocusMode, Id, Pending, Session, StudyBreak, TaskStatus},
    timer::{BreakClock, FocusReading},
    widgets,
};

pub struct FocusDraft {
    pub pillar: Option<Id>,
    pub task: Option<Id>,
    pub subjects: HashSet<Id>,
    pub intention: String,
    pub mode: FocusMode,
    pub minutes: u16,
}

pub const WIDE_FOCUS_WIDTH: f32 = 980.0;

const FLOATING_TIMER_SIZE: [f32; 2] = [260.0, 166.0];

enum FloatingAction {
    None,

    Close,

    OpenFocus,

    TogglePause,
    Finish,

    Unsupported,
}

impl FocusDraft {
    pub fn new(data: &Data) -> Self {
        Self {
            pillar: None,

            task: None,

            subjects: HashSet::new(),

            intention: String::new(),

            mode: data.preferences.focus_mode,

            minutes: data.settings.focus_minutes,
        }
    }
}

impl StudyApp {
    pub fn floating_timer_button(&mut self, ui: &mut Ui) {
        let label = if self.floating_timer {
            "Hide floating timer"
        } else {
            "Floating timer"
        };

        let response = if ui.available_width() < 175.0 {
            icons::only(ui, Icon::Float, label)
        } else {
            icons::action(ui, Icon::Float, label)
                .on_hover_text(locale::text("Show the clock above other apps"))
        };

        if response.clicked() {
            self.toggle_floating_timer();

            if self.floating_timer_position.is_none() {
                self.floating_timer_position = ui.input(|input| {
                    input.viewport().outer_rect.map(|rect| {
                        rect.right_top() + egui::vec2(-FLOATING_TIMER_SIZE[0] - 24.0, 72.0)
                    })
                });
            }
        }
    }

    pub fn show_floating_timer(&mut self, ctx: &egui::Context, controls_enabled: bool) {
        if !self.floating_timer {
            return;
        }

        let config = self.data.preferences.focus.clone();
        let size = match config.floating_style {
            0 => [220.0, 90.0],
            2 => [340.0, 490.0],
            _ => [280.0, 190.0],
        };
        let mut builder = egui::ViewportBuilder::default()
            .with_title(locale::translate("Study Companion Timer"))
            .with_inner_size(size)
            .with_transparent(config.floating_opacity < 1.0)
            .with_resizable(true)
            .with_decorations(config.floating_style != 0)
            .with_maximize_button(false)
            .with_minimize_button(false)
            .with_taskbar(false)
            .with_active(false)
            .with_window_level(if config.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            });
        if let Some(position) = self.floating_timer_position {
            builder = builder.with_position(position);
        }

        let mut position = None;
        let action = ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("floating-study-timer"),
            builder,
            |ctx, class| {
                position = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
                if class == egui::ViewportClass::Embedded {
                    return FloatingAction::Unsupported;
                }

                if ctx.input(|input| input.viewport().close_requested()) {
                    return FloatingAction::Close;
                }

                egui::CentralPanel::default()
                    .frame(
                        Frame::central_panel(&ctx.style())
                            .fill(
                                ctx.style()
                                    .visuals
                                    .window_fill
                                    .linear_multiply(config.floating_opacity),
                            )
                            .inner_margin(Margin::symmetric(12, 8)),
                    )
                    .show(ctx, |ui| self.floating_timer_ui(ui, controls_enabled))
                    .inner
            },
        );

        if let Some(pos) = position {
            self.floating_timer_position = Some(pos);
        }
        if matches!(action, FloatingAction::Close) {
            let position = self.floating_timer_position.map(|p| [p.x, p.y]);
            self.commit(|d| d.preferences.focus.floating_position = position);
        }
        match action {
            FloatingAction::None => {}

            FloatingAction::Close => {
                self.floating_timer = false;

                ctx.request_repaint();
            }

            FloatingAction::OpenFocus => {
                if controls_enabled {
                    self.go(Screen::Focus);
                }

                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));

                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }

            FloatingAction::TogglePause => self.toggle_focus_pause(),
            FloatingAction::Finish => self.finish_active(),

            FloatingAction::Unsupported => {
                self.floating_timer = false;

                self.error("This window manager couldn’t open the floating timer.");
            }
        }
    }

    fn floating_timer_ui(&self, ui: &mut Ui, controls_enabled: bool) -> FloatingAction {
        let config = &self.data.preferences.focus;
        let (title, status, seconds, progress, resting) = if let Some(c) = &self.clock {
            let r = c.reading();
            (
                self.data.pillar_name(c.pending.session.pillar_id),
                focus_status(c.pending.mode, &r),
                r.displayed_seconds(),
                r.target.map(|t| (r.elapsed, t)),
                false,
            )
        } else if let Some(r) = &self.rest {
            (
                "Break",
                if r.running() { "Rest time" } else { "Paused" },
                r.remaining().ceil(),
                Some((r.total() - r.remaining(), r.total())),
                true,
            )
        } else if let Some(pending) = &self.data.pending {
            let r = FocusReading {
                elapsed: pending.session.seconds(),
                target: (pending.target_minutes > 0 && !pending.continuing)
                    .then_some(f64::from(pending.target_minutes) * 60.0),
                running: false,
            };
            (
                self.data.pillar_name(pending.session.pillar_id),
                "Session ready to recover",
                r.displayed_seconds(),
                r.target.map(|t| (r.elapsed, t)),
                false,
            )
        } else if let Some(cycle) = &self.data.workspace.cycle {
            (
                "Pomodoro",
                if cycle.phase == crate::study::Phase::Complete {
                    "Cycle complete"
                } else {
                    "Ready for next phase"
                },
                0.0,
                None,
                false,
            )
        } else {
            ("Focus", "No timer running", 0.0, None, false)
        };
        let mut action = FloatingAction::None;
        if config.floating_style == 0
            && ui
                .interact(
                    ui.max_rect(),
                    ui.id().with("move-minimal-timer"),
                    egui::Sense::drag(),
                )
                .drag_started()
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.vertical_centered(|ui| {
            if self.clock.is_none() && self.rest.is_none() && self.data.pending.is_none() {
                ui.label(locale::rich(title).strong());
                ui.label(locale::text(status));
            } else if config.floating_style == 2 {
                crate::experience::clock_face(ui, title, status, seconds, progress, resting);
                if let Some(c) = &self.clock {
                    let task = self.data.task_name(&c.pending.session);
                    if !task.is_empty() {
                        ui.label(locale::user_text(task));
                    }
                    if !c.pending.session.intention.is_empty() {
                        ui.label(locale::user_text(&c.pending.session.intention));
                    }
                }
            } else {
                if config.floating_style > 0 {
                    ui.label(locale::rich(title).strong());
                }
                ui.label(
                    egui::RichText::new(if config.hide_digits {
                        locale::text("Focus")
                    } else {
                        timer_digits(seconds, progress.map(|(_, t)| t))
                    })
                    .monospace()
                    .size(36.0),
                );
                if config.floating_style > 0 {
                    ui.label(locale::rich(status).small().weak());
                }
            }
            if config.floating_style > 0 {
                locale::row(ui, true, |ui| {
                    ui.add_enabled_ui(
                        controls_enabled && (self.clock.is_some() || self.rest.is_some()),
                        |ui| {
                            if icons::only(ui, Icon::Pause, "Pause or resume").clicked() {
                                action = FloatingAction::TogglePause;
                            }
                            if icons::only(ui, Icon::Stop, "Finish session").clicked() {
                                action = FloatingAction::Finish;
                            }
                        },
                    );
                    if icons::only(ui, Icon::Open, "Open Focus").clicked() {
                        action = FloatingAction::OpenFocus;
                    }
                });
            }
        });
        action
    }

    pub fn toggle_focus_pause(&mut self) {
        if let Some(clock) = &mut self.clock {
            if clock.running() {
                clock.pause();
            } else {
                clock.resume();
            }

            self.checkpoint();
        } else if self.rest.is_some() {
            self.toggle_rest_pause();
        }
    }

    pub fn focus_pillar(&mut self, pillar: Id, task: Option<Id>) {
        if self.focus.pillar != Some(pillar) {
            self.focus.intention.clear();
        }
        self.focus.pillar = Some(pillar);

        self.focus.task = task;

        self.focus.subjects.insert(pillar);

        self.finish_message = None;

        self.break_selected = false;

        self.go(Screen::Focus);
    }

    pub fn focus_plan(&mut self, pillar: Id, minutes: u16) {
        self.focus_pillar(pillar, None);

        self.focus.mode = if minutes > 0 {
            FocusMode::Countdown
        } else {
            self.data.preferences.focus_mode
        };

        self.focus.minutes = if minutes > 0 {
            minutes
        } else {
            self.data.settings.focus_minutes
        };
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

            if clock.pending.mode != FocusMode::Pomodoro
                && target > 0.0
                && !clock.alerted
                && clock.seconds() >= target
            {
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

        self.tick_pomodoro();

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
            } else if rest.running() {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    pub fn focus_ui(&mut self, ui: &mut Ui) {
        if self.focus_only {
            ui.add_space(((ui.ctx().content_rect().height() - 740.0) / 2.0).max(0.0));
        }
        locale::row(ui, true, |ui| {
            ui.heading(locale::text("Focus"));

            let (icon, label) = if self.focus_only {
                (Icon::Minimize, "Exit focus view")
            } else {
                (Icon::Maximize, "Enter focus view")
            };

            if icons::only(ui, icon, label).clicked() {
                self.set_immersive(ui.ctx(), !self.focus_only);
            }

            self.floating_timer_button(ui);
        });

        ui.add_space(10.0);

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

        if self.data.workspace.cycle.is_some() {
            self.cycle_transition_ui(ui);
            return;
        }

        if self.completion_ui(ui) {
            return;
        }

        locale::row(ui, true, |ui| {
            if icons::tab(ui, Icon::Book, "Study", !self.break_selected).clicked() {
                self.break_selected = false;
            }

            if icons::tab(ui, Icon::Break, "Break", self.break_selected).clicked() {
                self.break_selected = true;
            }
        });

        ui.add_space(4.0);

        if self.break_selected {
            self.setup_break_ui(ui);

            return;
        }

        if !self.in_welcome_tour() && self.data.pillars.iter().all(|p| p.archived) {
            widgets::card(ui, |ui| {
                widgets::title(ui, "What are you studying?");

                ui.label(locale::text(
                    "Add a class, project, or topic to start your first session.",
                ));

                if widgets::primary_icon(ui, Icon::Add, "Add a subject").clicked() {
                    self.dialog =
                        Some(Dialog::pillar(None, Screen::Focus, self.data.pillars.len()));
                }

                if self.data.pillars.iter().any(|p| p.archived)
                    && icons::action(ui, Icon::Archive, "View archived subjects").clicked()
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
        let mut pillars: Vec<_> = self
            .data
            .pillars
            .iter()
            .filter(|p| !p.archived)
            .map(|p| (p.id, p.name.clone()))
            .collect();

        pillars.sort_by_key(|(_, name)| name.to_lowercase());

        self.focus
            .subjects
            .retain(|id| pillars.iter().any(|(pillar, _)| pillar == id));

        if !pillars.iter().any(|(id, _)| Some(*id) == self.focus.pillar) {
            self.focus.pillar = if let [(id, _)] = pillars.as_slice() {
                Some(*id)
            } else {
                pillars
                    .iter()
                    .find(|(id, _)| self.focus.subjects.contains(id))
                    .map(|(id, _)| *id)
            };

            self.focus.task = None;
        }

        if let Some(id) = self.focus.pillar {
            self.focus.subjects.insert(id);
        }

        locale::row(ui, true, |ui| {
            for mode in [
                FocusMode::Countdown,
                FocusMode::Stopwatch,
                FocusMode::DailyTarget,
                FocusMode::Pomodoro,
            ] {
                ui.selectable_value(&mut self.focus.mode, mode, locale::text(mode.label()));
            }
        });

        widgets::adaptive_panels(ui, WIDE_FOCUS_WIDTH, 0.62, |ui, left| {
            if left {
                self.study_preview(ui);
            } else {
                self.study_options(ui, &pillars);
            }
        });
    }

    fn study_preview(&mut self, ui: &mut Ui) {
        let target = match self.focus.mode {
            FocusMode::Stopwatch => 0,

            FocusMode::Countdown => self.focus.minutes,

            FocusMode::Pomodoro => self.data.preferences.focus.study_minutes,

            FocusMode::DailyTarget => self.data.daily_remaining(),
        };

        let subject = self.focus.pillar.map(|id| self.data.pillar_name(id));

        let can_start =
            subject.is_some() && (self.focus.mode == FocusMode::Stopwatch || target > 0);

        let caption = subject.unwrap_or("Choose a subject to start");

        let detail = match self.focus.mode {
            FocusMode::Stopwatch => "Count up",

            FocusMode::Countdown => "Countdown",

            FocusMode::Pomodoro => "Pomodoro",

            FocusMode::DailyTarget if target > 0 => "Time left toward today’s goal",

            FocusMode::DailyTarget => "No time left toward today’s goal",
        };

        let clicked = timer_stage(
            ui,
            TimerDisplay {
                caption,

                detail,

                seconds: f64::from(target) * 60.0,

                progress: (target > 0).then_some((0.0, f64::from(target) * 60.0)),

                resting: false,
            },
            |ui| {
                if subject.is_none() {
                    widgets::primary_icon(ui, Icon::Book, "Choose subjects").clicked()
                } else {
                    ui.add_enabled_ui(can_start, |ui| {
                        widgets::primary_icon(ui, Icon::Play, "Start studying")
                    })
                    .inner
                    .clicked()
                }
            },
        );

        if clicked {
            if let Some(pillar) = self.focus.pillar {
                self.start_focus(pillar, target);
            } else {
                self.dialog = Some(Dialog::subjects(
                    SubjectPickerFor::Focus,
                    self.focus.subjects.clone(),
                ));
            }
        }
    }

    fn study_options(&mut self, ui: &mut Ui, pillars: &[(Id, String)]) {
        widgets::card(ui, |ui| {
            locale::row(ui, true, |ui| {
                ui.strong(locale::text("Subject"));

                if let Some(id) = self.focus.pillar.filter(|_| self.focus.subjects.len() <= 1) {
                    ui.label(locale::user_text(self.data.pillar_name(id)));
                }

                if icons::action(ui, Icon::Book, "Choose subjects").clicked() {
                    self.dialog = Some(Dialog::subjects(
                        SubjectPickerFor::Focus,
                        self.focus.subjects.clone(),
                    ));
                }
            });

            if self.focus.subjects.len() > 1 {
                locale::row(ui, true, |ui| {
                    for (id, name) in pillars
                        .iter()
                        .filter(|(id, _)| self.focus.subjects.contains(id))
                    {
                        if ui
                            .selectable_value(
                                &mut self.focus.pillar,
                                Some(*id),
                                locale::user_text(name),
                            )
                            .changed()
                        {
                            self.focus.task = None;
                        }
                    }
                });
            }

            if self.focus.mode == FocusMode::Pomodoro {
                if icons::action(ui, Icon::Settings, "Configure Pomodoro").clicked() {
                    self.experience.appearance_open = true;
                }

                ui.label(locale::text(locale::message(
                    "{}m study · {}m break",
                    &[
                        &self.data.preferences.focus.study_minutes,
                        &self.data.preferences.focus.short_break,
                    ],
                )));
            }

            if self.focus.mode == FocusMode::Countdown {
                ui.separator();

                widgets::minutes(ui, "Study time", &mut self.focus.minutes, 1..=1440);

                locale::row(ui, true, |ui| {
                    for minutes in self.data.preferences.presets {
                        ui.selectable_value(
                            &mut self.focus.minutes,
                            minutes,
                            locale::user_text(model::duration(f64::from(minutes) * 60.0)),
                        );
                    }
                });
            }

            self.session_options(ui);
            if icons::action(ui, Icon::Theme, "Appearance").clicked() {
                self.experience.appearance_open = true;
            }
        });
    }

    fn session_options(&mut self, ui: &mut Ui) {
        let tasks: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|task| {
                Some(task.pillar_id) == self.focus.pillar && task.status != TaskStatus::Completed
            })
            .collect();

        if !tasks.iter().any(|task| Some(task.id) == self.focus.task) {
            self.focus.task = None;
        }

        if let Some(task) = tasks.iter().find(|task| Some(task.id) == self.focus.task) {
            ui.label(locale::text(locale::message("Task · {}", &[&(task.title)])));
        }

        egui::CollapsingHeader::new(locale::text("Session details (optional)"))
            .default_open(!self.focus.intention.is_empty())
            .show(ui, |ui| {
                if !tasks.is_empty() {
                    let task_ids: Vec<_> = std::iter::once(None)
                        .chain(tasks.iter().map(|task| Some(task.id)))
                        .collect();

                    widgets::select(
                        ui,
                        "focus-task",
                        "Task",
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
                }

                widgets::text_field(
                    ui,
                    "What do you want to work on?",
                    &mut self.focus.intention,
                    false,
                );
            });
    }

    pub fn start_focus(&mut self, pillar_id: Id, target: u16) {
        if self.clock.is_some()
            || self.rest.is_some()
            || self.data.pending.is_some()
            || self.data.pillar(pillar_id).is_none_or(|p| p.archived)
            || (self.focus.mode != FocusMode::Stopwatch && target == 0)
        {
            return;
        }

        let now = model::now();

        let task = self.data.tasks.iter().find(|t| {
            Some(t.id) == self.focus.task
                && t.pillar_id == pillar_id
                && t.status != TaskStatus::Completed
        });

        let pending = Pending {
            session: Session {
                id: Uuid::new_v4(),

                pillar_id,

                start: now,

                end: now,

                intention: self.focus.intention.trim().into(),

                task_id: task.map(|t| t.id),

                task_title: task.map_or(String::new(), |t| t.title.clone()),

                spans: vec![],

                source: "Timer".into(),
            },

            mode: self.focus.mode,

            target_minutes: target,

            continuing: false,
        };

        if self.commit(|data| {
            data.pending = Some(pending.clone());

            if pending.mode == FocusMode::Pomodoro {
                let completed = data
                    .workspace
                    .cycle
                    .as_ref()
                    .filter(|c| c.subject == pillar_id && c.phase == crate::study::Phase::Ready)
                    .map_or(0, |c| c.completed);

                data.workspace.cycle = Some(crate::study::Cycle {
                    subject: pillar_id,
                    task: pending.session.task_id,
                    intention: pending.session.intention.clone(),
                    completed,
                    phase: crate::study::Phase::Study,
                });
            }
        }) {
            self.experience.completion = None;

            self.finish_message = None;

            self.begin_clock(pending, false);
        }
    }

    fn setup_break_ui(&mut self, ui: &mut Ui) {
        widgets::adaptive_panels(ui, WIDE_FOCUS_WIDTH, 0.62, |ui, left| {
            if left {
                self.break_preview(ui);
            } else {
                self.break_options(ui);
            }
        });
    }

    fn break_preview(&mut self, ui: &mut Ui) {
        let target = f64::from(self.break_minutes) * 60.0;

        let (start, skip) = timer_stage(
            ui,
            TimerDisplay {
                caption: "Break",

                detail: self
                    .finish_message
                    .as_deref()
                    .unwrap_or("Take a moment to recharge"),

                seconds: target,

                progress: Some((0.0, target)),

                resting: true,
            },
            |ui| {
                let start = widgets::primary_icon(ui, Icon::Break, "Start break").clicked();

                let skip = self.finish_message.is_some()
                    && icons::action(ui, Icon::Next, "Skip break").clicked();

                (start, skip)
            },
        );

        if start {
            let start = model::now();

            let entry = StudyBreak {
                id: Uuid::new_v4(),

                start,

                end: start + chrono::Duration::minutes(i64::from(self.break_minutes)),
            };

            if self.commit(|data| data.breaks.push(entry.clone())) {
                self.rest = Some(BreakClock::new(entry));

                self.finish_message = None;
            }
        }

        if skip {
            self.break_selected = false;

            self.finish_message = None;
        }
    }

    fn break_options(&mut self, ui: &mut Ui) {
        widgets::card(ui, |ui| {
            widgets::minutes(ui, "Break length", &mut self.break_minutes, 1..=1440);

            locale::row(ui, true, |ui| {
                for minutes in [5, 10, 15] {
                    ui.selectable_value(
                        &mut self.break_minutes,
                        minutes,
                        locale::user_text(model::duration(f64::from(minutes) * 60.0)),
                    );
                }

                if self.finish_message.is_some()
                    && icons::action(ui, Icon::Calendar, "View calendar").clicked()
                {
                    self.go(Screen::Activity);
                }
            });
        });
    }

    fn active_focus_ui(&mut self, ui: &mut Ui) {
        self.session_environment(ui, false);
    }

    pub fn recovery_ui(&mut self, ui: &mut Ui, pending: Pending) {
        widgets::card(ui, |ui| {
            widgets::title(ui, "Pick up where you left off");

            ui.label(locale::text(locale::message(
                "{} · {} saved",
                &[
                    &(self.data.pillar_name(pending.session.pillar_id)),
                    &(model::clock(pending.session.seconds())),
                ],
            )));

            ui.label(locale::text(
                "Resume the timer or save the study time already recorded.",
            ));

            locale::row(ui, true, |ui| {
                if widgets::primary_icon(ui, Icon::Play, "Resume session").clicked() {
                    self.begin_clock(pending.clone(), true);
                }

                if ui
                    .add_enabled(
                        pending.session.seconds() > 0.0,
                        egui::Button::new(locale::text("Save recovered time")),
                    )
                    .clicked()
                {
                    let mut session = pending.session.clone();

                    session.source = "Recovered".into();

                    self.save_session(session);
                }

                if icons::action(ui, Icon::Delete, "Discard session").clicked() {
                    self.dialog = Some(Dialog::confirm(Confirmation::Discard));
                }
            });
        });
    }

    fn break_ui(&mut self, ui: &mut Ui) {
        self.session_environment(ui, false);
    }
}

fn focus_status(mode: FocusMode, reading: &FocusReading) -> &'static str {
    match (reading.reached(), reading.running, reading.target.is_some()) {
        (true, false, _) => "Time’s up · Paused",

        (true, true, _) => "Time’s up",

        (false, false, _) => "Paused",

        (false, true, true) if mode == FocusMode::DailyTarget => "Today’s goal",

        (false, true, true) => "Time remaining",

        _ => "Studying",
    }
}

pub fn timer_digits(seconds: f64, target: Option<f64>) -> String {
    let time = seconds as u64;

    if time < 3600 && target.is_none_or(|target| target < 3600.0) {
        format!("{:02}:{:02}", time / 60, time % 60)
    } else {
        model::clock(seconds)
    }
}

struct TimerDisplay<'a> {
    caption: &'a str,

    detail: &'a str,

    seconds: f64,

    progress: Option<(f64, f64)>,

    resting: bool,
}

fn timer_stage<R>(ui: &mut Ui, face: TimerDisplay<'_>, controls: impl FnOnce(&mut Ui) -> R) -> R {
    widgets::card(ui, |ui| {
        crate::experience::clock_face(
            ui,
            face.caption,
            face.detail,
            face.seconds,
            face.progress,
            face.resting,
        );

        ui.vertical_centered(controls).inner
    })
}
