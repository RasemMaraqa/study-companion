#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(dead_code)]
#[path = "../src/activity.rs"]
mod activity;
#[path = "../src/analytics/mod.rs"]
mod analytics;
#[path = "../src/app.rs"]
mod app;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/dashboard.rs"]
mod dashboard;
#[path = "../src/database.rs"]
mod database;
#[path = "../src/editors.rs"]
mod editors;
#[path = "../src/experience.rs"]
mod experience;
#[path = "../src/focus.rs"]
mod focus;
#[path = "../src/icons.rs"]
mod icons;
#[path = "../src/locale.rs"]
mod locale;
#[path = "../src/model.rs"]
mod model;
#[path = "../src/onboarding.rs"]
mod onboarding;
#[path = "../src/settings.rs"]
mod settings;
#[path = "../src/storage.rs"]
mod storage;
#[path = "../src/study.rs"]
mod study;
#[path = "../src/theme.rs"]
mod theme;
#[path = "../src/theme_settings.rs"]
mod theme_settings;
#[path = "../src/timer.rs"]
mod timer;
#[path = "../src/widgets.rs"]
mod widgets;
#[path = "../src/workspace.rs"]
mod workspace;

fn main() {
    // This preview always uses a disposable profile and never opens the live data.
    let dir = tempfile::tempdir().unwrap();
    let (store, mut data, _) = storage::Store::open_dir(dir.path()).unwrap();
    data.preferences.welcome_tour_pending = false;
    data.preferences.theme = model::Theme::Dark;
    data.settings.day_minutes = [180; 7];
    let day = model::today();
    let subjects = [
        "Computer architecture",
        "Compilers",
        "Mathematics for engineers",
    ];
    for (i, name) in subjects.into_iter().enumerate() {
        let id = model::Id::new_v4();
        data.pillars.push(model::Pillar {
            id,
            name: name.into(),
            description: "Topics and exercises for this subject.".into(),
            color: i,
            custom_color: None,
            folder: String::new(),
            archived: false,
        });
        data.daily_interests.entry(day).or_default().insert(
            id,
            model::DailyInterest {
                selected: true,
                done: i == 2,
                planned_minutes: [150, 90, 60][i],
            },
        );
        let task = model::StudyTask {
            id: model::Id::new_v4(),
            pillar_id: id,
            title: [
                "Review instruction pipelining",
                "Complete parser design report",
                "Finish problem set 4",
            ][i]
                .into(),
            description: String::new(),
            notes: String::new(),
            priority: model::Priority::Normal,
            status: model::TaskStatus::ToDo,
            due: Some(model::add_days(day, i as i64 + 2)),
        };
        data.tasks.push(task);
        let end = model::now() - chrono::Duration::minutes((3 - i) as i64 * 190);
        let start = end - chrono::Duration::minutes([150, 88, 30][i]);
        data.sessions.push(model::Session {
            id: model::Id::new_v4(),
            pillar_id: id,
            start,
            end,
            intention: "Practice and review".into(),
            task_id: None,
            task_title: String::new(),
            spans: vec![model::ActiveSpan {
                start,
                end,
                seconds: model::seconds_between(start, end),
            }],
            source: "Timer".into(),
        });
    }
    store.save(&data).unwrap();
    eframe::run_native(
        "Study Companion · Disposable Preview",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1660.0, 950.0]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = app::StudyApp::new(&cc.egui_ctx, store, data, false);
            let id = app.data.pillars[0].id;
            app.focus.pillar = Some(id);
            app.focus.mode = model::FocusMode::Countdown;
            app.focus.task = Some(app.data.tasks[0].id);
            app.focus.intention = "Review instruction pipelining".into();
            app.start_focus(id, 25);
            app.screen = app::Screen::Dashboard;
            Ok(Box::new(app))
        }),
    )
    .unwrap();
    drop(dir);
}
