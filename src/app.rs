use crate::locale;

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

use chrono::NaiveDate;
use eframe::egui::{self, Button, Frame, Key, Margin, Modifiers, Stroke, Ui, Vec2};

use crate::{
    analytics::AnalyticsState,
    calendar::CalendarState,
    editors::{Confirmation, Dialog},
    focus::{FocusDraft, WIDE_FOCUS_WIDTH},
    icons::Icon,
    model::{self, AlertSound, DailyInterest, Data, HomePage, Id, Pending, Session},
    onboarding::{Tour, TourAction},
    settings::SettingsDraft,
    storage::Store,
    timer::{BreakClock, FocusClock},
    widgets::{self, CONTROL_RADIUS, rgb},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Dashboard,
    Activity,
    Analytics,
    Roadmap,
    Settings,
    Focus,
}

impl Screen {
    const NAV: [(Self, Key, &'static str); 6] = [
        (Self::Dashboard, Key::Num1, "Ctrl+1"),
        (Self::Focus, Key::F, "Ctrl+F"),
        (Self::Roadmap, Key::Num4, "Ctrl+4"),
        (Self::Activity, Key::Num2, "Ctrl+2"),
        (Self::Analytics, Key::Num6, "Ctrl+6"),
        (Self::Settings, Key::Num5, "Ctrl+5"),
    ];

    fn icon(self) -> Icon {
        match self {
            Self::Dashboard => Icon::Calendar,
            Self::Focus => Icon::Timer,
            Self::Roadmap => Icon::Book,
            Self::Activity => Icon::Calendar,
            Self::Analytics => Icon::Chart,
            Self::Settings => Icon::Settings,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Today",
            Self::Activity => "Calendar",
            Self::Analytics => "Analytics",
            Self::Roadmap => "Subjects",
            Self::Settings => "Settings",
            Self::Focus => "Focus",
        }
    }
}

impl From<HomePage> for Screen {
    fn from(page: HomePage) -> Self {
        match page {
            HomePage::Dashboard => Self::Dashboard,
            HomePage::Activity => Self::Activity,
            HomePage::Workspace | HomePage::Roadmap => Self::Roadmap,
        }
    }
}

#[derive(Clone, Copy)]
pub enum FileAction {
    Backup,
    Restore,
    ExportDatabase,
    ImportDatabase,
    ImportTheme,
    ExportTheme,
    Export,
    Folder(Id),
    OpenFile(Id),
}

struct FileJob {
    action: FileAction,
    result: Receiver<Option<PathBuf>>,
}

pub struct StudyApp {
    pub experience: crate::experience::Experience,
    pub store: Store,
    pub data: Data,
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    pub roadmap_pillar: Option<Id>,
    pub subject_search: String,
    pub completed_tasks: bool,
    pub archived_pillars: bool,
    pub activity_day: NaiveDate,
    pub activity_filter: HashSet<Id>,
    pub analytics: AnalyticsState,
    pub activity_search: String,
    pub calendar: CalendarState,
    pub focus: FocusDraft,
    pub focus_only: bool,
    pub floating_timer: bool,
    pub floating_timer_position: Option<egui::Pos2>,
    pub break_selected: bool,
    pub clock: Option<FocusClock>,
    pub rest: Option<BreakClock>,
    pub finish_message: Option<String>,
    pub break_minutes: u16,
    pub settings: SettingsDraft,
    tour: Option<Tour>,
    file_picker: rfd::FileDialog,
    file_job: Option<FileJob>,
    toast: Option<(String, bool, Instant)>,
    checkpoint_failed: bool,
}

impl StudyApp {
    pub fn new(ctx: &egui::Context, store: Store, data: Data, migrated: bool) -> Self {
        widgets::set_typefaces(ctx);
        widgets::appearance(ctx, &data.preferences);
        let rest = if data.pending.is_none() {
            data.workspace
                .paused_break
                .as_ref()
                .map(|p| BreakClock::paused(p.entry.clone(), p.remaining, p.total))
                .or_else(|| BreakClock::recover(&data.breaks))
        } else {
            None
        };
        let tour =
            (data.preferences.welcome_tour_pending && data.pending.is_none() && rest.is_none())
                .then(Tour::default);
        let screen = if data.pending.is_some() || rest.is_some() {
            Screen::Focus
        } else if let Some(tour) = tour {
            tour.screen()
        } else {
            data.preferences.home_page.into()
        };
        let mut app = Self {
            experience: crate::experience::Experience::default(),
            focus: FocusDraft::new(&data),
            focus_only: false,
            floating_timer: false,
            floating_timer_position: data
                .preferences
                .focus
                .floating_position
                .map(|p| egui::pos2(p[0], p[1])),
            break_selected: false,
            settings: SettingsDraft::from(&data),
            tour,
            store,
            break_minutes: data.settings.break_minutes,
            data,
            screen,
            dialog: None,
            roadmap_pillar: None,
            subject_search: String::new(),
            completed_tasks: false,
            archived_pillars: false,
            activity_day: model::today(),
            activity_filter: HashSet::new(),
            analytics: AnalyticsState::default(),
            activity_search: String::new(),
            calendar: CalendarState::default(),
            clock: None,
            rest,
            finish_message: None,
            file_picker: rfd::FileDialog::new(),
            file_job: None,
            toast: None,
            checkpoint_failed: false,
        };
        if migrated {
            app.notice("Your study data was imported from the previous version.");
        }
        app
    }

