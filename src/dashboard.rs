use crate::{
    app::{Screen, StudyApp},
    editors::{Dialog, SubjectPickerFor},
    experience::time_label,
    icons::{self, Icon},
    locale,
    model::{self, Id, TaskStatus},
    study, widgets,
};
use chrono::NaiveDate;
use eframe::egui::{self, Color32, FontId, Ui, vec2};
use std::collections::HashMap;

impl StudyApp {
    pub fn dashboard_ui(&mut self, ui: &mut Ui) {
        let today = model::today();
        widgets::heading(ui, "Today", &locale::date(today, "%A, %B %-d"));
        if self
            .experience
            .daily
            .as_ref()
            .is_none_or(|(day, _)| *day != today)
        {
            let totals = self
                .data
                .subject_totals(Some(model::day_range(today)))
                .into_iter()
                .map(|(p, s)| (p.id, s))
                .collect();
            let (start, end) = model::day_range(today);
            self.experience.timeline_sessions = self
                .data
                .sessions
                .iter()
                .filter(|s| s.between(start, end) > 0.0)
                .cloned()
                .collect();
            self.experience.daily = Some((today, totals));
        }
        let mut totals = self.experience.daily.as_ref().unwrap().1.clone();
        if let Some(clock) = &self.clock {
            let session = clock.snapshot().session;
            let (start, end) = model::day_range(today);
            *totals.entry(session.pillar_id).or_default() += session.between(start, end);
        }
        let order = study::plan(&self.data, today);
        self.daily_overview(ui, today, &order, &totals);
        ui.add_space(12.0);
        self.session_launcher(ui, &order);
        ui.add_space(12.0);
        widgets::adaptive_panels(ui, 820.0, 0.61, |ui, left| {
            if left {
                self.plan_ui(ui, today, &order, &totals);
            } else {
                self.deadlines_ui(ui, today);
            }
        });
        ui.add_space(12.0);
        widgets::adaptive_panels(ui, 780.0, 0.5, |ui, left| {
            if left {
                self.daily_distribution(ui, &totals);
            } else {
                self.today_timeline(ui, today);
            }
        });
    }

