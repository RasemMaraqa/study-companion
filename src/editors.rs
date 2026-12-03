use crate::locale;

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Local, NaiveDate, NaiveTime, TimeZone, Timelike};
use eframe::egui::{self, Context, Frame, Margin, Ui};
use uuid::Uuid;

use crate::{
    app::{Screen, StudyApp},
    focus::FocusDraft,
    icons::{self, Icon},
    model::{
        self, ActiveSpan, Data, Id, Pillar, Priority, Session, StudyTask, TaskStatus, Timestamp,
    },
    widgets,
};

pub enum Confirmation {
    Task(Id),
    Session(Id),
    Archive(Id),
    Discard,
    Restore(Box<Data>),
    Import(Box<Data>),
}

pub enum Dialog {
    Pillar {
        draft: Pillar,
        origin: Screen,
        creating: bool,
        name_error: Option<&'static str>,
        focus_name: bool,
    },
    Task {
        draft: StudyTask,
        creating: bool,
        date: NaiveDate,
    },
    Session(Box<SessionDraft>),
    Details(Id),
    BreakDetails(Id),
    Subjects(SubjectPicker),
    Confirm(Confirmation),
}

#[derive(Clone, Copy)]
pub enum SubjectPickerFor {
    Plan(NaiveDate),
    Focus,
    History,
    Analytics,
}

pub struct SubjectPicker {
    purpose: SubjectPickerFor,
    selected: HashSet<Id>,
    query: String,
    reset_scroll: bool,
    initialized: bool,
    order: Vec<Id>,
    minutes: HashMap<Id, u16>,
    task: Option<Id>,
}

impl Dialog {
    fn key(&self) -> &'static str {
        match self {
            Self::Pillar { .. } => "pillar",
            Self::Task { .. } => "task",
            Self::Session(_) => "session",
            Self::Details(_) => "details",
            Self::BreakDetails(_) => "break-details",
            Self::Subjects(_) => "subject-picker",
            Self::Confirm(_) => "confirm",
        }
    }

    pub fn pillar(existing: Option<Pillar>, origin: Screen, index: usize) -> Self {
        let creating = existing.is_none();
        Self::Pillar {
            draft: existing.unwrap_or_else(|| Pillar {
                id: Uuid::new_v4(),
                name: String::new(),
                description: String::new(),
                color: index,
                custom_color: None,
                folder: String::new(),
                archived: false,
            }),
            origin,
            creating,
            name_error: None,
            focus_name: true,
        }
    }

    pub fn task(pillar_id: Id, existing: Option<StudyTask>) -> Self {
        let creating = existing.is_none();
        let date = existing
            .as_ref()
            .and_then(|t| t.due)
            .unwrap_or_else(model::today);
        Self::Task {
            draft: existing.unwrap_or_else(|| StudyTask {
                id: Uuid::new_v4(),
                pillar_id,
                title: String::new(),
                description: String::new(),
                notes: String::new(),
                priority: Priority::Normal,
                status: TaskStatus::ToDo,
                due: None,
            }),
            creating,
            date,
        }
    }

    pub fn session(
        existing: Option<Session>,
        day: NaiveDate,
        pillar: Option<Id>,
        data: &Data,
    ) -> Self {
        Self::Session(Box::new(SessionDraft::new(existing, day, pillar, data)))
    }

    pub fn session_at(start: Timestamp, day: NaiveDate, pillar: Option<Id>, data: &Data) -> Self {
        let mut draft = SessionDraft::new(None, day, pillar, data);
        let duration = chrono::Duration::minutes(i64::from(data.settings.focus_minutes));
        let end = (start + duration)
            .min(model::day_range(day).1)
            .min(model::now());
        let local_start = start.with_timezone(&Local);
        let local_end = end.with_timezone(&Local);
        draft.start_date = local_start.date_naive();
        draft.end_date = local_end.date_naive();
        draft.start_time = local_start.format("%H:%M:%S").to_string();
        draft.end_time = local_end.format("%H:%M:%S").to_string();
        draft.calendar_times = Some((start, end));
        Self::Session(Box::new(draft))
    }

    pub fn confirm(action: Confirmation) -> Self {
        Self::Confirm(action)
    }

    pub fn subjects(purpose: SubjectPickerFor, selected: HashSet<Id>) -> Self {
        Self::Subjects(SubjectPicker {
            purpose,
            selected,
            query: String::new(),
            reset_scroll: true,
            initialized: false,
            order: Vec::new(),
            minutes: HashMap::new(),
            task: None,
        })
    }
}

