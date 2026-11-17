use crate::locale;

use std::path::{Path, PathBuf};

use eframe::egui::{self, Button, Stroke, TextStyle, Ui, Vec2};

use crate::{
    app::{FileAction, Screen, StudyApp},
    editors::{Confirmation, Dialog},
    icons::{self, Icon},
    model::{self, Id, Pillar, StudyTask, TaskStatus},
    widgets,
};

enum WorkspaceAction {
    Focus(Id),
    Edit(Id),
    Status(Id, TaskStatus),
    Remove(Id),
    Link,
    Folder,
    File,
}

impl StudyApp {
    fn subject_resources_ui(&mut self, ui: &mut Ui, pillar: &Pillar) {
        let folder_action = folder_ui(ui, pillar);
        let mut task_action = None;
        widgets::card(ui, |ui| {
            egui::CollapsingHeader::new(locale::text("Tasks"))
                .id_salt(pillar.id)
                .show(ui, |ui| {
                    locale::row(ui, true, |ui| {
                        if widgets::primary_icon(ui, Icon::Add, "Add task").clicked() {
                            self.dialog = Some(Dialog::task(pillar.id, None));
                        }
                        ui.selectable_value(
                            &mut self.completed_tasks,
                            false,
                            locale::text("Active"),
                        );
                        ui.selectable_value(
                            &mut self.completed_tasks,
                            true,
                            locale::text("Completed"),
                        );
                    });
                    let mut tasks: Vec<_> = self
                        .data
                        .tasks
                        .iter()
                        .filter(|task| {
                            task.pillar_id == pillar.id
                                && (task.status == TaskStatus::Completed) == self.completed_tasks
                        })
                        .collect();
                    tasks.sort_by_key(|task| {
                        (
                            task.due.is_none(),
                            task.due,
                            std::cmp::Reverse(task.priority as u8),
                            task.title.to_lowercase(),
                        )
                    });
                    if tasks.is_empty() {
                        ui.label(locale::text(if self.completed_tasks {
                            "No completed tasks."
                        } else {
                            "No open tasks."
                        }));
                    }
                    for task in tasks {
                        if let Some(action) = task_ui(ui, task) {
                            task_action = Some(action);
                        }
                    }
                });
        });
        if let Some(action) = task_action.or(folder_action) {
            match action {
                WorkspaceAction::Focus(id) => self.focus_pillar(pillar.id, Some(id)),
                WorkspaceAction::Edit(id) => {
                    if let Some(task) = self.data.tasks.iter().find(|t| t.id == id) {
                        self.dialog = Some(Dialog::task(pillar.id, Some(task.clone())));
                    }
                }
                WorkspaceAction::Status(id, status) => {
                    if self.commit(|data| {
                        if let Some(task) = data.tasks.iter_mut().find(|t| t.id == id) {
                            task.status = status;
                        }
                    }) {
                        self.notice(if status == TaskStatus::Completed {
                            "Task completed."
                        } else {
                            "Task reopened."
                        });
                    }
                }
                WorkspaceAction::Remove(id) => {
                    self.dialog = Some(Dialog::confirm(Confirmation::Task(id)))
                }
                WorkspaceAction::Link => self.file(FileAction::Folder(pillar.id), ui.ctx()),
                WorkspaceAction::Folder | WorkspaceAction::File => {
                    let path = PathBuf::from(&pillar.folder);
                    if !path.is_dir() {
                        self.file(FileAction::Folder(pillar.id), ui.ctx());
                    } else if matches!(action, WorkspaceAction::Folder) {
                        self.open_path(path);
                    } else {
                        self.file(FileAction::OpenFile(pillar.id), ui.ctx());
                    }
                }
            }
        }
    }

