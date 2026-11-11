use std::collections::HashMap;

use eframe::egui::{Color32, Frame, Margin, RichText, Stroke, Ui, Vec2};

use crate::{
    app::{Screen, StudyApp},
    model::{self, DailyInterest, Id, TaskStatus},
    widgets::{self, FEATURE_RADIUS},
};

impl StudyApp {
    pub fn dashboard_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "YOUR LEARNING SPACE",
            "Dashboard",
            "Make time for what you want to learn.",
        );
        let needs_pillar = self.data.pillars.iter().all(|p| p.archived);
        let resume = self.clock.is_some() || self.rest.is_some() || self.data.pending.is_some();
        let accent = widgets::accent(ui);
        let colors = self.data.preferences.palette.colors();
        let width = ui.available_width();
        Frame::new()
            .fill(colors.hero)
            .corner_radius(FEATURE_RADIUS)
            .inner_margin(Margin::symmetric(22, 18))
            .show(ui, |ui| {
                ui.set_min_width((width - 44.0).max(0.0));
                ui.set_min_height(130.0);
                ui.label(
                    RichText::new("FOCUS STUDIO")
                        .size(11.0)
                        .strong()
                        .color(colors.on_dark),
                );
                ui.label(
                    RichText::new("Ready to study?")
                        .size(29.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                let detail = if needs_pillar {
                    "Create your first pillar, then start a session in it."
                } else {
                    "Give the next block of time a purpose."
                };
                ui.label(RichText::new(detail).color(colors.on_dark));
                ui.add_space(4.0);
                let label = if resume {
                    "Return to focus"
                } else {
                    "Start focus session"
                };
                if widgets::primary(ui, label).clicked() {
                    self.go(Screen::Focus);
                }
                if width > 515.0 {
                    let corner = ui.min_rect().right_center() - Vec2::new(79.0, 0.0);
                    let strokes = colors.on_dark.gamma_multiply(0.44);
                    let painter = ui.painter();
                    for (i, radius) in [22.0, 37.0, 52.0, 66.0].into_iter().enumerate() {
                        painter.circle_stroke(
                            corner,
                            radius,
                            Stroke::new(1.0_f32, if i == 1 { accent } else { strokes }),
                        );
                    }
                    for delta in [Vec2::new(79.0, 0.0), Vec2::new(0.0, 68.0)] {
                        painter.line_segment(
                            [corner - delta, corner + delta],
                            Stroke::new(1.0_f32, strokes),
                        );
                    }
                    painter.circle_filled(corner, 10.0, accent);
                    painter.circle_filled(corner + Vec2::new(36.0, -38.0), 4.5, colors.on_dark);
                    painter.circle_filled(corner + Vec2::new(-48.0, 23.0), 3.2, accent);
                }
            });
        ui.add_space(7.0);

        let today = model::today();
        self.interests_ui(ui, today);
        ui.add_space(7.0);
        let week = model::week_start(today, self.data.preferences.week_start);
        let daily = self.data.day_total(today);
        let weekly = self.data.total(
            model::day_start(week),
            model::day_start(model::add_days(week, 7)),
        );
        let lifetime: f64 = self.data.sessions.iter().map(|s| s.seconds()).sum();
        let week_end = model::add_days(week, 6);
        let range = format!("{} – {}", week.format("%d %b"), week_end.format("%d %b"));
        let stats = [
            ("TODAY", daily, "Study time today"),
            ("THIS WEEK", weekly, range.as_str()),
            ("ALL TIME", lifetime, "Across all pillars"),
        ];
        if ui.available_width() >= 485.0 {
            ui.columns(3, |cols| {
                for (col, (label, seconds, note)) in cols.iter_mut().zip(stats) {
                    metric(col, label, seconds, note);
                }
            });
        } else {
            for (label, seconds, note) in stats {
                metric(ui, label, seconds, note);
            }
        }
        ui.add_space(7.0);
        let count = self.data.sessions.len();
        let longest = self
            .data
            .sessions
            .iter()
            .map(|s| s.seconds())
            .fold(0.0, f64::max);
        widgets::two(
            ui,
            |ui| {
                widgets::card(ui, |ui| {
                    widgets::title(ui, "Study targets");
                    widgets::target(
                        ui,
                        "Today",
                        daily,
                        self.data.settings.day_minutes[model::day_index(today)],
                    );
                    widgets::target(ui, "This week", weekly, self.data.settings.weekly_minutes);
                })
            },
            |ui| {
                widgets::card(ui, |ui| {
                    widgets::title(ui, "Study record");
                    let records = [
                        (self.data.days_studied().to_string(), "Days studied"),
                        (count.to_string(), "Completed sessions"),
                        (
                            model::duration(if count > 0 {
                                lifetime / count as f64
                            } else {
                                0.0
                            }),
                            "Average session",
                        ),
                        (model::duration(longest), "Longest session"),
                    ];
                    ui.columns(2, |cols| {
                        for (index, (value, label)) in records.into_iter().enumerate() {
                            cols[index % 2].label(RichText::new(value).size(18.0).strong());
                            cols[index % 2].label(RichText::new(label).small().weak());
                        }
                    });
                })
            },
        );
        ui.add_space(7.0);

        let mut due: Vec<_> = self
            .data
            .tasks
            .iter()
            .filter(|task| {
                task.status != TaskStatus::Completed
                    && task.due.is_some_and(|d| d <= today)
                    && self
                        .data
                        .pillar(task.pillar_id)
                        .is_some_and(|p| !p.archived)
            })
            .collect();
        due.sort_by_key(|task| (task.due, std::cmp::Reverse(task.priority as u8)));
        let mut jump = None;
        widgets::two(
            ui,
            |ui| {
                widgets::card(ui, |ui| {
                    widgets::title(ui, "Due now");
                    ui.label(RichText::new("Due today or overdue").small().weak());
                    if due.is_empty() {
                        ui.label("You’re all caught up.");
                    }
                    for task in due {
                        if ui.button(&task.title).clicked() {
                            jump = Some(task.pillar_id);
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                widgets::due_label(task.due, today),
                                self.data.pillar_name(task.pillar_id)
                            ))
                            .small(),
                        );
                    }
                })
            },
            |ui| {
                widgets::card(ui, |ui| {
                    widgets::title(ui, "Time by pillar");
                    ui.label(RichText::new("All-time study time").small().weak());
                    let mut totals: HashMap<Id, f64> = HashMap::new();
                    for session in &self.data.sessions {
                        *totals.entry(session.pillar_id).or_default() += session.seconds();
                    }
                    let mut totals: Vec<_> = totals.into_iter().collect();
                    totals.sort_by(|a, b| b.1.total_cmp(&a.1));
                    if totals.is_empty() {
                        ui.label("Your first session will appear here.");
                    }
                    for (id, seconds) in totals {
                        let Some(pillar) = self.data.pillar(id) else {
                            continue;
                        };
                        ui.label(format!(
                            "{}{} · {}",
                            pillar.name,
                            if pillar.archived { " (archived)" } else { "" },
                            model::duration(seconds)
                        ));
                        widgets::meter(ui, seconds / lifetime, widgets::pillar_color(pillar));
                    }
                })
            },
        );
        if let Some(id) = jump {
            self.workspace_pillar = Some(id);
            self.completed_tasks = false;
            self.go(Screen::Workspace);
        }
    }

    fn interests_ui(&mut self, ui: &mut Ui, day: chrono::NaiveDate) {
        let mut pillars: Vec<_> = self
            .data
            .pillars
            .iter()
            .filter(|pillar| !pillar.archived)
            .collect();
        pillars.sort_by_key(|pillar| pillar.name.to_lowercase());
        let interests = self.data.daily_interests.get(&day);
        let mut selected: Vec<_> = pillars
            .iter()
            .filter_map(|&pillar| {
                interests
                    .and_then(|entries| entries.get(&pillar.id))
                    .filter(|interest| interest.selected)
                    .map(|interest| (pillar, interest.done))
            })
            .collect();
        selected.sort_by_key(|(_, done)| *done);

        let mut update = None;
        let mut focus = None;
        widgets::card(ui, |ui| {
            widgets::overline(ui, "TODAY’S PLAN");
            widgets::title(ui, "Today’s Interests");
            if pillars.is_empty() {
                ui.label("Create a pillar to choose what you want to study today.");
                return;
            }
            if selected.is_empty() {
                ui.label("Choose one or more pillars to focus on today.");
            } else {
                let done = selected.iter().filter(|(_, done)| *done).count();
                ui.label(
                    RichText::new(format!("{} pending · {done} done", selected.len() - done))
                        .weak(),
                );
            }
            for (pillar, done) in selected {
                ui.push_id(pillar.id, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let (dot, _) =
                            ui.allocate_exact_size(Vec2::splat(10.0), eframe::egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            4.0,
                            widgets::pillar_color(pillar),
                        );
                        let label = RichText::new(&pillar.name).strong();
                        let label = if done { label.strikethrough() } else { label };
                        if ui
                            .button(label)
                            .on_hover_text("Open the focus timer for this pillar")
                            .clicked()
                        {
                            focus = Some(pillar.id);
                        }
                        if done {
                            ui.label(
                                RichText::new("Done")
                                    .small()
                                    .color(ui.visuals().hyperlink_color)
                                    .strong(),
                            );
                        } else {
                            ui.label(RichText::new("Pending").small().weak());
                        }
                        let label = if done { "Undo done" } else { "Mark as Done" };
                        if ui
                            .button(label)
                            .on_hover_text(format!("{label} · {}", pillar.name))
                            .clicked()
                        {
                            update = Some((
                                pillar.id,
                                DailyInterest {
                                    selected: true,
                                    done: !done,
                                },
                            ));
                        }
                    });
                });
            }
            eframe::egui::CollapsingHeader::new("Choose pillars")
                .id_salt(("daily-interest-picker", day))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for pillar in pillars {
                            let original = interests
                                .and_then(|entries| entries.get(&pillar.id))
                                .copied();
                            let mut checked = original.is_some_and(|interest| interest.selected);
                            if ui.checkbox(&mut checked, &pillar.name).changed() {
                                update = Some((
                                    pillar.id,
                                    DailyInterest {
                                        selected: checked,
                                        done: original.is_some_and(|interest| interest.done),
                                    },
                                ));
                            }
                        }
                    });
                });
        });
        if let Some((id, interest)) = update {
            self.set_interest(day, id, interest);
        }
        if let Some(id) = focus {
            self.focus_pillar(id, None);
        }
    }
}

fn metric(ui: &mut Ui, label: &str, seconds: f64, note: &str) {
    widgets::card(ui, |ui| {
        widgets::overline(ui, label);
        ui.label(RichText::new(model::duration(seconds)).size(26.0).strong());
        ui.label(RichText::new(note).small().weak());
    });
}