impl StudyApp {
    pub fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let size = ctx.content_rect().size();
        let full_screen = matches!(
            &dialog,
            Dialog::Subjects(SubjectPicker {
                purpose: SubjectPickerFor::Plan(_),
                ..
            })
        );
        let margin = Margin::same(19);
        let frame = if full_screen {
            Frame::new().fill(ctx.style().visuals.window_fill)
        } else {
            Frame::popup(&ctx.style()).corner_radius(widgets::DIALOG_RADIUS)
        };
        let modal = egui::Modal::new(egui::Id::new(("study-dialog", dialog.key())))
            .frame(frame.inner_margin(margin))
            .show(ctx, |ui| {
                if full_screen && let Dialog::Subjects(picker) = &mut dialog {
                    let content_size = (size - margin.sum()).max(egui::Vec2::ZERO);
                    ui.set_width(content_size.x);
                    ui.set_height(content_size.y);
                    return ui
                        .with_layout(egui::Layout::top_down(locale::align()), |ui| {
                            ui.set_width(content_size.x);
                            self.choose_subjects(ui, picker)
                        })
                        .inner;
                }
                let max_width = match &dialog {
                    Dialog::Subjects(picker)
                        if matches!(picker.purpose, SubjectPickerFor::Plan(_)) =>
                    {
                        900.0
                    }
                    Dialog::Subjects(picker)
                        if matches!(picker.purpose, SubjectPickerFor::Focus) =>
                    {
                        760.0
                    }
                    _ => 530.0,
                };
                let width = (size.x - 70.0).clamp(270.0, max_width);
                let height = (size.y - 86.0).max(175.0);
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.set_max_height(height);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                            ui.set_width(width);
                            match &mut dialog {
                                Dialog::Pillar {
                                    draft,
                                    origin,
                                    creating,
                                    name_error,
                                    focus_name,
                                } => self.edit_pillar(
                                    ui, draft, *origin, *creating, name_error, focus_name,
                                ),
                                Dialog::Task {
                                    draft,
                                    creating,
                                    date,
                                } => self.edit_task(ui, draft, *creating, date),
                                Dialog::Session(draft) => self.edit_session(ui, draft),
                                Dialog::Details(id) => self.session_details(ui, *id),
                                Dialog::BreakDetails(id) => self.break_details(ui, *id),
                                Dialog::Subjects(picker) => self.choose_subjects(ui, picker),
                                Dialog::Confirm(action) => self.confirm_ui(ui, action),
                            }
                        })
                        .inner
                    })
                    .inner
            });
        let escape = modal.is_top_modal
            && !modal.any_popup_open
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape
            && let Dialog::Session(draft) = &mut dialog
            && draft.subject_query.take().is_some()
        {
            self.dialog = Some(dialog);
            return;
        }
        if !modal.inner && !escape {
            self.dialog = Some(dialog);
        }
    }

    fn choose_subjects(&mut self, ui: &mut Ui, picker: &mut SubjectPicker) -> bool {
        if matches!(
            picker.purpose,
            SubjectPickerFor::Plan(_) | SubjectPickerFor::Focus
        ) {
            return self.planning_picker(ui, picker);
        }

        let (title, help) = match picker.purpose {
            SubjectPickerFor::Plan(_) => (
                "Choose subjects for today",
                "Select everything you’d like to study today.",
            ),
            SubjectPickerFor::Focus => (
                "Choose subjects for Focus",
                "Select subjects for your next sessions. The timer tracks one subject at a time.",
            ),
            SubjectPickerFor::History | SubjectPickerFor::Analytics => (
                "Filter by subject",
                "Clear your selection to see sessions from all subjects.",
            ),
        };
        form_heading(ui, title, help);
        let search_changed =
            widgets::search_field(ui, "Search subjects", &mut picker.query).changed();
        let query = picker.query.trim().to_lowercase();
        let mut subjects: Vec<_> = self
            .data
            .pillars
            .iter()
            .filter(|p| {
                !p.archived
                    || matches!(
                        picker.purpose,
                        SubjectPickerFor::History | SubjectPickerFor::Analytics
                    )
            })
            .collect();
        subjects.sort_by_key(|p| (p.archived, p.name.to_lowercase()));
        let active_ids: Vec<_> = subjects.iter().map(|p| p.id).collect();
        subjects.retain(|p| {
            p.name.to_lowercase().contains(&query) || p.description.to_lowercase().contains(&query)
        });
        let full_screen = matches!(picker.purpose, SubjectPickerFor::Plan(_));
        let single_row_footer = full_screen && ui.available_width() >= 420.0;
        let options = egui::ScrollArea::vertical().id_salt("subject-options");
        let mut options = if full_screen {
            let rows = if single_row_footer { 1.0 } else { 2.0 };
            let footer_height = rows * (43.0 + ui.spacing().item_spacing.y) + 10.0;
            options
                .max_height((ui.available_height() - footer_height).max(0.0))
                .auto_shrink([false, false])
                .min_scrolled_height(0.0)
        } else {
            options.max_height(240.0)
        };
        if full_screen && (picker.reset_scroll || search_changed) {
            options = options.vertical_scroll_offset(0.0);
            picker.reset_scroll = false;
        }
        options.show(ui, |ui| {
            if subjects.is_empty() {
                ui.label(locale::text("No matching subjects."));
            } else if full_screen {
                let columns = (ui.available_width() / 300.0).floor().clamp(1.0, 3.0) as usize;
                for row in subjects.chunks(columns) {
                    ui.columns(columns, |cells| {
                        for (index, subject) in row.iter().enumerate() {
                            let column = if locale::rtl() {
                                columns - 1 - index
                            } else {
                                index
                            };
                            subject_option(&mut cells[column], &mut picker.selected, subject);
                        }
                    });
                }
            } else {
                for subject in subjects {
                    subject_option(ui, &mut picker.selected, subject);
                }
            }
        });
        if full_screen {
            ui.add_space(6.0);
        }
        let (apply, cancel) = subject_picker_actions(ui, picker, single_row_footer);
        if !apply {
            return cancel;
        }
        match picker.purpose {
            SubjectPickerFor::History => {
                self.activity_filter = picker.selected.clone();
                true
            }
            SubjectPickerFor::Analytics => {
                self.analytics.subjects.clone_from(&picker.selected);
                true
            }
            SubjectPickerFor::Focus => {
                self.focus.subjects = picker.selected.clone();
                if self
                    .focus
                    .pillar
                    .is_none_or(|id| !picker.selected.contains(&id))
                {
                    self.focus.pillar = active_ids
                        .into_iter()
                        .find(|id| picker.selected.contains(id));
                    self.focus.task = None;
                }
                true
            }
            SubjectPickerFor::Plan(day) => self.commit(|data| {
                let entries = data.daily_interests.entry(day).or_default();
                for id in active_ids {
                    let selected = picker.selected.contains(&id);
                    let original = entries.get(&id);
                    let done = original.is_some_and(|entry| entry.done);
                    let planned_minutes = original.map_or(0, |entry| entry.planned_minutes);
                    if selected || done || planned_minutes > 0 {
                        entries.insert(
                            id,
                            model::DailyInterest {
                                selected,
                                done,
                                planned_minutes,
                            },
                        );
                    } else {
                        entries.remove(&id);
                    }
                }
                if entries.is_empty() {
                    data.daily_interests.remove(&day);
                }
            }),
        }
    }

    fn planning_picker(&mut self, ui: &mut Ui, picker: &mut SubjectPicker) -> bool {
        let day = match picker.purpose {
            SubjectPickerFor::Plan(day) => Some(day),
            _ => None,
        };
        if !picker.initialized {
            if let Some(day) = day {
                picker.order = crate::study::plan(&self.data, day);
                picker.minutes = self
                    .data
                    .daily_interests
                    .get(&day)
                    .map(|items| {
                        items
                            .iter()
                            .map(|(id, e)| (*id, e.planned_minutes))
                            .collect()
                    })
                    .unwrap_or_default();
            } else {
                let first = self
                    .focus
                    .pillar
                    .or_else(|| picker.selected.iter().copied().min());
                picker.selected = first.into_iter().collect();
                picker.task = self.focus.task;
            }
            picker.initialized = true;
        }
        form_heading(
            ui,
            if day.is_some() {
                "Plan your day"
            } else {
                "Choose a subject"
            },
            if day.is_some() {
                "Choose your priorities. Durations are optional; completion is always your choice."
            } else {
                "Choose one subject for this session. A task is optional."
            },
        );
        widgets::search_field(ui, "Search subjects", &mut picker.query);
        let mut subjects: Vec<_> = self
            .data
            .pillars
            .iter()
            .filter(|p| !p.archived)
            .cloned()
            .collect();
        subjects.sort_by_key(|p| p.name.to_lowercase());
        let query = picker.query.to_lowercase();
        picker
            .selected
            .retain(|id| subjects.iter().any(|p| p.id == *id));
        picker.order.retain(|id| picker.selected.contains(id));
        for p in &subjects {
            if picker.selected.contains(&p.id) && !picker.order.contains(&p.id) {
                picker.order.push(p.id);
            }
        }
        let available = |ui: &mut Ui, picker: &mut SubjectPicker| {
            egui::ScrollArea::vertical()
                .id_salt("available-subjects")
                .max_height(390.0)
                .show(ui, |ui| {
                    for p in subjects.iter().filter(|p| {
                        p.name.to_lowercase().contains(&query)
                            || p.description.to_lowercase().contains(&query)
                    }) {
                        let selected = picker.selected.contains(&p.id);
                        let open = self
                            .data
                            .tasks
                            .iter()
                            .filter(|t| t.pillar_id == p.id && t.status != TaskStatus::Completed)
                            .count();
                        let due = self
                            .data
                            .tasks
                            .iter()
                            .filter(|t| t.pillar_id == p.id && t.status != TaskStatus::Completed)
                            .filter_map(|t| t.due)
                            .min();
                        ui.push_id(p.id, |ui| {
                            let label = format!(
                                "{} {}\n{} · {}",
                                if selected {
                                    locale::translate("Selected")
                                } else {
                                    ""
                                },
                                p.name,
                                locale::message("{} open tasks", &[&open]),
                                widgets::due_label(due, model::today())
                            );
                            let response = crate::experience::subject_card(ui, p, label, selected);
                            let color = widgets::pillar_color(p);
                            let x = if locale::rtl() {
                                response.rect.right() - 3.0
                            } else {
                                response.rect.left() + 3.0
                            };
                            ui.painter().line_segment(
                                [
                                    egui::pos2(x, response.rect.top() + 8.0),
                                    egui::pos2(x, response.rect.bottom() - 8.0),
                                ],
                                egui::Stroke::new(3.0_f32, color),
                            );
                            if response.clicked() {
                                if day.is_none() {
                                    picker.selected.clear();
                                    picker.task = None;
                                    picker.selected.insert(p.id);
                                } else if selected {
                                    picker.selected.remove(&p.id);
                                } else {
                                    picker.selected.insert(p.id);
                                    picker.order.push(p.id);
                                }
                            }
                        });
                        ui.add_space(5.0);
                    }
                });
        };
        let selection = |ui: &mut Ui, picker: &mut SubjectPicker| {
            widgets::title(
                ui,
                if day.is_some() {
                    "Your study sequence"
                } else {
                    "This session"
                },
            );
            if picker.selected.is_empty() {
                ui.label(locale::rich("Select a subject to continue.").weak());
            }
            if day.is_some() {
                let order = picker.order.clone();
                for (i, id) in order.iter().enumerate() {
                    ui.push_id(("plan", id), |ui| {
                        let Some(p) = self.data.pillar(*id) else {
                            return;
                        };
                        ui.separator();
                        locale::row(ui, true, |ui| {
                            widgets::subject_dot(ui, p);
                            ui.label(locale::rich(&p.name).strong());
                        });
                        let minutes = picker.minutes.entry(*id).or_default();
                        widgets::minutes(ui, "Minutes (0 = flexible)", minutes, 0..=1440);
                        locale::row(ui, true, |ui| {
                            for preset in self.data.preferences.plan_presets {
                                if ui
                                    .small_button(model::duration(f64::from(preset) * 60.0))
                                    .clicked()
                                {
                                    *minutes = preset;
                                }
                            }
                        });
                        locale::row(ui, true, |ui| {
                            if ui
                                .add_enabled_ui(i > 0, |ui| {
                                    icons::only(ui, Icon::Previous, "Move up")
                                })
                                .inner
                                .clicked()
                            {
                                picker.order.swap(i, i - 1);
                            }
                            if ui
                                .add_enabled_ui(i + 1 < order.len(), |ui| {
                                    icons::only(ui, Icon::Next, "Move down")
                                })
                                .inner
                                .clicked()
                            {
                                picker.order.swap(i, i + 1);
                            }
                            if icons::only(ui, Icon::Close, "Remove subject").clicked() {
                                picker.selected.remove(id);
                            }
                        });
                    });
                }
                let total: u32 = picker
                    .selected
                    .iter()
                    .map(|id| u32::from(*picker.minutes.get(id).unwrap_or(&0)))
                    .sum();
                ui.label(
                    locale::rich(locale::message(
                        "{} subjects · {} planned",
                        &[
                            &picker.selected.len(),
                            &model::duration(f64::from(total) * 60.0),
                        ],
                    ))
                    .strong(),
                );
                ui.label(
                    locale::rich("Planned duration is separate from your daily goal.")
                        .small()
                        .weak(),
                );
            } else if let Some(id) = picker.selected.iter().next() {
                ui.label(locale::rich(self.data.pillar_name(*id)).heading());
                let tasks: Vec<_> = self
                    .data
                    .tasks
                    .iter()
                    .filter(|t| t.pillar_id == *id && t.status != TaskStatus::Completed)
                    .collect();
                let values: Vec<_> = std::iter::once(None)
                    .chain(tasks.iter().map(|t| Some(t.id)))
                    .collect();
                widgets::select(ui, "picker-task", "Task", &mut picker.task, &values, |id| {
                    tasks
                        .iter()
                        .find(|t| Some(t.id) == id)
                        .map_or(locale::text("No task"), |t| locale::user_text(&t.title))
                });
            }
        };
        if ui.available_width() >= 650.0 {
            ui.columns(2, |columns| {
                let first = usize::from(locale::rtl());
                available(&mut columns[first], picker);
                egui::ScrollArea::vertical()
                    .id_salt("selected-subjects")
                    .max_height(390.0)
                    .show(&mut columns[1 - first], |ui| selection(ui, picker));
            });
        } else {
            available(ui, picker);
            ui.separator();
            selection(ui, picker);
        }
        ui.separator();
        let (apply, cancel) = subject_picker_actions(ui, picker, false);
        if !apply {
            return cancel;
        }
        if let Some(day) = day {
            self.commit(|data| {
                let entries = data.daily_interests.entry(day).or_default();
                for p in &subjects {
                    let old = entries.get(&p.id).copied().unwrap_or(model::DailyInterest {
                        selected: false,
                        done: false,
                        planned_minutes: 0,
                    });
                    entries.insert(
                        p.id,
                        model::DailyInterest {
                            selected: picker.selected.contains(&p.id),
                            planned_minutes: picker
                                .minutes
                                .get(&p.id)
                                .copied()
                                .unwrap_or(old.planned_minutes),
                            ..old
                        },
                    );
                }
                let mut order = picker.order.clone();
                order.retain(|id| picker.selected.contains(id));
                data.workspace.plan_order.insert(day, order);
            })
        } else {
            let selected = picker.selected.iter().next().copied();
            if self.focus.pillar != selected {
                self.focus.intention.clear();
            }
            self.focus.pillar = selected;
            self.focus.task = picker.task;
            self.focus.subjects = picker.selected.clone();
            true
        }
    }

    fn break_details(&self, ui: &mut Ui, id: Id) -> bool {
        let Some(entry) = self.data.breaks.iter().find(|entry| entry.id == id) else {
            return true;
        };
        let time_format = self.data.preferences.time_format;
        let start = model::time_label(entry.start, time_format);
        let end = model::time_label(entry.end, time_format);
        form_heading(ui, "Study break", &format!("{start} – {end}"));
        ui.label(locale::text(locale::message(
            "{} break",
            &[&(model::duration(model::seconds_between(entry.start, entry.end)))],
        )));
        if self
            .rest
            .as_ref()
            .is_some_and(|rest| rest.entry.id == id && rest.remaining() > 0.0)
        {
            ui.label(locale::text("Break in progress"));
        }
        icons::only(ui, Icon::Close, "Close").clicked()
    }

    fn edit_pillar(
        &mut self,
        ui: &mut Ui,
        draft: &mut Pillar,
        origin: Screen,
        creating: bool,
        name_error: &mut Option<&'static str>,
        focus_name: &mut bool,
    ) -> bool {
        form_heading(
            ui,
            if creating {
                "Add subject"
            } else {
                "Edit subject"
            },
            "For example, Biology, Spanish, or Exam prep.",
        );
        let name_input = widgets::text_field(ui, "Subject name", &mut draft.name, false);
        if std::mem::take(focus_name) {
            name_input.request_focus();
        }
        if name_input.changed() {
            *name_error = None;
        }
        if let Some(message) = *name_error {
            let feedback = ui.colored_label(ui.visuals().error_fg_color, message);
            name_input.clone().labelled_by(feedback.id);
        }
        let submit_name = name_input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        egui::CollapsingHeader::new(locale::text("Description and color (optional)"))
            .id_salt(draft.id)
            .default_open(!creating)
            .show(ui, |ui| {
                widgets::text_field(ui, "Description", &mut draft.description, true);
                locale::row(ui, true, |ui| {
                    let label = ui.label(locale::text("Subject color"));
                    let mut color = draft.custom_color.unwrap_or(
                        widgets::PILLAR_COLORS[draft.color % widgets::PILLAR_COLORS.len()],
                    );
                    if ui
                        .color_edit_button_srgb(&mut color)
                        .labelled_by(label.id)
                        .changed()
                    {
                        draft.custom_color = Some(color);
                    }
                    if icons::action(ui, Icon::Undo, "Use default color").clicked() {
                        draft.custom_color = None;
                    }
                });
            });
        let buttons = form_buttons(ui, "Save subject");
        if buttons.cancel {
            return true;
        }
        if !buttons.save && !submit_name {
            return false;
        }
        let name = draft.name.trim();
        if name.is_empty() {
            *name_error = Some("Enter a name for this subject.");
            name_input.request_focus();
            return false;
        }
        if self
            .data
            .pillars
            .iter()
            .any(|p| p.id != draft.id && p.name.to_lowercase() == name.to_lowercase())
        {
            *name_error = Some("A subject already uses this name. Choose a different name.");
            name_input.request_focus();
            return false;
        }
        let mut value = draft.clone();
        value.name = name.into();
        value.description = value.description.trim().into();
        let id = value.id;
        if !self.commit(|data| upsert(&mut data.pillars, value, |p| p.id)) {
            return false;
        }
        match origin {
            Screen::Focus => {
                self.focus = FocusDraft::new(&self.data);
                self.focus.pillar = Some(id);
            }
            Screen::Roadmap => {
                self.roadmap_pillar = Some(id);
                self.archived_pillars = false;
            }
            Screen::Activity => {
                self.dialog = Some(Dialog::session(
                    None,
                    self.activity_day,
                    Some(id),
                    &self.data,
                ))
            }
            _ => {}
        }
        self.notice("Subject saved.");
        true
    }

    fn edit_task(
        &mut self,
        ui: &mut Ui,
        draft: &mut StudyTask,
        creating: bool,
        date: &mut NaiveDate,
    ) -> bool {
        form_heading(
            ui,
            if creating { "Add task" } else { "Edit task" },
            self.data.pillar_name(draft.pillar_id),
        );
        widgets::text_field(ui, "Task name", &mut draft.title, false);
        locale::row(ui, true, |ui| {
            let mut has_due = draft.due.is_some();
            widgets::checkbox(ui, &mut has_due, "Due date");
            if has_due {
                widgets::date_picker(ui, date, "task-due", self.data.preferences.week_start);
                draft.due = Some(*date);
            } else {
                draft.due = None;
            }
        });
        egui::CollapsingHeader::new(locale::text("More task details"))
            .id_salt(draft.id)
            .default_open(!creating)
            .show(ui, |ui| {
                widgets::text_field(ui, "Description (optional)", &mut draft.description, true);
                widgets::text_field(ui, "Notes (optional)", &mut draft.notes, true);
                ui.columns(2, |cols| {
                    widgets::select(
                        &mut cols[0],
                        "priority",
                        "Priority",
                        &mut draft.priority,
                        Priority::ALL,
                        |v| v.label().into(),
                    );
                    widgets::select(
                        &mut cols[1],
                        "task-status",
                        "Status",
                        &mut draft.status,
                        TaskStatus::ALL,
                        |v| v.label().into(),
                    );
                });
            });
        let buttons = form_buttons(ui, "Save task");
        if buttons.cancel {
            return true;
        }
        if !buttons.save {
            return false;
        }
        let mut value = draft.clone();
        value.title = value.title.trim().into();
        value.description = value.description.trim().into();
        value.notes = value.notes.trim().into();
        if value.title.is_empty() {
            self.error("Enter a task title.");
            return false;
        }
        let completed = value.status == TaskStatus::Completed;
        if !self.commit(|data| upsert(&mut data.tasks, value, |t| t.id)) {
            return false;
        }
        self.completed_tasks = completed;
        self.notice("Task saved.");
        true
    }

    fn session_details(&mut self, ui: &mut Ui, id: Id) -> bool {
        let Some(session) = self.data.sessions.iter().find(|s| s.id == id) else {
            return true;
        };
        let fmt = self.data.preferences.time_format;
        let stamp = |time: Timestamp| {
            format!(
                "{} · {}",
                locale::date(time.with_timezone(&Local).date_naive(), "%a, %d %b %Y"),
                model::time_label(time, fmt)
            )
        };
        widgets::overline(ui, "SESSION DETAILS");
        widgets::title(ui, self.data.pillar_name(session.pillar_id));
        ui.label(locale::text(locale::message(
            "Started · {}",
            &[&(stamp(session.start))],
        )));
        ui.label(locale::text(locale::message(
            "Ended · {}",
            &[&(stamp(session.end))],
        )));
        ui.label(locale::text(locale::message(
            "Active time · {} ({})",
            &[
                &(model::duration(session.seconds())),
                &(model::clock(session.seconds())),
            ],
        )));
        ui.label(locale::text(locale::message(
            "Source · {}",
            &[&(session.source)],
        )));
        ui.label(if session.intention.is_empty() {
            String::from("No intention recorded.")
        } else {
            locale::message("Intention · {}", &[&(session.intention)])
        });
        let task = self.data.task_name(session);
        if !task.is_empty() {
            ui.label(locale::text(locale::message("Task · {}", &[&(task)])));
        }
        if let Some(journal) = self.data.workspace.journal.get(&id) {
            if !journal.notes.is_empty() {
                ui.separator();
                widgets::title(ui, "Notes");
                for note in &journal.notes {
                    ui.label(locale::user_text(note));
                }
            }
            if !journal.reflection.is_empty() {
                widgets::title(ui, "Reflection (optional)");
                ui.label(locale::user_text(&journal.reflection));
            }
        }
        let mut close = false;
        if !self.focus_available() && icons::action(ui, Icon::Timer, "Review in Focus").clicked() {
            self.experience.completion = Some(id);
            self.experience.reflection = self
                .data
                .workspace
                .journal
                .get(&id)
                .map(|j| j.reflection.clone())
                .unwrap_or_default();
            self.go(Screen::Focus);
            return true;
        }
        locale::row(ui, true, |ui| {
            if widgets::primary_icon(ui, Icon::Edit, "Edit session").clicked() {
                self.dialog = Some(Dialog::session(
                    Some(session.clone()),
                    self.activity_day,
                    None,
                    &self.data,
                ));
                close = true;
            }
            if icons::action(ui, Icon::Delete, "Delete session").clicked() {
                self.dialog = Some(Dialog::confirm(Confirmation::Session(id)));
                close = true;
            }
            if icons::only(ui, Icon::Close, "Close").clicked() {
                close = true;
            }
        });
        close
    }

    fn edit_session(&mut self, ui: &mut Ui, draft: &mut SessionDraft) -> bool {
        if let Some(query) = &mut draft.subject_query {
            form_heading(
                ui,
                "Choose a subject",
                "Each study entry belongs to one subject.",
            );
            widgets::search_field(ui, "Search subjects", query);
            let query = query.trim().to_lowercase();
            let mut subjects: Vec<_> = self
                .data
                .pillars
                .iter()
                .filter(|p| p.name.to_lowercase().contains(&query))
                .collect();
            subjects.sort_by_key(|p| (p.archived, p.name.to_lowercase()));
            let mut selected = None;
            egui::ScrollArea::vertical()
                .id_salt("session-subjects")
                .max_height(240.0)
                .show(ui, |ui| {
                    if subjects.is_empty() {
                        ui.label(locale::text("No matching subjects."));
                    }
                    for subject in subjects {
                        let label = if subject.archived {
                            locale::message("{} (archived)", &[&(subject.name)])
                        } else {
                            subject.name.clone()
                        };
                        if ui
                            .selectable_label(
                                draft.pillar_id == subject.id,
                                locale::user_text(label),
                            )
                            .clicked()
                        {
                            selected = Some(subject.id);
                        }
                    }
                });
            if let Some(id) = selected {
                if draft.pillar_id != id {
                    draft.task = None;
                }
                draft.pillar_id = id;
            }
            if icons::action(ui, Icon::Previous, "Back to session").clicked() || selected.is_some()
            {
                draft.subject_query = None;
            }
            return false;
        }
        form_heading(
            ui,
            if draft.original.is_some() {
                "Edit study session"
            } else {
                "Log study manually"
            },
            "Use local dates and 24-hour times. Enter active minutes if you took breaks.",
        );
        locale::row(ui, true, |ui| {
            ui.strong(locale::text("Subject"));
            ui.label(locale::user_text(self.data.pillar_name(draft.pillar_id)));
            if icons::action(ui, Icon::Book, "Change subject").clicked() {
                draft.subject_query = Some(String::new());
            }
        });
        ui.columns(2, |cols| {
            cols[0].label(locale::text("Start date"));
            widgets::date_picker(
                &mut cols[0],
                &mut draft.start_date,
                "session-from",
                self.data.preferences.week_start,
            );
            widgets::text_field(
                &mut cols[0],
                "Start time (HH:mm)",
                &mut draft.start_time,
                false,
            );
            cols[1].label(locale::text("End date"));
            widgets::date_picker(
                &mut cols[1],
                &mut draft.end_date,
                "session-to",
                self.data.preferences.week_start,
            );
            widgets::text_field(&mut cols[1], "End time (HH:mm)", &mut draft.end_time, false);
        });
        widgets::text_field(
            ui,
            "Active minutes (blank uses full interval)",
            &mut draft.active_minutes,
            false,
        );
        widgets::text_field(ui, "Intention (optional)", &mut draft.intention, true);
        let tasks = draft.task_choices(&self.data);
        let task_ids: Vec<_> = tasks.iter().map(|(id, _)| *id).collect();
        widgets::select(
            ui,
            "session-task",
            "Task (optional)",
            &mut draft.task,
            &task_ids,
            |id| link_name(&tasks, id).into(),
        );
        let buttons = form_buttons(ui, "Save session");
        if buttons.cancel {
            return true;
        }
        if !buttons.save {
            return false;
        }
        let session = match draft.build(&tasks) {
            Ok(session) => session,
            Err(error) => {
                self.error(error);
                return false;
            }
        };
        let selected = session.start.with_timezone(&Local).date_naive();
        if !self.commit(|data| upsert(&mut data.sessions, session, |s| s.id)) {
            return false;
        }
        self.activity_day = selected;
        self.notice(if draft.original.is_some() {
            "Study session updated."
        } else {
            "Study session logged."
        });
        true
    }

    fn confirm_ui(&mut self, ui: &mut Ui, action: &Confirmation) -> bool {
        let (title, description, label) = match action {
            Confirmation::Task(_) => (
                "Remove task?",
                "The task will be removed from its subject. Past sessions keep the task name.",
                "Remove task",
            ),
            Confirmation::Session(_) => (
                "Delete session?",
                "The session will be removed from your history and totals.",
                "Delete session",
            ),
            Confirmation::Archive(_) => (
                "Archive subject?",
                "Its tasks and history will be kept. You can restore it from Subjects.",
                "Archive subject",
            ),
            Confirmation::Discard => (
                "Discard recovered session?",
                "The saved time from this unfinished session will be discarded.",
                "Discard saved time",
            ),
            Confirmation::Restore(_) => (
                "Restore backup?",
                "Replace your current study data and preferences with this backup?",
                "Replace with backup",
            ),
            Confirmation::Import(_) => (
                "Import database?",
                "This replaces your current subjects, tasks, study history, study plans, and settings with the contents of the selected database.",
                "Import and replace",
            ),
        };
        form_heading(ui, title, description);
        if let Confirmation::Import(data) = action {
            ui.label(locale::text(locale::message(
                "{} subjects · {} tasks · {} study sessions",
                &[
                    &(data.pillars.len()),
                    &(data.tasks.len()),
                    &(data.sessions.len()),
                ],
            )));
        }
        let icon = match action {
            Confirmation::Archive(_) => Icon::Archive,
            Confirmation::Restore(_) => Icon::Restore,
            Confirmation::Import(_) => Icon::Upload,
            _ => Icon::Delete,
        };
        ui.add_space(6.0);
        let buttons = ui
            .horizontal_wrapped(|ui| FormButtons {
                save: widgets::danger_icon(ui, icon, label).clicked(),
                cancel: icons::action(ui, Icon::Close, "Cancel").clicked(),
            })
            .inner;
        if buttons.cancel {
            return true;
        }
        if !buttons.save {
            return false;
        }
        match action {
            Confirmation::Restore(data) => {
                return self.restore((**data).clone(), ui.ctx(), "Backup restored.");
            }
            Confirmation::Import(data) => {
                return self.restore((**data).clone(), ui.ctx(), "Database imported.");
            }
            _ => {}
        }
        let ok = self.commit(|data| match action {
            Confirmation::Task(id) => data.tasks.retain(|task| task.id != *id),
            Confirmation::Session(id) => data.sessions.retain(|session| session.id != *id),
            Confirmation::Archive(id) => {
                if let Some(pillar) = data.pillars.iter_mut().find(|p| p.id == *id) {
                    pillar.archived = true;
                }
            }
            Confirmation::Discard => {
                data.pending = None;
                data.workspace.cycle = None;
            }
            Confirmation::Restore(_) | Confirmation::Import(_) => unreachable!(),
        });
        if ok {
            self.notice("Changes saved.");
        }
        ok
    }
}