    fn daily_overview(&self, ui: &mut Ui, day: NaiveDate, order: &[Id], totals: &HashMap<Id, f64>) {
        let actual: f64 = totals.values().sum();
        let actual = if actual > 0.0 { actual } else { 0.0 };
        let goal = f64::from(self.data.settings.day_minutes[model::day_index(day)]) * 60.0;
        let planned: f64 = order
            .iter()
            .map(|id| f64::from(self.data.daily_interests[&day][id].planned_minutes) * 60.0)
            .sum();
        let completed = order
            .iter()
            .filter(|id| self.data.daily_interests[&day][id].done)
            .count();
        widgets::card(ui, |ui| {
            widgets::adaptive_panels(ui, 680.0, 0.56, |ui, left| {
                if left {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(92.0, 92.0), egui::Sense::hover());
                        let center = rect.center();
                        let accent = widgets::accent(ui);
                        ui.painter().circle_stroke(
                            center,
                            37.0,
                            egui::Stroke::new(7.0_f32, widgets::rgb(widgets::colors(ui).border)),
                        );
                        let fraction = if goal > 0.0 {
                            (actual / goal).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        if fraction > 0.0 {
                            let points = (0..=80)
                                .map(|i| {
                                    let a = -std::f32::consts::FRAC_PI_2
                                        + std::f32::consts::TAU * fraction as f32 * i as f32 / 80.0;
                                    center + vec2(a.cos(), a.sin()) * 37.0
                                })
                                .collect();
                            ui.painter().add(egui::Shape::line(
                                points,
                                egui::Stroke::new(7.0_f32, accent),
                            ));
                        }
                        ui.painter().text(
                            center - vec2(0.0, 5.0),
                            egui::Align2::CENTER_CENTER,
                            if goal > 0.0 {
                                format!("{:.0}%", actual / goal * 100.0)
                            } else {
                                "—".into()
                            },
                            FontId::proportional(22.0),
                            ui.visuals().text_color(),
                        );
                        ui.painter().text(
                            center + vec2(0.0, 16.0),
                            egui::Align2::CENTER_CENTER,
                            locale::text("Daily goal"),
                            FontId::proportional(10.0),
                            ui.visuals().weak_text_color(),
                        );
                        ui.vertical(|ui| {
                            ui.label(locale::rich("Today's study time").small().weak());
                            ui.label(locale::rich(model::duration(actual)).size(28.0).strong());
                            let status = if goal == 0.0 {
                                locale::text("No daily goal configured")
                            } else if actual > goal {
                                locale::message(
                                    "{} beyond goal",
                                    &[&model::duration(actual - goal)],
                                )
                            } else if actual >= goal {
                                locale::text("Goal reached")
                            } else {
                                locale::message("{} remaining", &[&model::duration(goal - actual)])
                            };
                            ui.label(locale::rich(status).small());
                            if goal > 0.0 {
                                ui.label(
                                    locale::rich(locale::message(
                                        "Daily goal: {}",
                                        &[&model::duration(goal)],
                                    ))
                                    .small()
                                    .weak(),
                                );
                            }
                        });
                    });
                } else {
                    let values = [
                        ("Planned time", model::duration(planned)),
                        ("Completed", format!("{} / {}", completed, order.len())),
                        ("Subjects", order.len().to_string()),
                    ];
                    ui.columns(3, |columns| {
                        for (i, (label, value)) in values.iter().enumerate() {
                            let j = if locale::rtl() { 2 - i } else { i };
                            columns[j].label(locale::rich(*label).small().weak());
                            columns[j].label(locale::rich(value).size(22.0).strong());
                        }
                    });
                }
            });
        });
    }

    fn session_launcher(&mut self, ui: &mut Ui, order: &[Id]) {
        widgets::card(ui, |ui| {
            if self.clock.is_some() || self.rest.is_some() {
                let (title, name, task, time) = if let Some(clock) = &self.clock {
                    let r = clock.reading();
                    (
                        if r.running {
                            "Session in progress"
                        } else {
                            "Session paused"
                        },
                        self.data
                            .pillar_name(clock.pending.session.pillar_id)
                            .to_owned(),
                        if !clock.pending.session.intention.is_empty() {
                            clock.pending.session.intention.clone()
                        } else {
                            self.data.task_name(&clock.pending.session).to_owned()
                        },
                        if self.data.preferences.focus.hide_digits {
                            locale::text("Focus")
                        } else {
                            crate::focus::timer_digits(r.displayed_seconds(), r.target)
                        },
                    )
                } else {
                    let rest = self.rest.as_ref().unwrap();
                    (
                        if rest.remaining() > 0.0 {
                            "Rest time"
                        } else {
                            "Break complete"
                        },
                        locale::text("Break"),
                        String::new(),
                        model::clock(rest.remaining().ceil()),
                    )
                };
                ui.label(
                    locale::rich(title)
                        .small()
                        .strong()
                        .color(self.active_accent(ui)),
                );
                locale::row(ui, true, |ui| {
                    ui.label(locale::rich(name).heading().size(24.0).strong());
                    ui.label(egui::RichText::new(time).monospace().size(30.0));
                });
                if !task.is_empty() {
                    ui.label(locale::user_text(task));
                }
                locale::row(ui, true, |ui| {
                    if icons::action(ui, Icon::Pause, "Pause or resume").clicked() {
                        self.toggle_focus_pause();
                    }
                    if icons::action(ui, Icon::Stop, "Finish session").clicked() {
                        self.finish_active();
                    }
                    if widgets::primary_icon(ui, Icon::Open, "Open Focus").clicked() {
                        if ui.ctx().content_rect().width() >= 1120.0 {
                            self.commit(|d| d.preferences.focus.drawer_visible = true);
                        } else {
                            self.go(Screen::Focus);
                        }
                    }
                });
            } else if self.data.pending.is_some() {
                widgets::title(ui, "Pick up where you left off");
                ui.label(locale::text("Your last session is ready to resume."));
                if widgets::primary_icon(ui, Icon::Play, "Resume a recovered session").clicked() {
                    self.go(Screen::Focus);
                }
            } else if self.data.workspace.cycle.is_some() {
                self.cycle_transition_ui(ui);
            } else if let Some(next) = study::next_subject(&self.data) {
                ui.label(locale::rich("Up next in your study plan").small().weak());
                ui.label(locale::rich(self.data.pillar_name(next)).heading().strong());
                if widgets::primary_icon(ui, Icon::Play, "Start next planned subject").clicked() {
                    self.focus_plan(
                        next,
                        self.data.daily_interests[&model::today()][&next].planned_minutes,
                    );
                }
            } else if self.data.pillars.iter().all(|p| p.archived) {
                widgets::title(ui, "What are you studying?");
                if widgets::primary_icon(ui, Icon::Add, "Add your first subject").clicked() {
                    self.dialog = Some(Dialog::pillar(
                        None,
                        Screen::Dashboard,
                        self.data.pillars.len(),
                    ));
                }
            } else {
                widgets::title(
                    ui,
                    if order.is_empty() {
                        "Organize your intentions"
                    } else {
                        "Today's plan is complete"
                    },
                );
                ui.label(
                    locale::rich(if order.is_empty() {
                        "Choose what you'd like to study. Durations are optional."
                    } else {
                        "Return whenever you're ready to study again."
                    })
                    .weak(),
                );
                locale::row(ui, true, |ui| {
                    if widgets::primary_icon(ui, Icon::Plan, "Plan your day").clicked() {
                        self.dialog = Some(Dialog::subjects(
                            SubjectPickerFor::Plan(model::today()),
                            order.iter().copied().collect(),
                        ));
                    }
                    if icons::action(ui, Icon::Play, "Set up a session").clicked() {
                        self.go(Screen::Focus);
                    }
                });
            }
        });
    }

    fn plan_ui(&mut self, ui: &mut Ui, day: NaiveDate, order: &[Id], totals: &HashMap<Id, f64>) {
        widgets::card(ui, |ui| {
            locale::row(ui, true, |ui| {
                widgets::title(ui, "Study plan");
                if icons::action(ui, Icon::Add, "Add subjects").clicked() {
                    self.dialog = Some(Dialog::subjects(
                        SubjectPickerFor::Plan(day),
                        order.iter().copied().collect(),
                    ));
                }
            });
            if order.is_empty() {
                ui.label(locale::rich("What would you like to study today?").weak());
            }
            for (position, &id) in order.iter().enumerate() {
                let Some(pillar) = self.data.pillar(id).cloned() else {
                    continue;
                };
                let entry = self.data.daily_interests[&day][&id];
                let actual = totals.get(&id).copied().unwrap_or(0.0);
                let tasks: Vec<_> = self
                    .data
                    .tasks
                    .iter()
                    .filter(|t| t.pillar_id == id)
                    .cloned()
                    .collect();
                let open = tasks
                    .iter()
                    .filter(|t| t.status != TaskStatus::Completed)
                    .count();
                ui.push_id(id, |ui| {
                    ui.add_space(7.0);
                    let expanded = self.experience.expanded.contains(&id);
                    egui::Frame::new()
                        .fill(widgets::rgb(widgets::colors(ui).field))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if self
                                .clock
                                .as_ref()
                                .is_some_and(|c| c.pending.session.pillar_id == id)
                            {
                                widgets::pillar_color(&pillar)
                            } else {
                                widgets::rgb(widgets::colors(ui).border)
                            },
                        ))
                        .corner_radius(widgets::CONTROL_RADIUS)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_min_width((ui.available_width() - 1.0).max(0.0));
                            locale::row(ui, true, |ui| {
                                if icons::only(
                                    ui,
                                    if expanded { Icon::Previous } else { Icon::Next },
                                    if expanded {
                                        "Collapse subject"
                                    } else {
                                        "Expand subject"
                                    },
                                )
                                .clicked()
                                {
                                    if expanded {
                                        self.experience.expanded.remove(&id);
                                    } else {
                                        self.experience.expanded.insert(id);
                                    }
                                }
                                crate::experience::subject_badge(ui, &pillar);
                                ui.menu_button(locale::text("More"), |ui| {
                                    if ui
                                        .add_enabled_ui(position > 0, |ui| {
                                            icons::action(ui, Icon::Previous, "Move up")
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        let mut ids = order.to_vec();
                                        ids.swap(position, position - 1);
                                        self.commit(|d| {
                                            d.workspace.plan_order.insert(day, ids);
                                        });
                                        ui.close();
                                    }
                                    if ui
                                        .add_enabled_ui(position + 1 < order.len(), |ui| {
                                            icons::action(ui, Icon::Next, "Move down")
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        let mut ids = order.to_vec();
                                        ids.swap(position, position + 1);
                                        self.commit(|d| {
                                            d.workspace.plan_order.insert(day, ids);
                                        });
                                        ui.close();
                                    }
                                });
                                if ui
                                    .add(
                                        egui::Button::new(locale::rich(&pillar.name).strong())
                                            .selected(expanded),
                                    )
                                    .clicked()
                                {
                                    if expanded {
                                        self.experience.expanded.remove(&id);
                                    } else {
                                        self.experience.expanded.insert(id);
                                    }
                                }
                                if ui
                                    .add_enabled_ui(!self.focus_available(), |ui| {
                                        icons::only(ui, Icon::Play, "Study this subject")
                                    })
                                    .inner
                                    .clicked()
                                {
                                    self.focus_plan(id, entry.planned_minutes);
                                }
                                if icons::only(
                                    ui,
                                    if entry.done { Icon::Undo } else { Icon::Done },
                                    if entry.done {
                                        "Reopen subject"
                                    } else {
                                        "Mark subject done"
                                    },
                                )
                                .clicked()
                                {
                                    self.set_interest(
                                        day,
                                        id,
                                        model::DailyInterest {
                                            done: !entry.done,
                                            ..entry
                                        },
                                    );
                                }
                            });
                            let description = if entry.planned_minutes > 0 {
                                locale::message(
                                    "{} studied / {} planned",
                                    &[
                                        &model::duration(actual),
                                        &model::duration(f64::from(entry.planned_minutes) * 60.0),
                                    ],
                                )
                            } else {
                                locale::message(
                                    "{} studied · Flexible duration",
                                    &[&model::duration(actual)],
                                )
                            };
                            ui.label(locale::rich(description).small().weak());
                            if entry.planned_minutes > 0 {
                                ui.add(
                                    egui::ProgressBar::new(
                                        (actual / (f64::from(entry.planned_minutes) * 60.0))
                                            .min(1.0)
                                            as f32,
                                    )
                                    .desired_height(5.0)
                                    .fill(widgets::pillar_color(&pillar)),
                                );
                            }
                            ui.label(
                                locale::rich(locale::message(
                                    "{} open tasks · {}",
                                    &[
                                        &open,
                                        &locale::translate(if entry.done {
                                            "Done"
                                        } else {
                                            "Planned"
                                        }),
                                    ],
                                ))
                                .small()
                                .weak(),
                            );
                            if expanded {
                                ui.separator();
                                let mut minutes = entry.planned_minutes;
                                widgets::minutes(
                                    ui,
                                    "Planned minutes (0 = flexible)",
                                    &mut minutes,
                                    0..=1440,
                                );
                                if minutes != entry.planned_minutes {
                                    self.set_interest(
                                        day,
                                        id,
                                        model::DailyInterest {
                                            planned_minutes: minutes,
                                            ..entry
                                        },
                                    );
                                }
                                locale::row(ui, true, |ui| {
                                    if ui
                                        .add_enabled_ui(position > 0, |ui| {
                                            icons::action(ui, Icon::Previous, "Move up")
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        let mut order = order.to_vec();
                                        order.swap(position, position - 1);
                                        self.commit(|d| {
                                            d.workspace.plan_order.insert(day, order);
                                        });
                                    }
                                    if ui
                                        .add_enabled_ui(position + 1 < order.len(), |ui| {
                                            icons::action(ui, Icon::Next, "Move down")
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        let mut order = order.to_vec();
                                        order.swap(position, position + 1);
                                        self.commit(|d| {
                                            d.workspace.plan_order.insert(day, order);
                                        });
                                    }
                                    if icons::only(ui, Icon::Close, "Remove from today's plan")
                                        .clicked()
                                    {
                                        self.set_interest(
                                            day,
                                            id,
                                            model::DailyInterest {
                                                selected: false,
                                                ..entry
                                            },
                                        );
                                    }
                                });
                                if !pillar.description.is_empty() {
                                    ui.label(locale::rich(&pillar.description).small().weak());
                                }
                                for task in tasks {
                                    ui.push_id(task.id, |ui| {
                                        locale::row(ui, true, |ui| {
                                            let mut done = task.status == TaskStatus::Completed;
                                            if widgets::checkbox(ui, &mut done, &task.title)
                                                .changed()
                                            {
                                                self.commit(|d| {
                                                    if let Some(t) =
                                                        d.tasks.iter_mut().find(|t| t.id == task.id)
                                                    {
                                                        t.status = if done {
                                                            TaskStatus::Completed
                                                        } else {
                                                            TaskStatus::ToDo
                                                        };
                                                    }
                                                });
                                            }
                                            if ui
                                                .add_enabled_ui(
                                                    !self.focus_available() && !done,
                                                    |ui| {
                                                        icons::only(
                                                            ui,
                                                            Icon::Play,
                                                            "Study this task",
                                                        )
                                                    },
                                                )
                                                .inner
                                                .clicked()
                                            {
                                                self.focus_plan(id, entry.planned_minutes);
                                                self.focus.task = Some(task.id);
                                                self.focus.intention = task.title.clone();
                                            }
                                            if icons::only(ui, Icon::Edit, "Edit task").clicked() {
                                                self.dialog =
                                                    Some(Dialog::task(id, Some(task.clone())));
                                            }
                                        });
                                        if task.due.is_some() {
                                            ui.label(
                                                locale::rich(widgets::due_label(task.due, day))
                                                    .small()
                                                    .weak(),
                                            );
                                        }
                                    });
                                }
                                if icons::action(ui, Icon::Add, "Add task").clicked() {
                                    self.dialog = Some(Dialog::task(id, None));
                                }
                            }
                        });
                });
            }
        });
    }

    fn deadlines_ui(&mut self, ui: &mut Ui, today: NaiveDate) {
        let mut tasks: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|t| {
                t.status != TaskStatus::Completed
                    && t.due.is_some()
                    && self.data.pillar(t.pillar_id).is_some_and(|p| !p.archived)
            })
            .cloned()
            .collect();
        tasks.sort_by_key(|t| (t.due, t.title.clone()));
        widgets::card(ui, |ui| {
            widgets::title(ui, "Upcoming deadlines");
            if tasks.is_empty() {
                ui.label(locale::rich("No upcoming deadlines.").weak());
            }
            let count = if self.experience.all_deadlines {
                tasks.len()
            } else {
                4
            };
            for task in tasks.iter().take(count) {
                ui.add_space(8.0);
                ui.separator();
                let subject = self.data.pillar(task.pillar_id).unwrap();
                locale::row(ui, true, |ui| {
                    widgets::subject_dot(ui, subject);
                    if ui.link(locale::user_text(&task.title)).clicked() {
                        self.dialog = Some(Dialog::task(task.pillar_id, Some(task.clone())));
                    }
                });
                ui.label(
                    locale::rich(self.data.pillar_name(task.pillar_id))
                        .small()
                        .weak(),
                );
                ui.label(locale::rich(widgets::due_label(task.due, today)).small());
                if let Some(due) = task.due {
                    let days = (due - today).num_days();
                    if days > 0 {
                        ui.label(
                            locale::rich(locale::message("{} days left", &[&days]))
                                .small()
                                .weak(),
                        );
                    } else if days < 0 {
                        ui.label(
                            locale::rich(locale::message("{} days overdue", &[&(-days)]))
                                .small()
                                .weak(),
                        );
                    }
                }
            }
            if tasks.len() > 4
                && icons::action(
                    ui,
                    Icon::Next,
                    if self.experience.all_deadlines {
                        "Show fewer"
                    } else {
                        "View all"
                    },
                )
                .clicked()
            {
                self.experience.all_deadlines = !self.experience.all_deadlines;
            }
        });
    }

    fn daily_distribution(&mut self, ui: &mut Ui, totals: &HashMap<Id, f64>) {
        widgets::card(ui, |ui| {
            widgets::title(ui, "Today's study distribution");
            let total: f64 = totals.values().sum();
            ui.label(locale::rich(model::duration(total)).strong());
            if total <= 0.0 {
                ui.label(locale::rich("No study time logged today.").weak());
                return;
            }
            let mut rows: Vec<_> = totals.iter().filter(|(_, v)| **v > 0.0).collect();
            rows.sort_by(|a, b| b.1.total_cmp(a.1));
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 18.0), egui::Sense::hover());
            let mut offset = 0.0;
            for (&id, &seconds) in rows {
                let Some(p) = self.data.pillar(id) else {
                    continue;
                };
                let color = widgets::pillar_color(p);
                let width = rect.width() * (seconds / total) as f32;
                let left = if locale::rtl() {
                    rect.right() - offset - width
                } else {
                    rect.left() + offset
                };
                let segment = egui::Rect::from_min_size(
                    egui::pos2(left, rect.top()),
                    vec2(width, rect.height()),
                );
                ui.painter().rect_filled(segment, 2, color);
                offset += width;
                if ui
                    .interact(segment, ui.id().with(id), egui::Sense::click())
                    .on_hover_text(locale::user_text(format!(
                        "{} · {} · {:.1}%",
                        p.name,
                        model::clock(seconds),
                        seconds / total * 100.0
                    )))
                    .clicked()
                {
                    self.experience.expanded.insert(id);
                }
                locale::row(ui, true, |ui| {
                    widgets::subject_dot(ui, p);
                    ui.label(locale::user_text(&p.name));
                    ui.label(locale::rich(model::duration(seconds)).small().weak());
                });
            }
        });
    }

    fn today_timeline(&mut self, ui: &mut Ui, today: NaiveDate) {
        let (start, end) = model::day_range(today);
        let now = model::now();
        let mut rows = Vec::new();
        let mut sessions = self.experience.timeline_sessions.clone();
        if let Some(c) = &self.clock {
            sessions.push(c.snapshot().session);
        }
        for s in sessions {
            let seconds = s.between(start, end);
            if seconds <= 0.0 {
                continue;
            }
            let name = self.data.pillar_name(s.pillar_id).to_owned();
            let color = self
                .data
                .pillar(s.pillar_id)
                .map(widgets::pillar_color)
                .unwrap_or(Color32::GRAY);
            let detail = if !s.intention.is_empty() {
                s.intention.clone()
            } else {
                self.data.task_name(&s).to_owned()
            };
            let active = self
                .clock
                .as_ref()
                .is_some_and(|c| c.pending.session.id == s.id);
            rows.push((
                s.start.max(start),
                s.end.min(end),
                name,
                detail,
                seconds,
                color,
                if active { None } else { Some(s.id) },
                false,
                active,
            ));
        }
        for b in &self.data.breaks {
            let a = b.start.max(start);
            let z = b.end.min(end).min(now);
            if z <= a {
                continue;
            }
            rows.push((
                a,
                z,
                locale::text("Break"),
                String::new(),
                model::seconds_between(a, z),
                ui.visuals().weak_text_color(),
                Some(b.id),
                true,
                false,
            ));
        }
        rows.sort_by_key(|r| r.0);
        widgets::card(ui, |ui| {
            widgets::title(ui, "Today's activity");
            if rows.is_empty() {
                ui.label(locale::rich("No recorded activity today.").weak());
            }
            for (start, end, name, detail, seconds, color, id, rest, active) in rows {
                ui.add_space(8.0);
                locale::row(ui, true, |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 18.0), egui::Sense::hover());
                    Icon::Book.paint(ui, rect.center(), 14.0, color);
                    if let Some(id) = id {
                        if ui.link(locale::user_text(&name)).clicked() {
                            self.dialog = Some(if rest {
                                Dialog::BreakDetails(id)
                            } else {
                                Dialog::Details(id)
                            });
                        }
                    } else {
                        ui.label(locale::rich(&name).strong());
                    }
                    ui.label(locale::rich(model::duration(seconds)).small().weak());
                    if active {
                        ui.label(locale::rich("In progress").small());
                    }
                });
                ui.label(
                    locale::rich(format!(
                        "{} – {}",
                        time_label(start, self.data.preferences.time_format),
                        time_label(end, self.data.preferences.time_format)
                    ))
                    .small()
                    .weak(),
                );
                if !detail.is_empty() {
                    ui.label(locale::rich(detail).small().weak());
                }
            }
            if icons::action(ui, Icon::Calendar, "View Calendar").clicked() {
                self.activity_day = today;
                self.go(Screen::Activity);
            }
        });
    }
}
