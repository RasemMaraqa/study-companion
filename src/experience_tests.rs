use crate::{
    app::{Screen, StudyApp},
    model::{self, ActiveSpan, Data, FocusMode, Id, Language, Pillar, Theme},
    storage::Store,
    study::Phase,
};
use eframe::egui::{self, Pos2, Rect, vec2};

fn app() -> (tempfile::TempDir, egui::Context, StudyApp) {
    let dir = tempfile::tempdir().unwrap();
    let (store, mut data, _) = Store::open_dir(dir.path()).unwrap();
    data.preferences.welcome_tour_pending = false;
    data.pillars = (0..3)
        .map(|i| Pillar {
            id: Id::new_v4(),
            name: format!("Subject {i} with a descriptive title"),
            description: String::new(),
            color: i,
            custom_color: None,
            folder: String::new(),
            archived: false,
        })
        .collect();
    store.save(&data).unwrap();
    let context = egui::Context::default();
    let app = StudyApp::new(&context, store, data, false);
    (dir, context, app)
}

#[test]
fn navigation_and_all_controls_share_one_clock_and_save_only_once() {
    let (dir, ctx, mut app) = app();
    let subject = app.data.pillars[0].id;
    app.focus.mode = FocusMode::Stopwatch;
    app.start_focus(subject, 0);
    let id = app.clock.as_ref().unwrap().pending.session.id;
    app.start_focus(app.data.pillars[1].id, 0);
    for screen in [
        Screen::Dashboard,
        Screen::Analytics,
        Screen::Roadmap,
        Screen::Activity,
        Screen::Settings,
        Screen::Focus,
    ] {
        app.go(screen);
        app.set_immersive(&ctx, true);
        app.set_immersive(&ctx, false);
        app.toggle_focus_pause();
        assert!(!app.clock.as_ref().unwrap().running());
        app.toggle_focus_pause();
        assert!(app.clock.as_ref().unwrap().running());
        assert_eq!(app.clock.as_ref().unwrap().pending.session.id, id);
    }
    app.finish_active();
    assert!(app.clock.is_none());
    assert!(app.data.pending.is_none());
    let session = app.data.sessions[0].clone();
    app.save_session(session);
    assert_eq!(app.data.sessions.iter().filter(|s| s.id == id).count(), 1);
    drop(app);
    let (_, data, _) = Store::open_dir(dir.path()).unwrap();
    assert_eq!(data.sessions.len(), 1);
}

#[test]
fn pomodoro_records_each_interval_once_and_waits_for_confirmation() {
    let (_dir, _ctx, mut app) = app();
    let subject = app.data.pillars[0].id;
    app.focus.mode = FocusMode::Pomodoro;
    app.start_focus(subject, 1);
    let now = model::now();
    let start = now - chrono::Duration::minutes(1);
    let clock = app.clock.as_mut().unwrap();
    clock.pause();
    clock.pending.session.start = start;
    clock.pending.session.end = now;
    clock.pending.session.spans = vec![ActiveSpan {
        start,
        end: now,
        seconds: 60.0,
    }];
    app.tick_pomodoro();
    app.tick_pomodoro();
    assert_eq!(app.data.sessions.len(), 1);
    assert!(app.clock.is_none());
    assert!(app.rest.is_none());
    let cycle = app.data.workspace.cycle.as_ref().unwrap();
    assert_eq!(cycle.completed, 1);
    assert_eq!(cycle.phase, Phase::Break);
    app.start_rest(5);
    assert!(app.rest.is_some());
    assert_eq!(app.data.sessions.len(), 1);
    app.end_rest();
    assert_eq!(
        app.data.workspace.cycle.as_ref().unwrap().phase,
        Phase::Ready
    );
    assert!(app.clock.is_none());
    assert_eq!(app.data.sessions.len(), 1);
}

#[test]
fn paused_breaks_and_notes_survive_restart_without_recording_the_pause() {
    let (dir, ctx, mut app) = app();
    app.start_rest(5);
    let original = app.rest.as_ref().unwrap().entry.id;
    app.toggle_focus_pause();
    assert!(!app.rest.as_ref().unwrap().running());
    let remaining = app.rest.as_ref().unwrap().remaining();
    let end = app.data.breaks[0].end;
    let note_id = Id::new_v4();
    app.commit(|d| {
        let note = d.workspace.journal.entry(note_id).or_default();
        note.notes.push("Look up this idea later".into());
        note.reflection = "Reviewed pipelines".into();
    });
    drop(app);
    let (store, data, _) = Store::open_dir(dir.path()).unwrap();
    assert_eq!(data.workspace.journal[&note_id].notes.len(), 1);
    let mut app = StudyApp::new(&ctx, store, data, false);
    assert!(!app.rest.as_ref().unwrap().running());
    assert!((app.rest.as_ref().unwrap().remaining() - remaining).abs() < 0.001);
    assert_eq!(app.data.breaks[0].end, end);
    app.toggle_focus_pause();
    assert!(app.rest.as_ref().unwrap().running());
    assert_eq!(app.data.breaks.len(), 2);
    assert_ne!(app.rest.as_ref().unwrap().entry.id, original);
    assert_eq!(app.data.breaks[0].end, end);
    app.end_rest();
    assert!(app.data.workspace.paused_break.is_none());
}