    pub fn roadmap_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "Subjects",
            "Organize your classes, projects, and topics.",
        );
        locale::row(ui, true, |ui| {
            if widgets::primary_icon(ui, Icon::Add, "Add subject").clicked() {
                self.dialog = Some(Dialog::pillar(
                    None,
                    Screen::Roadmap,
                    self.data.pillars.len(),
                ));
            }
            ui.selectable_value(
                &mut self.archived_pillars,
                false,
                locale::text("Active subjects"),
            );
            ui.selectable_value(
                &mut self.archived_pillars,
                true,
                locale::text("Archived subjects"),
            );
        });
        ui.add_space(6.0);
        let mut pillars: Vec<_> = self
            .data
            .pillars
            .iter()
            .filter(|p| p.archived == self.archived_pillars)
            .collect();
        pillars.sort_by_key(|p| p.name.to_lowercase());
        if pillars.is_empty() {
            widgets::card(ui, |ui| {
                if self.archived_pillars {
                    widgets::title(ui, "No archived subjects");
                } else {
                    widgets::title(ui, "Your subjects start here");
                    ui.label(locale::text(
                        "Add a subject to organize study time by subject.",
                    ));
                }
            });
            return;
        }
        widgets::search_field(ui, "Find a subject", &mut self.subject_search);
        let query = self.subject_search.trim().to_lowercase();
        let shown: Vec<_> = pillars
            .into_iter()
            .filter(|pillar| {
                pillar.name.to_lowercase().contains(&query)
                    || pillar.description.to_lowercase().contains(&query)
            })
            .collect();
        if shown.is_empty() {
            ui.label(locale::text("No subjects match your search."));
            if icons::only(ui, Icon::Close, "Clear search").clicked() {
                self.subject_search.clear();
            }
            return;
        }
        if !shown.iter().any(|p| Some(p.id) == self.roadmap_pillar) {
            self.roadmap_pillar = Some(shown[0].id);
        }
        let totals: std::collections::HashMap<_, _> = self
            .data
            .subject_totals(None)
            .into_iter()
            .map(|(pillar, seconds)| (pillar.id, seconds))
            .collect();
        let ids: Vec<_> = shown.into_iter().map(|pillar| pillar.id).collect();
        widgets::adaptive_panels(ui, 1000.0, 0.56, |ui, left| {
            if left {
                self.subject_tiles(ui, &ids, &totals);
            } else {
                self.selected_subject(ui);
            }
        });
    }

    fn subject_tiles(
        &mut self,
        ui: &mut Ui,
        subjects: &[Id],
        totals: &std::collections::HashMap<Id, f64>,
    ) {
        let columns = ((ui.available_width() + 10.0) / 246.0)
            .floor()
            .clamp(1.0, subjects.len().clamp(1, 3) as f32) as usize;
        for row in subjects.chunks(columns) {
            ui.columns(columns, |cells| {
                for (cell, id) in cells.iter_mut().zip(row) {
                    let Some(pillar) = self.data.pillar(*id) else {
                        continue;
                    };
                    let selected = Some(pillar.id) == self.roadmap_pillar;
                    let total = totals.get(&pillar.id).copied().unwrap_or(0.0);
                    if subject_tile(cell, pillar, selected, total) {
                        self.roadmap_pillar = Some(pillar.id);
                        self.completed_tasks = false;
                    }
                }
            });
        }
    }

    fn selected_subject(&mut self, ui: &mut Ui) {
        let Some(pillar) = self
            .roadmap_pillar
            .and_then(|id| self.data.pillar(id))
            .cloned()
        else {
            return;
        };
        self.pillar_details_ui(ui, &pillar);
        if !pillar.archived {
            self.subject_resources_ui(ui, &pillar);
        }
    }

    fn pillar_details_ui(&mut self, ui: &mut Ui, pillar: &Pillar) {
        widgets::card(ui, |ui| {
            widgets::title(ui, &pillar.name);
            if !pillar.description.is_empty() {
                ui.label(locale::user_text(&pillar.description));
            }
            locale::row(ui, true, |ui| {
                if pillar.archived {
                    if widgets::primary_icon(ui, Icon::Restore, "Restore subject").clicked()
                        && self.commit(|data| {
                            if let Some(item) = data.pillars.iter_mut().find(|p| p.id == pillar.id)
                            {
                                item.archived = false;
                            }
                        })
                    {
                        self.archived_pillars = false;
                        self.notice("Subject restored.");
                    }
                } else {
                    if widgets::primary_icon(ui, Icon::Play, "Study this subject").clicked() {
                        self.focus_pillar(pillar.id, None);
                    }
                    if icons::only(ui, Icon::Edit, "Edit subject").clicked() {
                        self.dialog = Some(Dialog::pillar(
                            Some(pillar.clone()),
                            Screen::Roadmap,
                            self.data.pillars.len(),
                        ));
                    }
                    if icons::action(ui, Icon::Archive, "Archive subject").clicked() {
                        if self
                            .data
                            .pending
                            .as_ref()
                            .is_some_and(|p| p.session.pillar_id == pillar.id)
                        {
                            self.error(
                                "Finish or discard this subject’s focus session before archiving.",
                            );
                        } else {
                            self.dialog = Some(Dialog::confirm(Confirmation::Archive(pillar.id)));
                        }
                    }
                }
            });
        });
    }
}

