use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText, Ui, Vec2};

use crate::{
    app::{FileAction, Screen, StudyApp},
    editors::{Confirmation, Dialog},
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
    pub fn workspace_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "TASKS & FILES",
            "Workspace",
            "Keep your next steps and local files together.",
        );
        let mut pillars: Vec<_> = self.data.pillars.iter().filter(|p| !p.archived).collect();
        pillars.sort_by_key(|p| p.name.to_lowercase());
        if pillars.is_empty() {
            self.empty_workspace(ui);
            return;
        }
        if !pillars.iter().any(|p| Some(p.id) == self.workspace_pillar) {
            self.workspace_pillar = Some(pillars[0].id);
        }
        let options: Vec<_> = pillars.iter().map(|p| Some(p.id)).collect();
        widgets::select(
            ui,
            "workspace-pillar",
            "Workspace pillar",
            &mut self.workspace_pillar,
            &options,
            |id| {
                id.map_or("Select a pillar", |id| self.data.pillar_name(id))
                    .into()
            },
        );
        let Some(pillar) = self
            .workspace_pillar
            .and_then(|id| self.data.pillar(id))
            .cloned()
        else {
            return;
        };
        if widgets::primary(ui, "Add task").clicked() {
            self.dialog = Some(Dialog::task(pillar.id, None));
        }
        ui.add_space(7.0);

        let mut task_action = None;
        let mut folder_action = None;
        widgets::two(
            ui,
            |ui| {
                widgets::card(ui, |ui| {
                    widgets::overline(ui, "TASK BOARD");
                    widgets::title(ui, &pillar.name);
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut self.completed_tasks, false, "Active tasks");
                        ui.selectable_value(&mut self.completed_tasks, true, "Completed tasks");
                    });
                    let mut tasks: Vec<_> = self
                        .data
                        .tasks
                        .iter()
                        .filter(|t| {
                            t.pillar_id == pillar.id
                                && (t.status == TaskStatus::Completed) == self.completed_tasks
                        })
                        .collect();
                    tasks.sort_by_key(|t| {
                        (
                            t.due.is_none(),
                            t.due,
                            std::cmp::Reverse(t.priority as u8),
                            t.title.to_lowercase(),
                        )
                    });
                    if tasks.is_empty() {
                        ui.label(if self.completed_tasks {
                            "Completed tasks will appear here."
                        } else {
                            "Add a task to give this pillar a clear next step."
                        });
                    }
                    for task in tasks {
                        if let Some(action) = task_ui(ui, task) {
                            task_action = Some(action);
                        }
                    }
                });
            },
            |ui| {
                folder_action = folder_ui(ui, &pillar);
            },
        );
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

    fn empty_workspace(&mut self, ui: &mut Ui) {
        widgets::card(ui, |ui| {
            widgets::title(ui, "Start with a pillar");
            ui.label("Create a pillar to organize its tasks and files.");
            ui.horizontal_wrapped(|ui| {
                if widgets::primary(ui, "Add pillar").clicked() {
                    self.dialog = Some(Dialog::pillar(
                        None,
                        Screen::Workspace,
                        self.data.pillars.len(),
                    ));
                }
                if ui.button("Open Roadmap").clicked() {
                    self.go(Screen::Roadmap);
                }
            });
        });
    }

    pub fn roadmap_ui(&mut self, ui: &mut Ui) {
        widgets::heading(
            ui,
            "LEARNING PILLARS",
            "Roadmap",
            "Manage the subjects you want to learn and see your study time.",
        );
        ui.horizontal_wrapped(|ui| {
            if widgets::primary(ui, "Add pillar").clicked() {
                self.dialog = Some(Dialog::pillar(
                    None,
                    Screen::Roadmap,
                    self.data.pillars.len(),
                ));
            }
            ui.selectable_value(&mut self.archived_pillars, false, "Active pillars");
            ui.selectable_value(&mut self.archived_pillars, true, "Archived pillars");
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
                widgets::title(
                    ui,
                    if self.archived_pillars {
                        "No archived pillars"
                    } else {
                        "Your subjects start here"
                    },
                );
                ui.label(if self.archived_pillars {
                    "Archived subjects can be restored from this view."
                } else {
                    "Add a pillar to organize study time by subject."
                });
            });
            return;
        }
        if !pillars.iter().any(|p| Some(p.id) == self.roadmap_pillar) {
            self.roadmap_pillar = Some(pillars[0].id);
        }
        widgets::card(ui, |ui| {
            widgets::overline(
                ui,
                if self.archived_pillars {
                    "ARCHIVED PILLARS"
                } else {
                    "ACTIVE PILLARS"
                },
            );
            for pillar in pillars {
                let seconds = self
                    .data
                    .sessions
                    .iter()
                    .filter(|s| s.pillar_id == pillar.id)
                    .map(|s| s.seconds())
                    .sum();
                ui.push_id(pillar.id, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let (dot, _) =
                            ui.allocate_exact_size(Vec2::splat(11.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot.center(),
                            4.5,
                            widgets::pillar_color(pillar),
                        );
                        ui.selectable_value(
                            &mut self.roadmap_pillar,
                            Some(pillar.id),
                            &pillar.name,
                        );
                        ui.label(
                            RichText::new(format!("{} studied", model::duration(seconds)))
                                .small()
                                .weak(),
                        );
                    })
                });
            }
        });
        ui.add_space(6.0);
        let Some(pillar) = self
            .roadmap_pillar
            .and_then(|id| self.data.pillar(id))
            .cloned()
        else {
            return;
        };
        self.pillar_details_ui(ui, &pillar);
    }

    fn pillar_details_ui(&mut self, ui: &mut Ui, pillar: &Pillar) {
        widgets::card(ui, |ui| {
            widgets::overline(
                ui,
                if pillar.archived {
                    "ARCHIVED PILLAR"
                } else {
                    "LEARNING PILLAR"
                },
            );
            widgets::title(ui, &pillar.name);
            if !pillar.description.is_empty() {
                ui.label(&pillar.description);
            }
            ui.horizontal_wrapped(|ui| {
                if pillar.archived {
                    if widgets::primary(ui, "Restore pillar").clicked()
                        && self.commit(|data| {
                            if let Some(item) = data.pillars.iter_mut().find(|p| p.id == pillar.id)
                            {
                                item.archived = false;
                            }
                        })
                    {
                        self.archived_pillars = false;
                        self.notice("Pillar restored.");
                    }
                } else {
                    if widgets::primary(ui, "Edit pillar").clicked() {
                        self.dialog = Some(Dialog::pillar(
                            Some(pillar.clone()),
                            Screen::Roadmap,
                            self.data.pillars.len(),
                        ));
                    }
                    if ui.button("Archive pillar").clicked() {
                        if self
                            .data
                            .pending
                            .as_ref()
                            .is_some_and(|p| p.session.pillar_id == pillar.id)
                        {
                            self.error(
                                "Finish or discard this pillar’s focus session before archiving.",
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

fn task_ui(ui: &mut Ui, task: &StudyTask) -> Option<WorkspaceAction> {
    ui.push_id(task.id, |ui| {
        ui.separator();
        ui.strong(&task.title);
        let today = model::today();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(task.status.label()).small());
            ui.label(
                RichText::new(format!("{} priority", task.priority.label()))
                    .small()
                    .weak(),
            );
            let due = RichText::new(widgets::due_label(task.due, today)).small();
            ui.label(if task.due.is_some_and(|d| d <= today) {
                due.color(ui.visuals().error_fg_color).strong()
            } else {
                due.weak()
            });
        });
        if !task.description.is_empty() {
            ui.label(&task.description);
        }
        if !task.notes.is_empty() {
            ui.label(RichText::new(format!("Notes · {}", task.notes)).weak());
        }
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if task.status == TaskStatus::Completed {
                if ui.button("Reopen").clicked() {
                    action = Some(WorkspaceAction::Status(task.id, TaskStatus::ToDo));
                }
            } else {
                if widgets::primary(ui, "Focus on task").clicked() {
                    action = Some(WorkspaceAction::Focus(task.id));
                }
                if ui.button("Complete").clicked() {
                    action = Some(WorkspaceAction::Status(task.id, TaskStatus::Completed));
                }
            }
            if ui.button("Edit task").clicked() {
                action = Some(WorkspaceAction::Edit(task.id));
            }
            if ui.button("Remove task").clicked() {
                action = Some(WorkspaceAction::Remove(task.id));
            }
        });
        action
    })
    .inner
}

fn folder_ui(ui: &mut Ui, pillar: &Pillar) -> Option<WorkspaceAction> {
    widgets::card(ui, |ui| {
        widgets::overline(ui, "LOCAL FILES");
        widgets::title(ui, "Linked folder");
        let linked = !pillar.folder.is_empty();
        let exists = linked && Path::new(&pillar.folder).is_dir();
        if linked {
            ui.label(&pillar.folder);
            ui.label(if exists {
                "Folder available"
            } else {
                "Folder unavailable · Relink to continue"
            });
        } else {
            ui.label("Link an existing folder for this pillar’s study files.");
        }
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            let label = if linked {
                "Relink folder"
            } else {
                "Link folder"
            };
            if ui.button(label).clicked() {
                action = Some(WorkspaceAction::Link);
            }
            if exists {
                if ui.button("Open folder").clicked() {
                    action = Some(WorkspaceAction::Folder);
                }
                if ui.button("Open a file").clicked() {
                    action = Some(WorkspaceAction::File);
                }
            }
        });
        action
    })
}
