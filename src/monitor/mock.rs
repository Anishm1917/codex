//! Deterministic replay monitor.
//!
//! Reads a JSON array of [`TradeEvent`]s (e.g. recorded from mainnet, or a
//! hand-written scenario) and replays them into the pipeline — optionally
//! honoring the original inter-event timing for realistic back-tests.

use super::Monitor;
use crate::model::TradeEvent;
use async_trait::async_trait;
use std::path::Path;
use tokio::sync::mpsc::Sender;

pub struct ReplayMonitor {
    events: Vec<TradeEvent>,
    /// If true, sleep between events to reproduce their original cadence.
    respect_timing: bool,
}

impl ReplayMonitor {
    pub fn new(events: Vec<TradeEvent>, respect_timing: bool) -> Self {
        Self {
            events,
            respect_timing,
        }
    }

    /// Load events from a JSON file containing an array of [`TradeEvent`].
    pub fn from_file(path: impl AsRef<Path>, respect_timing: bool) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path.as_ref())?;
        let events: Vec<TradeEvent> = serde_json::from_str(&text)?;
        Ok(Self::new(events, respect_timing))
    }
}

#[async_trait]
impl Monitor for ReplayMonitor {
    async fn run(self: Box<Self>, tx: Sender<TradeEvent>) -> anyhow::Result<()> {
        let mut prev_ts: Option<i64> = None;
        for ev in self.events.into_iter() {
            if self.respect_timing {
                if let (Some(prev), ts) = (prev_ts, ev.timestamp_ms) {
                    let delta = ts - prev;
                    if delta > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(delta as u64)).await;
                    }
                }
                prev_ts = Some(ev.timestamp_ms);
            }
            // If the consumer is gone, stop quietly.
            if tx.send(ev).await.is_err() {
                break;
            }
        }
        Ok(())
    }
}
