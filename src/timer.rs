use std::time::{Duration, Instant};

use crate::model::{ActiveSpan, Pending, StudyBreak, Timestamp, now, seconds_between};

pub struct FocusClock {
    pub pending: Pending,
    run: Option<(Instant, Timestamp)>,
    pub last_checkpoint: Instant,
    pub alerted: bool,
}

pub struct FocusReading {
    pub elapsed: f64,
    pub target: Option<f64>,
    pub running: bool,
}

impl FocusReading {
    pub fn displayed_seconds(&self) -> f64 {
        self.target.map_or(self.elapsed, |target| {
            (target - self.elapsed).max(0.0).ceil()
        })
    }

    pub fn reached(&self) -> bool {
        self.target.is_some_and(|target| self.elapsed >= target)
    }
}

impl FocusClock {
    pub fn new(pending: Pending, recovered: bool) -> Self {
        let alerted = recovered
            && pending.target_minutes > 0
            && (pending.continuing
                || pending.session.seconds() >= f64::from(pending.target_minutes) * 60.0);
        let mut clock = Self {
            pending,
            run: None,
            last_checkpoint: Instant::now(),
            alerted,
        };
        clock.resume();
        clock
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    pub fn resume(&mut self) {
        if self.run.is_none() {
            self.run = Some((Instant::now(), now().max(self.pending.session.end)));
        }
    }

    pub fn pause(&mut self) {
        if self.running() {
            self.pending = self.snapshot();
            self.run = None;
        }
    }

    pub fn seconds(&self) -> f64 {
        self.pending.session.seconds()
            + self
                .run
                .map_or(0.0, |(started, _)| started.elapsed().as_secs_f64())
    }

    pub fn reading(&self) -> FocusReading {
        FocusReading {
            elapsed: self.seconds(),
            target: (self.pending.target_minutes > 0 && !self.pending.continuing)
                .then_some(f64::from(self.pending.target_minutes) * 60.0),
            running: self.running(),
        }
    }

    pub fn snapshot(&self) -> Pending {
        let mut pending = self.pending.clone();
        if let Some((started, start)) = self.run {
            let elapsed = started.elapsed();
            if elapsed > Duration::ZERO {
                let length =
                    chrono::Duration::from_std(elapsed).expect("timer duration fits chrono");
                let end = start + length;
                pending.session.end = end;
                pending.session.spans.push(ActiveSpan {
                    start,
                    end,
                    seconds: elapsed.as_secs_f64(),
                });
            }
        }
        pending
    }
}

pub struct BreakClock {
    pub entry: StudyBreak,
    started: Option<Instant>,
    remaining_at_start: f64,
    total: f64,
    pub alerted: bool,
}

impl BreakClock {
    pub fn recover(entries: &[StudyBreak]) -> Option<Self> {
        let current = now();
        entries
            .iter()
            .filter(|entry| entry.start <= current && entry.end > current)
            .max_by_key(|entry| entry.start)
            .cloned()
            .map(Self::new)
    }

    pub fn new(entry: StudyBreak) -> Self {
        Self {
            remaining_at_start: seconds_between(now().max(entry.start), entry.end),
            total: seconds_between(entry.start, entry.end),
            entry,
            started: Some(Instant::now()),
            alerted: false,
        }
    }

    pub fn remaining(&self) -> f64 {
        (self.remaining_at_start
            - self
                .started
                .map_or(0.0, |started| started.elapsed().as_secs_f64()))
        .max(0.0)
    }

    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    pub fn total(&self) -> f64 {
        self.total
    }
    pub fn pause(&mut self) {
        self.remaining_at_start = self.remaining();
        self.started = None;
    }
    pub fn paused(entry: StudyBreak, remaining: f64, total: f64) -> Self {
        Self {
            entry,
            started: None,
            remaining_at_start: remaining,
            total,
            alerted: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FocusMode, Id, Session};

    #[test]
    fn pause_and_recovery_exclude_inactive_gaps() {
        let start = now() - chrono::Duration::minutes(5);
        let pending = Pending {
            mode: FocusMode::Stopwatch,
            target_minutes: 0,
            continuing: false,
            session: Session {
                id: Id::new_v4(),
                pillar_id: Id::new_v4(),
                start,
                end: start,
                intention: String::new(),
                task_id: None,
                task_title: String::new(),
                spans: vec![],
                source: "Timer".into(),
            },
        };
        let mut clock = FocusClock::new(pending, false);
        clock.run = Some((Instant::now() - Duration::from_secs(15), start));
        clock.pause();
        let saved = clock.snapshot();
        assert!(!clock.running());
        assert!((15.0..16.0).contains(&saved.session.seconds()));
        assert_eq!(saved.session.spans.len(), 1);
        let mut resumed = FocusClock::new(saved, true);
        let (_, resumed_at) = resumed.run.expect("recovered timer is running");
        resumed.run = Some((Instant::now() - Duration::from_millis(1), resumed_at));
        let recovered = resumed.snapshot();
        assert!((15.0..16.0).contains(&recovered.session.seconds()));
        assert!(recovered.session.end > start + chrono::Duration::minutes(4));
    }
}