fn subject_tile(ui: &mut Ui, pillar: &Pillar, selected: bool, total: f64) -> bool {
    ui.push_id(pillar.id, |ui| {
        let mut text = egui::text::LayoutJob::default();
        let mut title = TextStyle::Heading.resolve(ui.style());
        title.size = 17.0;
        text.append(
            &pillar.name,
            0.0,
            egui::TextFormat::simple(title, ui.visuals().text_color()),
        );
        let detail = format!(
            "\n{}{}",
            locale::message("{} studied", &[&model::duration(total)]),
            if pillar.folder.is_empty() {
                ""
            } else {
                locale::translate(" · Folder linked")
            },
        );
        text.append(
            &detail,
            0.0,
            egui::TextFormat::simple(
                TextStyle::Small.resolve(ui.style()),
                ui.visuals().weak_text_color(),
            ),
        );
        let border = if selected {
            ui.visuals().hyperlink_color
        } else {
            ui.visuals().window_stroke.color
        };
        let response = ui
            .scope(|ui| {
                let surface = ui.visuals().window_fill;
                let window_stroke = ui.visuals().window_stroke;
                let visuals = &mut ui.visuals_mut().widgets;
                visuals.inactive.weak_bg_fill = surface;
                visuals.inactive.bg_stroke = if selected {
                    Stroke::new(2.0_f32, border)
                } else {
                    window_stroke
                };
                ui.add(
                    Button::new(text)
                        .right_text("")
                        .min_size(Vec2::new(ui.available_width(), 80.0))
                        .corner_radius(widgets::CARD_RADIUS)
                        .wrap(),
                )
            })
            .inner
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let marker = egui::Rect::from_center_size(
            response.rect.left_center() + Vec2::new(5.0, 0.0),
            Vec2::new(3.0, 28.0),
        );
        ui.painter()
            .rect_filled(marker, 2, widgets::pillar_color(pillar));
        response.clicked()
    })
    .inner
}

fn task_ui(ui: &mut Ui, task: &StudyTask) -> Option<WorkspaceAction> {
    ui.push_id(task.id, |ui| {
        ui.separator();
        ui.strong(locale::user_text(&task.title));
        let today = model::today();
        locale::row(ui, true, |ui| {
            ui.label(locale::rich(task.status.label()).small());
            ui.label(
                locale::rich(locale::message("{} priority", &[&(task.priority.label())]))
                    .small()
                    .weak(),
            );
            let due = locale::rich(widgets::due_label(task.due, today)).small();
            ui.label(if task.due.is_some_and(|d| d <= today) {
                due.color(ui.visuals().error_fg_color).strong()
            } else {
                due.weak()
            });
        });
        if !task.description.is_empty() {
            ui.label(locale::user_text(&task.description));
        }
        if !task.notes.is_empty() {
            ui.label(locale::rich(locale::message("Notes · {}", &[&(task.notes)])).weak());
        }
        let mut action = None;
        locale::row(ui, true, |ui| {
            if task.status == TaskStatus::Completed {
                if icons::only(ui, Icon::Undo, "Reopen").clicked() {
                    action = Some(WorkspaceAction::Status(task.id, TaskStatus::ToDo));
                }
            } else {
                if icons::action(ui, Icon::Play, "Study this task").clicked() {
                    action = Some(WorkspaceAction::Focus(task.id));
                }
                if icons::only(ui, Icon::Done, "Mark done").clicked() {
                    action = Some(WorkspaceAction::Status(task.id, TaskStatus::Completed));
                }
            }
            if icons::only(ui, Icon::Edit, "Edit task").clicked() {
                action = Some(WorkspaceAction::Edit(task.id));
            }
            if icons::only(ui, Icon::Delete, "Remove task").clicked() {
                action = Some(WorkspaceAction::Remove(task.id));
            }
        });
        action
    })
    .inner
}

fn folder_ui(ui: &mut Ui, pillar: &Pillar) -> Option<WorkspaceAction> {
    widgets::card(ui, |ui| {
        widgets::title(ui, "Linked folder");
        let linked = !pillar.folder.is_empty();
        let exists = linked && Path::new(&pillar.folder).is_dir();
        if linked {
            ui.label(locale::user_text(&pillar.folder));
            ui.label(locale::text(if exists {
                "Folder available"
            } else {
                "Folder unavailable · Relink to continue"
            }));
        } else {
            ui.label(locale::text(
                "Link the folder where you keep this subject’s files.",
            ));
        }
        let mut action = None;
        locale::row(ui, true, |ui| {
            let label = if linked {
                "Relink folder"
            } else {
                "Link folder"
            };
            if icons::action(ui, Icon::LinkFolder, label).clicked() {
                action = Some(WorkspaceAction::Link);
            }
            if exists {
                if icons::action(ui, Icon::Folder, "Open folder").clicked() {
                    action = Some(WorkspaceAction::Folder);
                }
                if icons::action(ui, Icon::File, "Open a file").clicked() {
                    action = Some(WorkspaceAction::File);
                }
            }
        });
        action
    })
}
