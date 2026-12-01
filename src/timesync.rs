//! Diff time with the server

use log::debug;

use crate::types::TimeDiff;
use crate::types::TimeStamp;
// use log::debug;
use std::collections::VecDeque;

pub struct TimeSync {
    diffs: VecDeque<TimeDiff>,
    diff: TimeDiff,
}

impl TimeSync {
    pub fn new() -> Self {
        TimeSync {
            diffs: VecDeque::new(),
            diff: TimeDiff::new(0, 0),
        }
    }

    pub fn add(&mut self, c2s: &TimeDiff, s2c: &TimeDiff) {
        let mut diff = *c2s - *s2c;
        diff.usec /= 2;
        debug!("c2s: {}, s2c: {}, diff: {}", c2s, s2c, diff);

        self.diffs.push_back(diff);
        while self.diffs.len() > 100 {
            self.diffs.pop_front();
        }
        let mut v = Vec::from(self.diffs.clone());
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        self.diff = v[v.len() / 2];
        debug!(
            "c2s: {}, s2c: {}, diff: {}, median: {}",
            c2s, s2c, diff, self.diff
        );
    }

    pub fn get_diff(&self) -> TimeDiff {
        self.diff
    }

    pub fn server_now(&self) -> TimeStamp {
        TimeStamp::now() + self.diff
    }
}

impl Default for TimeSync {
    fn default() -> Self {
        Self::new()
    }
}