#[test]
fn workspace_round_trips_through_database_and_json_and_older_profiles_default_safely() {
    let (dir, _ctx, mut app) = app();
    let subject = app.data.pillars[0].id;
    let day = model::today();
    app.commit(|d| {
        d.workspace.plan_order.insert(day, vec![subject]);
        d.preferences.focus.hide_digits = true;
        d.preferences.focus.floating_style = 2;
    });
    let db = dir.path().join("export.db");
    app.store.export_database(&app.data, &db).unwrap();
    let imported = Store::import_database(&db).unwrap();
    assert_eq!(imported.workspace.plan_order[&day], vec![subject]);
    assert!(imported.preferences.focus.hide_digits);
    let json = dir.path().join("backup.json");
    app.store.backup(&app.data, &json).unwrap();
    let restored = Store::read(&json).unwrap();
    assert_eq!(restored.preferences.focus.floating_style, 2);
    let mut legacy = serde_json::to_value(Data::default()).unwrap();
    legacy.as_object_mut().unwrap().remove("workspace");
    legacy["preferences"]
        .as_object_mut()
        .unwrap()
        .remove("focus");
    let old: Data = serde_json::from_value(legacy).unwrap();
    assert!(old.workspace.plan_order.is_empty());
    assert!(!old.preferences.focus.auto_continue);
}

#[test]
fn automatic_pomodoro_continuation_uses_a_new_study_record_after_the_break() {
    let (_dir, _ctx, mut app) = app();
    let subject = app.data.pillars[0].id;
    app.data.preferences.focus.auto_continue = true;
    app.focus.mode = FocusMode::Pomodoro;
    app.start_focus(subject, 1);
    let now = model::now();
    let start = now - chrono::Duration::minutes(1);
    let clock = app.clock.as_mut().unwrap();
    clock.pause();
    clock.pending.session.start = start;
    clock.pending.session.end = now;
    clock.pending.session.spans = vec![ActiveSpan {
        start,
        end: now,
        seconds: 60.0,
    }];
    let original = clock.pending.session.id;
    app.tick_pomodoro();
    assert!(app.rest.is_some());
    assert!(app.clock.is_none());
    let mut entry = app.rest.as_ref().unwrap().entry.clone();
    entry.start = now - chrono::Duration::minutes(5);
    entry.end = now - chrono::Duration::seconds(1);
    app.commit(|d| *d.breaks.last_mut().unwrap() = entry.clone());
    app.rest = Some(crate::timer::BreakClock::new(entry));
    app.tick_pomodoro();
    assert!(app.rest.is_none());
    assert!(app.clock.as_ref().unwrap().running());
    assert_ne!(app.clock.as_ref().unwrap().pending.session.id, original);
    assert_eq!(app.data.workspace.cycle.as_ref().unwrap().completed, 1);
    app.tick_pomodoro();
    assert_eq!(app.data.sessions.len(), 1);
    assert_eq!(app.data.breaks.len(), 1);
}

#[test]
fn focus_shortcuts_leave_the_calendar_fullscreen_binding_available() {
    let (_dir, ctx, mut app) = app();
    app.screen = Screen::Activity;
    let _ = ctx.run(
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::F11,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ctx| {
            app.focus_shortcuts(ctx);
            assert!(ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)));
        },
    );
}

#[test]
fn open_note_drafts_are_flushed_once_before_restart() {
    let (dir, _ctx, mut app) = app();
    let id = Id::new_v4();
    app.experience.notes_open = true;
    app.experience.notes_id = Some(id);
    app.experience.notes = vec!["Captured thought".into()];
    app.experience.note = "Unsubmitted draft".into();
    assert!(app.flush_notes());
    assert!(app.flush_notes());
    drop(app);
    let (_, data, _) = Store::open_dir(dir.path()).unwrap();
    assert_eq!(
        data.workspace.journal[&id].notes,
        vec!["Captured thought", "Unsubmitted draft"]
    );
}

#[test]
fn redesigned_views_render_responsively_in_both_languages_and_themes() {
    let (_dir, context, mut app) = app();
    for language in [Language::English, Language::Arabic] {
        app.data.preferences.language = language;
        crate::locale::set(language);
        for theme in [Theme::Dark, Theme::Light] {
            app.data.preferences.theme = theme;
            crate::widgets::appearance(&context, &app.data.preferences);
            for width in [425.0, 760.0, 1180.0, 1680.0] {
                for active in [false, true] {
                    if active && app.clock.is_none() {
                        app.focus.mode = FocusMode::Countdown;
                        app.start_focus(app.data.pillars[0].id, 25);
                    }
                    let output = context.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 1500.0))),
                            ..Default::default()
                        },
                        |ctx| {
                            app.screen = Screen::Dashboard;
                            app.focus_drawer(ctx);
                            egui::CentralPanel::default().show(ctx, |ui| {
                                egui::ScrollArea::vertical().show(ui, |ui| app.dashboard_ui(ui));
                            });
                        },
                    );
                    assert!(!output.shapes.is_empty());
                    assert!(output.shapes.iter().all(|s| s.clip_rect.is_finite()));
                    if active {
                        for appearance in 0..4 {
                            app.data.preferences.focus.appearance = appearance;
                            let output = context.run(
                                egui::RawInput {
                                    screen_rect: Some(Rect::from_min_size(
                                        Pos2::ZERO,
                                        vec2(width, 1500.0),
                                    )),
                                    ..Default::default()
                                },
                                |ctx| {
                                    ctx.data_mut(|d| {
                                        d.insert_temp(
                                            egui::Id::new("focus-appearance"),
                                            app.data.preferences.focus.clone(),
                                        )
                                    });
                                    egui::CentralPanel::default()
                                        .show(ctx, |ui| app.session_environment(ui, false));
                                },
                            );
                            assert!(!output.shapes.is_empty());
                        }
                        app.finish_active();
                    }
                }
            }
        }
    }
    crate::locale::set(Language::English);
}