type LinkChoices = Vec<(Option<Id>, String)>;

pub struct SessionDraft {
    original: Option<Session>,
    calendar_times: Option<(Timestamp, Timestamp)>,
    subject_query: Option<String>,
    pillar_id: Id,
    start_date: NaiveDate,
    end_date: NaiveDate,
    start_time: String,
    end_time: String,
    active_minutes: String,
    original_minutes: String,
    intention: String,
    task: Option<Id>,
}

impl SessionDraft {
    fn new(original: Option<Session>, day: NaiveDate, preferred: Option<Id>, data: &Data) -> Self {
        let end = Local::now().naive_local();
        let duration = chrono::Duration::minutes(i64::from(data.settings.focus_minutes));
        let from = if day == model::today() {
            end - duration
        } else {
            day.and_hms_opt(9, 0, 0).expect("valid study time")
        };
        let (start, end) = original.as_ref().map_or((from, from + duration), |s| {
            (
                s.start.with_timezone(&Local).naive_local(),
                s.end.with_timezone(&Local).naive_local(),
            )
        });
        let original_minutes = original.as_ref().map_or(String::new(), |s| {
            format!("{:.6}", s.seconds() / 60.0)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .into()
        });
        let pillar_id = original
            .as_ref()
            .map(|s| s.pillar_id)
            .or(preferred)
            .filter(|id| data.pillar(*id).is_some())
            .or_else(|| data.pillars.iter().find(|p| !p.archived).map(|p| p.id))
            .or_else(|| data.pillars.first().map(|p| p.id))
            .unwrap_or_default();
        Self {
            pillar_id,
            calendar_times: None,
            subject_query: None,
            start_date: start.date(),
            end_date: end.date(),
            start_time: start.format("%H:%M:%S").to_string(),
            end_time: end.format("%H:%M:%S").to_string(),
            active_minutes: original_minutes.clone(),
            original_minutes,
            intention: original
                .as_ref()
                .map_or(String::new(), |s| s.intention.clone()),
            task: original.as_ref().and_then(|s| s.task_id),
            original,
        }
    }

