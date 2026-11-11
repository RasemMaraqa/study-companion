use std::time::{Duration, Instant};

use crate::model::{ActiveSpan, Pending, Timestamp, now};

pub struct FocusClock {
    pub pending: Pending,
    run: Option<(Instant, Timestamp)>,
    pub last_checkpoint: Instant,
    pub alerted: bool,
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
    pub started: Instant,
    pub minutes: u16,
    pub alerted: bool,
}

impl BreakClock {
    pub fn remaining(&self) -> f64 {
        (f64::from(self.minutes) * 60.0 - self.started.elapsed().as_secs_f64()).max(0.0)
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