    pub fn go(&mut self, screen: Screen) {
        self.screen = screen;
        if screen != Screen::Activity {
            self.calendar.expanded = false;
        }
        if screen != Screen::Focus {
            self.focus_only = false;
        }
    }

    pub fn in_welcome_tour(&self) -> bool {
        self.tour.is_some()
    }

    fn show_welcome_tour(&mut self, ui: &mut Ui) {
        let Some(tour) = self.tour else { return };
        let action = tour.show(ui, self.data.preferences.language);
        match action {
            Some(TourAction::Navigate(step)) => {
                self.tour = Some(step);
                self.go(step.screen());
            }
            Some(TourAction::ChangeLanguage(language)) => {
                if self.commit(|data| data.preferences.language = language) {
                    self.settings = SettingsDraft::from(&self.data);
                }
            }
            Some(TourAction::Exit) => {
                if self.commit(|data| data.preferences.welcome_tour_pending = false) {
                    self.settings = SettingsDraft::from(&self.data);
                    self.tour = None;
                    self.go(self.data.preferences.home_page.into());
                }
            }
            None => return,
        }
        ui.ctx().request_repaint();
    }

    pub fn notice(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), false, Instant::now()));
    }
    pub fn error(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), true, Instant::now()));
    }

    pub fn commit(&mut self, change: impl FnOnce(&mut Data)) -> bool {
        let mut data = self.data.clone();
        change(&mut data);
        match self.store.save(&data) {
            Ok(()) => {
                self.data = data;
                self.analytics.invalidate();
                self.experience.daily = None;
                true
            }
            Err(error) => {
                self.error(locale::message(
                    "Could not save your changes. {}",
                    &[&(error)],
                ));
                false
            }
        }
    }

    pub fn checkpoint(&mut self) -> bool {
        let Some(clock) = self.clock.as_mut() else {
            return true;
        };
        clock.last_checkpoint = Instant::now();
        let pending = clock.snapshot();
        match self.store.save_pending(&pending) {
            Ok(()) => {
                self.data.pending = Some(pending);
                self.checkpoint_failed = false;
                true
            }
            Err(error) => {
                if !self.checkpoint_failed {
                    self.error(locale::message(
                        "The timer could not save a checkpoint. {}",
                        &[&(error)],
                    ));
                }
                self.checkpoint_failed = true;
                false
            }
        }
    }

    pub fn set_interest(&mut self, day: NaiveDate, pillar: Id, interest: DailyInterest) -> bool {
        let interest = (interest.selected || interest.done || interest.planned_minutes > 0)
            .then_some(interest);
        if let Err(error) = self.store.set_interest(day, pillar, interest) {
            self.error(locale::message(
                "Could not save today’s study plan. {}",
                &[&(error)],
            ));
            return false;
        }
        if let Some(interest) = interest {
            self.data
                .daily_interests
                .entry(day)
                .or_default()
                .insert(pillar, interest);
        } else if let Some(interests) = self.data.daily_interests.get_mut(&day) {
            interests.remove(&pillar);
            if interests.is_empty() {
                self.data.daily_interests.remove(&day);
            }
        }
        true
    }

    pub fn save_session(&mut self, session: Session) {
        if session.seconds() <= 0.0 {
            self.error("Study for a moment before saving the session.");
            return;
        }
        let saved_id = session.id;
        let result = locale::message(
            "{} logged for {}",
            &[
                &(model::duration(session.seconds())),
                &(self.data.pillar_name(session.pillar_id)),
            ],
        );
        if self.commit(|data| {
            if !data.sessions.iter().any(|s| s.id == session.id) {
                data.sessions.push(session.clone());
            }
            data.pending = None;
            data.workspace.cycle = None;
        }) {
            self.experience.completion = Some(saved_id);
            self.experience.reflection = self
                .data
                .workspace
                .journal
                .get(&saved_id)
                .map(|j| j.reflection.clone())
                .unwrap_or_default();
            self.clock = None;
            self.checkpoint_failed = false;
            self.focus.intention.clear();
            self.activity_day = model::today();
            self.notice(result);
            if self.data.preferences.focus.return_to_today {
                self.go(Screen::Dashboard);
            } else {
                self.go(Screen::Focus);
            }
        }
    }

    pub fn begin_clock(&mut self, pending: Pending, recovered: bool) {
        self.clock = Some(FocusClock::new(pending, recovered));
        self.checkpoint_failed = false;
    }

    pub fn file(&mut self, action: FileAction, ctx: &egui::Context) {
        if self.file_job.is_some() {
            return;
        }
        if matches!(action, FileAction::ImportDatabase) && self.data.pending.is_some() {
            self.error("Finish or discard the current focus session before importing a database.");
            return;
        }
        let mut picker = self.file_picker.clone();
        match action {
            FileAction::Backup => {
                picker = picker
                    .set_title(locale::translate("Create Study Companion backup"))
                    .add_filter(locale::translate("Study Companion backup"), &["json"])
                    .set_file_name(format!("Study Companion backup {}.json", model::today()));
            }
            FileAction::Restore => {
                picker = picker
                    .set_title(locale::translate("Restore Study Companion backup"))
                    .add_filter(locale::translate("Study Companion backup"), &["json"]);
            }
            FileAction::ExportDatabase => {
                picker = picker
                    .set_title(locale::translate("Export Study Companion database"))
                    .add_filter(locale::translate("Study Companion database"), &["db"])
                    .set_file_name(format!("Study Companion {}.db", model::today()));
            }
            FileAction::ImportDatabase => {
                picker = picker
                    .set_title(locale::translate("Import Study Companion database"))
                    .add_filter(
                        locale::translate("SQLite databases"),
                        &["db", "sqlite", "sqlite3"],
                    );
            }
            FileAction::ImportTheme | FileAction::ExportTheme => {
                let title = if matches!(action, FileAction::ImportTheme) {
                    "Import theme"
                } else {
                    "Export theme"
                };
                picker = picker
                    .set_title(locale::translate(title))
                    .add_filter("JSON", &["json"]);
                if matches!(action, FileAction::ExportTheme) {
                    picker = picker.set_file_name(format!(
                        "{}.study-theme.json",
                        self.settings.selected_theme().id
                    ));
                }
            }
            FileAction::Export => {
                picker = picker
                    .set_title(locale::translate("Export study history"))
                    .add_filter("CSV", &["csv"])
                    .set_file_name(format!("Study history {}.csv", model::today()));
            }
            FileAction::Folder(id) | FileAction::OpenFile(id) => {
                let Some(pillar) = self.data.pillar(id) else {
                    return;
                };
                let path = PathBuf::from(&pillar.folder);
                if path.is_dir() {
                    picker = picker.set_directory(path);
                }
                picker = picker.set_title(locale::translate(
                    if matches!(action, FileAction::Folder(_)) {
                        "Link a study folder"
                    } else {
                        "Open a study file"
                    },
                ));
            }
        }
        let (sender, result) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let selected = match action {
                FileAction::Backup
                | FileAction::Export
                | FileAction::ExportDatabase
                | FileAction::ExportTheme => picker.save_file(),
                FileAction::Restore
                | FileAction::ImportDatabase
                | FileAction::ImportTheme
                | FileAction::OpenFile(_) => picker.pick_file(),
                FileAction::Folder(_) => picker.pick_folder(),
            };
            let _ = sender.send(selected);
            ctx.request_repaint();
        });
        self.file_job = Some(FileJob { action, result });
    }

    fn poll_file(&mut self) {
        let Some(job) = &self.file_job else { return };
        let action = job.action;
        let result = match job.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            other => other,
        };
        self.file_job = None;
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(_) => {
                self.error("The Windows file picker could not return a selection.");
                return;
            }
        };
        let outcome = match action {
            FileAction::Backup | FileAction::ExportDatabase => {
                let mut snapshot = self.data.clone();
                if let Some(clock) = &self.clock {
                    snapshot.pending = Some(clock.snapshot());
                }
                if matches!(action, FileAction::ExportDatabase) {
                    self.store
                        .export_database(&snapshot, &path)
                        .map(|()| "Database exported.")
                } else {
                    self.store
                        .backup(&snapshot, &path)
                        .map(|()| "Backup saved.")
                }
            }
            FileAction::Export => self
                .store
                .export(&self.data, &path)
                .map(|()| "Study history exported."),
            FileAction::Restore => match Store::read(&path) {
                Ok(data) => {
                    self.dialog = Some(Dialog::confirm(Confirmation::Restore(Box::new(data))));
                    return;
                }
                Err(error) => Err(error),
            },
            FileAction::ImportDatabase => match Store::import_database(&path) {
                Ok(data) => {
                    self.dialog = Some(Dialog::confirm(Confirmation::Import(Box::new(data))));
                    return;
                }
                Err(error) => Err(error),
            },
            FileAction::ImportTheme => match Store::read_theme(&path) {
                Ok(definition) => {
                    self.settings.import_theme(definition);
                    return;
                }
                Err(error) => {
                    self.error(locale::message(
                        "Could not import theme. {}",
                        &[&locale::translate(&error.to_string())],
                    ));
                    return;
                }
            },
            FileAction::ExportTheme => self
                .store
                .export_theme(self.settings.selected_theme(), &path)
                .map(|()| "Theme exported."),
            FileAction::Folder(id) => {
                if self.commit(|data| {
                    if let Some(pillar) = data.pillars.iter_mut().find(|p| p.id == id) {
                        pillar.folder = path.to_string_lossy().into_owned();
                    }
                }) {
                    self.notice("Folder linked.");
                }
                return;
            }
            FileAction::OpenFile(_) => {
                self.open_path(path);
                return;
            }
        };
        match outcome {
            Ok(message) => self.notice(message),
            Err(error) => self.error(locale::message(
                "The file operation could not be completed. {}",
                &[&(error)],
            )),
        }
    }

    pub fn open_path(&mut self, path: impl AsRef<std::ffi::OsStr>) {
        if let Err(error) = open::that_detached(path) {
            self.error(locale::message(
                "Windows could not open this item. {}",
                &[&(error)],
            ));
        }
    }

    pub fn restore(&mut self, mut data: Data, ctx: &egui::Context, message: &str) -> bool {
        data.preferences.welcome_tour_pending = self.data.preferences.welcome_tour_pending;
        if !self.commit(|current| *current = data) {
            return false;
        }
        self.clock = None;
        self.rest = if self.data.pending.is_none() {
            BreakClock::recover(&self.data.breaks)
        } else {
            None
        };
        self.finish_message = None;
        self.break_selected = false;
        self.checkpoint_failed = false;
        self.roadmap_pillar = None;
        self.subject_search.clear();
        self.completed_tasks = false;
        self.archived_pillars = false;
        self.activity_filter.clear();
        self.analytics = AnalyticsState::default();
        self.activity_search.clear();
        self.calendar = CalendarState::default();
        self.activity_day = model::today();
        self.experience = crate::experience::Experience::default();
        self.settings = SettingsDraft::from(&self.data);
        self.focus = FocusDraft::new(&self.data);
        widgets::appearance(ctx, &self.data.preferences);
        self.go(if self.data.pending.is_some() || self.rest.is_some() {
            Screen::Focus
        } else {
            Screen::Dashboard
        });
        self.notice(message);
        true
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let fill = widgets::accent(ui);
        let navigation = widgets::colors(ui).navigation;
        let rail = rgb(navigation.fill);
        let selected = rgb(navigation.pressed);
        let ink = rgb(navigation.text);
        locale::row(ui, false, |ui| {
            let (mark, _) = ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::hover());
            ui.painter().rect_filled(mark, 13_u8, fill);
            Icon::Book.paint(ui, mark.center(), 23.0, widgets::contrast(fill));
            ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                let brand = if locale::rtl() { "رفيق" } else { "Study" };
                ui.label(locale::rich(brand).heading().size(20.0).color(ink));
                ui.label(locale::rich("Companion").color(ink).small());
            });
        });
        ui.add_space(26.0);
        for (screen, _, shortcut) in Screen::NAV {
            if screen == Screen::Settings {
                ui.add_space(14.0);
            }
            let active = self.screen == screen;
            let mut label = locale::rich(screen.label()).color(ink);
            if active {
                label = label.strong();
            }
            let icon_id = ui.id().with(("navigation-icon", screen as u8));
            let response = ui
                .scope(|ui| {
                    let visuals = &mut ui.visuals_mut().widgets;
                    visuals.inactive.weak_bg_fill = if active { selected } else { rail };
                    visuals.inactive.bg_stroke = Stroke::NONE;
                    visuals.hovered.weak_bg_fill = rgb(navigation.hover);
                    visuals.hovered.bg_stroke = Stroke::NONE;
                    visuals.active.weak_bg_fill = selected;
                    visuals.active.bg_stroke = Stroke::new(2.0_f32, ink);
                    let icon = egui::Atom::custom(icon_id, Vec2::splat(17.0));
                    let content = if locale::rtl() {
                        Button::new((egui::Atom::grow(), label, icon))
                    } else {
                        Button::new((icon, label)).right_text("")
                    };
                    let button = content
                        .corner_radius(CONTROL_RADIUS)
                        .min_size(Vec2::new(width, 42.0))
                        .atom_ui(ui);
                    if let Some(rect) = button.rect(icon_id) {
                        screen.icon().draw(ui, rect, ink);
                    }
                    button.response
                })
                .inner
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(shortcut);
            if active {
                let edge = if locale::rtl() {
                    response.rect.right_center() - Vec2::new(3.0, 0.0)
                } else {
                    response.rect.left_center() + Vec2::new(3.0, 0.0)
                };
                let marker = egui::Rect::from_center_size(edge, Vec2::new(3.0, 19.0));
                ui.painter().rect_filled(marker, 2, ink);
            }
            if response.clicked() {
                self.go(screen);
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.experience.notes_open || self.experience.appearance_open {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                if self.experience.notes_open {
                    if self.flush_notes() {
                        self.experience.notes_open = false;
                    }
                } else {
                    self.experience.appearance_open = false;
                }
            }
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if self.dialog.is_some() || self.file_job.is_some() || self.in_welcome_tour() {
            return;
        }
        if self.focus_only && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.set_immersive(ctx, false);
        }
        if self.screen == Screen::Activity {
            if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F11)) {
                self.calendar.expanded = !self.calendar.expanded;
            }
            if self.calendar.expanded
                && !egui::Popup::is_any_open(ctx)
                && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.calendar.expanded = false;
            }
        }
        if ctx.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::Num3)) {
            self.go(Screen::Roadmap);
        }
        for (screen, key, _) in Screen::NAV {
            if ctx.input_mut(|input| input.consume_key(Modifiers::CTRL, key)) {
                self.go(screen);
            }
        }
    }

    fn page(&mut self, ui: &mut Ui) {
        match self.screen {
            Screen::Dashboard => self.dashboard_ui(ui),
            Screen::Activity => self.activity_ui(ui),
            Screen::Analytics => self.analytics_ui(ui),
            Screen::Roadmap => self.roadmap_ui(ui),
            Screen::Settings => self.settings_ui(ui),
            Screen::Focus => self.focus_ui(ui),
        }
    }
}