    fn task_choices(&self, data: &Data) -> LinkChoices {
        let old = self
            .original
            .as_ref()
            .filter(|s| s.pillar_id == self.pillar_id);
        link_choices(
            "No task",
            data.tasks
                .iter()
                .filter(|t| t.pillar_id == self.pillar_id)
                .map(|t| (t.id, &t.title)),
            old.and_then(|s| s.task_id.map(|id| (id, &s.task_title))),
        )
    }

    fn build(&self, tasks: &LinkChoices) -> Result<Session, &'static str> {
        let start = local_time(
            self.start_date,
            &self.start_time,
            self.original
                .as_ref()
                .map(|s| s.start)
                .or(self.calendar_times.map(|times| times.0)),
        )?;
        let end = local_time(
            self.end_date,
            &self.end_time,
            self.original
                .as_ref()
                .map(|s| s.end)
                .or(self.calendar_times.map(|times| times.1)),
        )?;
        if end <= start {
            return Err("The end must be after the start.");
        }
        if end > model::now() {
            return Err("A completed session must end in the past.");
        }
        let available = model::seconds_between(start, end);
        let entered = self.active_minutes.trim();
        let unchanged = self
            .original
            .as_ref()
            .filter(|s| s.start == start && s.end == end && entered == self.original_minutes);
        let spans = if let Some(original) = unchanged {
            original.spans.clone()
        } else {
            let seconds = if entered.is_empty() {
                available
            } else {
                let minutes = entered
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| "Enter a valid number of active minutes.")?;
                let seconds = minutes * 60.0;
                if !seconds.is_finite() || seconds <= 0.0 || seconds > available + 0.001 {
                    return Err("Active minutes must be positive and fit within the interval.");
                }
                seconds.min(available)
            };
            // Manual entries without pause timestamps distribute active time over the interval.
            vec![ActiveSpan {
                start,
                end,
                seconds,
            }]
        };
        Ok(Session {
            id: self.original.as_ref().map_or_else(Uuid::new_v4, |s| s.id),
            pillar_id: self.pillar_id,
            start,
            end,
            intention: self.intention.trim().into(),
            task_id: self.task,
            task_title: self
                .task
                .map_or(String::new(), |id| link_name(tasks, Some(id)).into()),
            spans,
            source: self
                .original
                .as_ref()
                .map_or("Manual".into(), |s| s.source.clone()),
        })
    }
}

