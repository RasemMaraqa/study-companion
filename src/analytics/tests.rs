use std::collections::HashSet;

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};

use crate::model::{ActiveSpan, Language, Pillar, Session, Theme};

use super::*;

pub(super) fn fixture() -> Data {
    let today = model::today();
    let pillars: Vec<_> = ["Computer architecture", "تحليل عددي", "Databases"]
        .into_iter()
        .enumerate()
        .map(|(color, name)| Pillar {
            id: Id::new_v4(),
            name: name.into(),
            description: String::new(),
            color,
            custom_color: None,
            folder: String::new(),
            archived: color == 2,
        })
        .collect();
    let sessions = (1..450)
        .step_by(3)
        .map(|offset| {
            let start = model::day_start(add_days(today, -offset)) + chrono::Duration::hours(18);
            let end = start + chrono::Duration::minutes(48 + offset % 12);
            let seconds = model::seconds_between(start, end);
            Session {
                id: Id::new_v4(),
                pillar_id: pillars[(offset as usize / 3) % pillars.len()].id,
                start,
                end,
                intention: String::new(),
                task_id: None,
                task_title: String::new(),
                spans: vec![ActiveSpan {
                    start,
                    end,
                    seconds,
                }],
                source: "Timer".into(),
            }
        })
        .collect();
    Data {
        pillars,
        sessions,
        ..Data::default()
    }
}

fn frame(
    context: &egui::Context,
    state: &mut AnalyticsState,
    data: &Data,
    width: f32,
    events: Vec<Event>,
) -> (egui::FullOutput, Option<Action>) {
    let mut action = None;
    let output = context.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 960.0))),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(locale::align()), |ui| {
                        ui.set_width(ui.available_width());
                        action = state.show(ui, data);
                    });
                });
            });
        },
    );
    (output, action)
}

fn find_label(shape: &Shape, label: &str) -> Option<Pos2> {
    match shape {
        Shape::Text(shape) if shape.galley.job.text == label => {
            Some(shape.pos + shape.galley.rect.center().to_vec2())
        }
        Shape::Vec(shapes) => shapes.iter().find_map(|shape| find_label(shape, label)),
        _ => None,
    }
}

#[test]
fn all_tabs_render_empty_and_populated_at_compact_and_wide_sizes() {
    for mut data in [Data::default(), fixture()] {
        for (language, theme, width) in [
            (Language::English, Theme::Dark, 1180.0),
            (Language::Arabic, Theme::Light, 425.0),
        ] {
            locale::set(language);
            data.preferences.language = language;
            data.preferences.theme = theme;
            let context = egui::Context::default();
            widgets::set_typefaces(&context);
            widgets::appearance(&context, &data.preferences);
            let mut state = AnalyticsState {
                period: Period::Month,
                compare: true,
                ..AnalyticsState::default()
            };
            for tab in Tab::ALL {
                state.tab = tab;
                let (output, action) = frame(&context, &mut state, &data, width, Vec::new());
                assert!(action.is_none());
                let heading = match tab {
                    Tab::Overview => "Goals & progress",
                    Tab::Subjects => "Study time by subject",
                    Tab::Habits => "Annual study activity",
                    Tab::Journey => "Your study journey",
                };
                let expected = locale::text(heading);
                assert!(
                    output
                        .shapes
                        .iter()
                        .any(|primitive| find_label(&primitive.shape, &expected).is_some()),
                    "{heading}"
                );
            }
        }
    }
    locale::set(Language::English);
}

#[test]
fn clicking_tab_preserves_subject_filter_and_annual_heatmap_links_to_history() {
    locale::set(Language::English);
    let data = fixture();
    let context = egui::Context::default();
    widgets::set_typefaces(&context);
    widgets::appearance(&context, &data.preferences);
    let subjects = HashSet::from([data.pillars[0].id]);
    let mut state = AnalyticsState {
        subjects: subjects.clone(),
        ..AnalyticsState::default()
    };
    let width = 1180.0;
    let (output, _) = frame(&context, &mut state, &data, width, Vec::new());
    let name = locale::text(Tab::Habits.label());
    let tab = output
        .shapes
        .iter()
        .find_map(|shape| find_label(&shape.shape, &name))
        .unwrap();
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(
        &context,
        &mut state,
        &data,
        width,
        vec![Event::PointerMoved(tab), click(tab, true)],
    );
    let (output, _) = frame(&context, &mut state, &data, width, vec![click(tab, false)]);
    assert!(state.tab == Tab::Habits);
    assert_eq!(state.subjects, subjects);

    let january = month_label(year_start(model::today().year()), false);
    let heading = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(shape) if shape.galley.job.text == january => Some(shape.pos),
            _ => None,
        })
        .expect("first month label");
    let year = year_start(model::today().year());
    let offset = model::day_index(year) as f32;
    // The annual chart uses 16-point rows at this window size.
    let cell = heading + vec2(6.0, 26.0 + offset * 16.0);
    let _ = frame(
        &context,
        &mut state,
        &data,
        width,
        vec![Event::PointerMoved(cell), click(cell, true)],
    );
    let (_, action) = frame(&context, &mut state, &data, width, vec![click(cell, false)]);
    assert!(matches!(action, Some(Action::History(selected)) if selected == year));
}
