//! Persisted daily workflow state. Old profiles load this as an empty workspace.
use crate::model::{Data, Id};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StudyWorkspace {
    pub plan_order: BTreeMap<NaiveDate, Vec<Id>>,
    pub journal: BTreeMap<Id, Journal>,
    pub cycle: Option<Cycle>,
    pub paused_break: Option<PausedBreak>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PausedBreak {
    pub entry: crate::model::StudyBreak,
    pub remaining: f64,
    pub total: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Journal {
    pub notes: Vec<String>,
    pub reflection: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FocusPreferences {
    pub drawer_visible: bool,
    pub drawer_width: f32,
    pub appearance: u8,
    pub backdrop: u8,
    pub background: String,
    pub dim: f32,
    pub hide_digits: bool,
    pub floating_style: u8,
    pub floating_position: Option<[f32; 2]>,
    pub floating_opacity: f32,
    pub always_on_top: bool,
    pub study_minutes: u16,
    pub short_break: u16,
    pub long_break: u16,
    pub intervals: u16,
    pub auto_continue: bool,
    pub repeat: bool,
    pub return_to_today: bool,
    pub shortcuts: [bool; 6],
}

impl Default for FocusPreferences {
    fn default() -> Self {
        Self {
            drawer_visible: true,
            drawer_width: 360.0,
            appearance: 0,
            backdrop: 1,
            background: String::new(),
            dim: 0.65,
            hide_digits: false,
            floating_style: 1,
            floating_position: None,
            floating_opacity: 1.0,
            always_on_top: true,
            study_minutes: 25,
            short_break: 5,
            long_break: 15,
            intervals: 4,
            auto_continue: false,
            repeat: false,
            return_to_today: false,
            shortcuts: [false; 6],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Study,
    Break,
    Ready,
    Complete,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cycle {
    pub subject: Id,
    pub task: Option<Id>,
    pub intention: String,
    pub completed: u16,
    pub phase: Phase,
}

impl Cycle {
    pub fn after_break(&mut self, preferences: &FocusPreferences) {
        if self.completed >= preferences.intervals {
            if preferences.repeat {
                self.completed = 0;
                self.phase = Phase::Ready;
            } else {
                self.phase = Phase::Complete;
            }
        } else {
            self.phase = Phase::Ready;
        }
    }
}

pub fn plan(data: &Data, day: NaiveDate) -> Vec<Id> {
    let mut ids: Vec<_> = data
        .pillars
        .iter()
        .filter(|p| !p.archived)
        .filter(|p| {
            data.daily_interests
                .get(&day)
                .and_then(|v| v.get(&p.id))
                .is_some_and(|v| v.selected)
        })
        .map(|p| p.id)
        .collect();
    let order = data.workspace.plan_order.get(&day);
    ids.sort_by(|a, b| {
        let position = |id: &Id| {
            order
                .and_then(|v| v.iter().position(|v| v == id))
                .unwrap_or(usize::MAX)
        };
        position(a)
            .cmp(&position(b))
            .then_with(|| data.pillar_name(*a).cmp(data.pillar_name(*b)))
    });
    ids
}

pub fn next_subject(data: &Data) -> Option<Id> {
    let day = crate::model::today();
    plan(data, day)
        .into_iter()
        .find(|id| !data.daily_interests[&day][id].done)
}

pub fn next_after(data: &Data, current: Id) -> Option<Id> {
    let day = crate::model::today();
    let order = plan(data, day);
    let start = order
        .iter()
        .position(|id| *id == current)
        .map_or(0, |i| i + 1);
    order
        .into_iter()
        .skip(start)
        .find(|id| !data.daily_interests[&day][id].done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipping_the_final_break_respects_the_repeat_preference() {
        let mut preferences = FocusPreferences::default();
        let mut cycle = Cycle {
            subject: Id::new_v4(),
            task: None,
            intention: String::new(),
            completed: 4,
            phase: Phase::Break,
        };
        cycle.after_break(&preferences);
        assert_eq!(cycle.phase, Phase::Complete);
        assert_eq!(cycle.completed, 4);
        preferences.repeat = true;
        cycle.after_break(&preferences);
        assert_eq!(cycle.phase, Phase::Ready);
        assert_eq!(cycle.completed, 0);
    }
    #[test]
    fn saved_order_and_explicit_completion_are_independent_of_duration() {
        let mut data = Data::default();
        data.pillars = (0..3)
            .map(|i| crate::model::Pillar {
                id: Id::new_v4(),
                name: format!("Subject {i}"),
                description: String::new(),
                color: i,
                custom_color: None,
                folder: String::new(),
                archived: false,
            })
            .collect();
        let day = crate::model::today();
        let ids: Vec<_> = data
            .pillars
            .iter_mut()
            .map(|p| {
                p.archived = false;
                p.id
            })
            .collect();
        for id in &ids {
            data.daily_interests.entry(day).or_default().insert(
                *id,
                crate::model::DailyInterest {
                    selected: true,
                    done: false,
                    planned_minutes: 1,
                },
            );
        }
        data.workspace
            .plan_order
            .insert(day, vec![ids[2], ids[0], ids[1]]);
        assert_eq!(plan(&data, day), vec![ids[2], ids[0], ids[1]]);
        assert_eq!(next_subject(&data), Some(ids[2]));
        data.daily_interests
            .get_mut(&day)
            .unwrap()
            .get_mut(&ids[2])
            .unwrap()
            .done = true;
        assert_eq!(next_subject(&data), Some(ids[0]));
        assert_eq!(plan(&data, day)[0], ids[2]);
    }
}