fn local_time(
    date: NaiveDate,
    clock: &str,
    original: Option<Timestamp>,
) -> Result<Timestamp, &'static str> {
    if !(1900..=9998).contains(&date.year()) {
        return Err("Choose dates between 1900 and 9998.");
    }
    let clock = clock.trim();
    let time = NaiveTime::parse_from_str(clock, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(clock, "%H:%M"))
        .map_err(|_| "Enter a valid time as HH:mm or HH:mm:ss.")?;
    let local = date.and_time(time);
    if let Some(old) = original {
        let old_local = old.with_timezone(&Local).naive_local().with_nanosecond(0);
        if old_local == Some(local) {
            return Ok(old);
        }
    }
    Local
        .from_local_datetime(&local)
        .earliest()
        .map(|time| time.fixed_offset())
        .ok_or("This local time does not exist because the clock changed. Choose another time.")
}

fn link_choices<'a>(
    empty: &str,
    values: impl Iterator<Item = (Id, &'a String)>,
    old: Option<(Id, &String)>,
) -> LinkChoices {
    let mut result = vec![(None, empty.into())];
    result.extend(values.map(|(id, title)| (Some(id), title.clone())));
    if let Some((id, title)) = old
        && !result.iter().any(|(item, _)| *item == Some(id))
    {
        result.push((Some(id), title.clone()));
    }
    result[1..].sort_by_key(|(_, title)| title.to_lowercase());
    result
}