impl eframe::App for StudyApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let was_rtl = locale::rtl();
        locale::set(self.data.preferences.language);
        if was_rtl != locale::rtl() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                locale::translate("Study Companion").to_owned(),
            ));
        }
        let navigation = if locale::rtl() {
            egui::SidePanel::right("navigation")
        } else {
            egui::SidePanel::left("navigation")
        };
        self.file_picker = rfd::FileDialog::new().set_parent(frame);
        self.poll_file();
        self.tick_timers(ctx);
        if self.file_job.is_none() {
            self.focus_shortcuts(ctx);
        }
        self.shortcuts(ctx);
        if self.experience.immersive_sent != self.focus_only {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.focus_only));
            self.experience.immersive_sent = self.focus_only;
        }
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::new("focus-appearance"),
                self.data.preferences.focus.clone(),
            )
        });
        if ctx.input(|input| input.viewport().close_requested())
            && (!self.flush_notes() || !self.checkpoint())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.error("The timer checkpoint could not be saved. Check that your local data folder is writable.");
        }
        let window_width = ctx.content_rect().width();
        let expanded = self.screen == Screen::Activity && self.calendar.expanded;
        let expansion =
            ctx.animate_bool_with_time(egui::Id::new("calendar-expansion"), expanded, 0.18);
        let navigation_width = (window_width * 0.164).clamp(166.0, 226.0) * (1.0 - expansion);
        let gutter = egui::lerp((window_width * 0.024).clamp(16.0, 42.0)..=12.0, expansion) as i8;
        let tour_active = self.in_welcome_tour();
        if !self.focus_only && navigation_width >= 1.0 {
            let rail_margin = (14.0 * (1.0 - expansion)) as i8;
            navigation
                .resizable(false)
                .exact_width(navigation_width)
                .frame(
                    Frame::new()
                        .fill(rgb(widgets::mode_colors(
                            ctx,
                            ctx.style().visuals.dark_mode,
                        )
                        .navigation
                        .fill))
                        .inner_margin(Margin::symmetric(rail_margin, 19)),
                )
                .show(ctx, |ui| {
                    if expansion > 0.0 {
                        return;
                    }
                    if tour_active {
                        ui.visuals_mut().disabled_alpha = 0.78;
                    }
                    ui.add_enabled_ui(
                        self.file_job.is_none() && self.dialog.is_none() && !tour_active,
                        |ui| {
                            if self.screen != Screen::Focus && self.focus_available() {
                                egui::TopBottomPanel::bottom("sidebar-session")
                                    .frame(Frame::NONE)
                                    .show_inside(ui, |ui| self.mini_timer(ui));
                            }
                            egui::ScrollArea::vertical()
                                .id_salt("sidebar-scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| self.sidebar(ui));
                        },
                    );
                });
        }
        self.focus_drawer(ctx);
        egui::CentralPanel::default()
            .frame(
                Frame::central_panel(&ctx.style())
                    .inner_margin(Margin::symmetric(gutter, gutter.min(28))),
            )
            .show(ctx, |ui| {
                self.show_welcome_tour(ui);
                if self.file_job.is_some() {
                    ui.label(locale::text("Waiting for the Windows file picker…"));
                }
                let enabled = self.file_job.is_none() && self.dialog.is_none() && !tour_active;
                if tour_active {
                    ui.visuals_mut().disabled_alpha = 0.78;
                }
                if expanded {
                    ui.add_enabled_ui(enabled, |ui| {
                        ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                            ui.set_width(ui.available_width());
                            self.activity_calendar(ui);
                        });
                    });
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt(("page", self.screen.label()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let available = ui.available_width();
                        let max_width = match self.screen {
                            Screen::Focus
                                if self.focus_only
                                    || self.rest.is_some()
                                    || available < WIDE_FOCUS_WIDTH =>
                            {
                                760.0
                            }
                            Screen::Focus => 1280.0,
                            Screen::Activity | Screen::Analytics => 1580.0,
                            Screen::Settings => 1080.0,
                            _ => 1330.0,
                        };
                        let width = available.min(max_width);
                        let page = |ui: &mut Ui| {
                            ui.set_width(width);
                            ui.add_enabled_ui(enabled, |ui| {
                                ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                                    ui.set_width(width);
                                    self.page(ui);
                                });
                            });
                        };
                        let inset =
                            ((available - width) / 2.0 - ui.spacing().item_spacing.x).max(0.0);
                        if inset >= 1.0 {
                            ui.horizontal_top(|ui| {
                                ui.add_space(inset);
                                ui.vertical(page);
                            });
                        } else {
                            ui.vertical(page);
                        }
                    });
            });
        self.focus_overlays(ctx);
        self.show_dialog(ctx);
        self.show_floating_timer(ctx, self.dialog.is_none() && self.file_job.is_none());
        if let Some((message, error, shown)) = &self.toast {
            let timeout = Duration::from_secs(if *error { 10 } else { 4 });
            if shown.elapsed() < timeout {
                ctx.request_repaint_after(timeout.saturating_sub(shown.elapsed()));
                egui::Area::new(egui::Id::new("notice"))
                    .anchor(egui::Align2::RIGHT_BOTTOM, [-17.0, -15.0])
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .show(ctx, |ui| {
                        Frame::popup(ui.style())
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_max_width(365.0);
                                let color = if *error {
                                    ui.visuals().error_fg_color
                                } else {
                                    ui.visuals().text_color()
                                };
                                ui.label(locale::rich(message).color(color).strong());
                            });
                    });
            }
        }
        if self.file_job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        let next_day = model::day_start(model::add_days(model::today(), 1));
        let until_midnight = (next_day - model::now())
            .num_milliseconds()
            .clamp(50, 30_000);
        ctx.request_repaint_after(Duration::from_millis(until_midnight as u64));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_notes();
        if self.floating_timer {
            self.toggle_floating_timer();
        }
        self.checkpoint();
    }
}

pub fn play_alert(sound: AlertSound) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        let wave: &'static [u8] = match sound {
            AlertSound::Alarm => include_bytes!("../assets/sounds/alarm.wav"),
            AlertSound::Chime => include_bytes!("../assets/sounds/chime.wav"),
            AlertSound::Bell => include_bytes!("../assets/sounds/bell.wav"),
        };
        // SND_MEMORY reads a WAV image. The embedded bytes live for the whole process,
        // so they are still valid after this asynchronous call returns.
        unsafe {
            PlaySoundA(
                wave.as_ptr(),
                std::ptr::null_mut(),
                SND_ASYNC | SND_MEMORY | SND_NODEFAULT,
            ) != 0
        }
    }
    #[cfg(not(windows))]
    {
        let _ = sound;
        false
    }
}
