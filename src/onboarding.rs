use eframe::egui::{self, Ui, Vec2};

use crate::{
    app::Screen,
    icons::{self, Icon},
    locale,
    model::Language,
    widgets,
};

#[derive(Clone, Copy, Default)]
pub struct Tour(usize);

pub enum TourAction {
    Navigate(Tour),
    ChangeLanguage(Language),
    Exit,
}

struct Step {
    screen: Screen,
    icon: Icon,
    title: &'static str,
    description: &'static str,
    tip: Option<&'static str>,
}

const STEPS: [Step; 6] = [
    Step {
        screen: Screen::Dashboard,
        icon: Icon::Book,
        title: "Welcome to Study Companion",
        description: "Take a quick tour to see how to plan your day, focus, and track your study time.",
        tip: None,
    },
    Step {
        screen: Screen::Roadmap,
        icon: Icon::Book,
        title: "Add your first subject",
        description: "In Subjects, choose Add subject and give it a name, like Operating Systems.",
        tip: Some("You can link a folder to keep course files handy."),
    },
    Step {
        screen: Screen::Dashboard,
        icon: Icon::Plan,
        title: "Make a plan for today",
        description: "In Today, choose your subjects, then set a time next to each one.",
        tip: Some("Select a subject in your plan to load its time into Focus."),
    },
    Step {
        screen: Screen::Focus,
        icon: Icon::Timer,
        title: "Start a focus session",
        description: "Choose a subject and start a countdown or count up as you study.",
        tip: Some("Save the session when you finish, then take a break if you need one."),
    },
    Step {
        screen: Screen::Activity,
        icon: Icon::Calendar,
        title: "See where your study time went",
        description: "The calendar shows sessions and breaks. Select a block to see its details.",
        tip: Some("Open Totals to see progress toward your daily and weekly goals."),
    },
    Step {
        screen: Screen::Settings,
        icon: Icon::Settings,
        title: "Set it up your way",
        description: "In Settings, change the language, timer sounds, study goals, and time presets.",
        tip: Some("When you're ready, head to Today and add your first subject."),
    },
];

impl Tour {
    pub fn screen(self) -> Screen {
        STEPS[self.0].screen
    }

    pub fn show(self, ui: &mut Ui, language: Language) -> Option<TourAction> {
        let step = &STEPS[self.0];
        let number = self.0 + 1;
        let first = number == 1;
        let last = number == STEPS.len();
        let rtl = locale::rtl();
        let result = widgets::card(ui, |ui| {
            locale::row(ui, true, |ui| {
                let progress = locale::message("Step {} of {}", &[&number, &STEPS.len()]);
                ui.label(locale::rich(progress).strong().small());
                ui.add(
                    egui::ProgressBar::new(number as f32 / STEPS.len() as f32)
                        .desired_width(96.0)
                        .desired_height(5.0)
                        .fill(widgets::accent(ui)),
                );
            });
            locale::row(ui, true, |ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                let fill = widgets::accent(ui);
                ui.painter().rect_filled(icon_rect, 9.0, fill);
                step.icon.draw(ui, icon_rect, widgets::contrast(fill));
                ui.heading(locale::text(step.title));
            });
            ui.label(locale::rich(step.description));
            if let Some(tip) = step.tip {
                ui.label(locale::rich(tip).weak());
            }
            let mut action = None;
            if first {
                let mut selected = language;
                widgets::select(
                    ui,
                    "tour-language",
                    "Language / اللغة",
                    &mut selected,
                    Language::ALL,
                    |language| language.label().into(),
                );
                if selected != language {
                    action = Some(TourAction::ChangeLanguage(selected));
                }
            }
            ui.add_space(3.0);
            locale::row(ui, true, |ui| {
                if !first
                    && icons::action(ui, if rtl { Icon::Next } else { Icon::Previous }, "Back")
                        .clicked()
                {
                    action = Some(TourAction::Navigate(Self(self.0 - 1)));
                }
                if icons::action(ui, Icon::Close, "Skip tour").clicked() {
                    action = Some(TourAction::Exit);
                }
                let (icon, label) = match (first, last) {
                    (true, _) => (Icon::Play, "Start tour"),
                    (_, true) => (Icon::Done, "Start using the app"),
                    _ => (if rtl { Icon::Previous } else { Icon::Next }, "Next"),
                };
                if widgets::primary_icon(ui, icon, label).clicked() {
                    action = Some(if last {
                        TourAction::Exit
                    } else {
                        TourAction::Navigate(Self(self.0 + 1))
                    });
                }
            });
            action
        });
        ui.add_space(10.0);
        result
    }
}