fn link_name(choices: &LinkChoices, id: Option<Id>) -> &str {
    choices
        .iter()
        .find(|(value, _)| *value == id)
        .map_or("", |(_, title)| title)
}

fn upsert<T>(items: &mut Vec<T>, value: T, id: impl Fn(&T) -> Id) {
    let key = id(&value);
    if let Some(item) = items.iter_mut().find(|item| id(item) == key) {
        *item = value;
    } else {
        items.push(value);
    }
}

fn subject_option(ui: &mut Ui, selection: &mut HashSet<Id>, subject: &Pillar) {
    ui.push_id(subject.id, |ui| {
        let mut selected = selection.contains(&subject.id);
        let label = if subject.archived {
            locale::message("{} (archived)", &[&subject.name])
        } else {
            subject.name.clone()
        };
        if widgets::checkbox(ui, &mut selected, label).changed() {
            if selected {
                selection.insert(subject.id);
            } else {
                selection.remove(&subject.id);
            }
        }
    });
}

fn subject_picker_actions(
    ui: &mut Ui,
    picker: &mut SubjectPicker,
    single_row: bool,
) -> (bool, bool) {
    let selection = |ui: &mut Ui, picker: &mut SubjectPicker| {
        ui.label(locale::text(locale::message(
            "{} selected",
            &[&picker.selected.len()],
        )));
        if !picker.selected.is_empty() {
            let clear = if single_row {
                icons::only(ui, Icon::Close, "Clear selection")
            } else {
                icons::action(ui, Icon::Close, "Clear selection")
            };
            if clear.clicked() {
                picker.selected.clear();
            }
        }
    };
    let actions = |ui: &mut Ui, picker: &SubjectPicker| {
        let can_apply =
            !matches!(picker.purpose, SubjectPickerFor::Focus) || !picker.selected.is_empty();
        let apply = ui
            .add_enabled_ui(can_apply, |ui| {
                widgets::primary_icon(ui, Icon::Done, "Apply selection").clicked()
            })
            .inner;
        let cancel = icons::action(ui, Icon::Close, "Cancel").clicked();
        (apply, cancel)
    };
    if single_row {
        locale::row(ui, false, |ui| {
            selection(ui, picker);
            actions(ui, picker)
        })
        .inner
    } else {
        locale::row(ui, true, |ui| selection(ui, picker));
        locale::row(ui, true, |ui| actions(ui, picker)).inner
    }
}

fn form_heading(ui: &mut Ui, title: &str, description: &str) {
    ui.label(locale::rich(title).size(25.0).strong());
    ui.label(locale::rich(description).weak());
    ui.add_space(6.0);
}

struct FormButtons {
    save: bool,
    cancel: bool,
}

fn form_buttons(ui: &mut Ui, label: &str) -> FormButtons {
    ui.add_space(6.0);
    locale::row(ui, true, |ui| FormButtons {
        save: widgets::primary_icon(ui, Icon::Save, label).clicked(),
        cancel: icons::action(ui, Icon::Close, "Cancel").clicked(),
    })
    .inner
}
