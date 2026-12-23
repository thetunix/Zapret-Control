use serde::{Serialize, Deserialize};
use std::{collections::VecDeque, time::Duration};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub checked_at: u64,
    pub service: String,
    pub engine: String,
    pub proxy: String,
}
#[derive(Default)]
pub struct History {
    last: Option<Sample>,
    rows: VecDeque<Sample>,
}
impl History {
    pub fn record(&mut self, now: u64, service: &str, engine: &str, proxy: &str) {
        let changed = self.last.as_ref().map(|s| s.service != service || s.engine != engine || s.proxy != proxy).unwrap_or(true);
        let sample = Sample { checked_at: now, service: service.into(), engine: engine.into(), proxy: proxy.into() };
        self.last = Some(sample.clone());
        if changed {
            self.rows.push_front(sample);
            self.rows.truncate(80);
        }
    }
    pub fn rows(&self) -> Vec<Sample> { self.rows.iter().cloned().collect() }
    pub fn last(&self) -> Option<Sample> { self.last.clone() }
}
pub const INTERVAL: Duration = Duration::from_secs(8);
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_transitions_not_constant_polling() {
        let mut h = History::default();
        h.record(1, "stopped", "stopped", "stopped");
        h.record(2, "stopped", "stopped", "stopped");
        assert_eq!(h.rows().len(), 1);
        assert_eq!(h.last().unwrap().checked_at, 2);
        h.record(3, "stopped", "stopped", "running");
        assert_eq!(h.rows().len(), 2);
        for i in 4..100 { h.record(i, "running", if i % 2 == 0 {"external"} else {"stopped"}, "running"); }
        assert_eq!(h.rows().len(), 80);
        assert_eq!(h.rows()[0].checked_at, 99);
    }
}
