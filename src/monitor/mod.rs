//! Wallet monitors: the *source* of [`TradeEvent`]s feeding the pipeline.
//!
//! A monitor pushes events into a bounded channel as fast as it observes them.
//! The default build ships the [`mock::ReplayMonitor`] (deterministic, for tests
//! and back-testing). The `live-monitor` feature adds a real Solana WebSocket
//! monitor. The trait is also the drop-in point for a Geyser/Yellowstone gRPC
//! source — the lowest-latency option for production.

pub mod mock;

#[cfg(feature = "live-monitor")]
pub mod ws;

use crate::model::TradeEvent;
use async_trait::async_trait;
use tokio::sync::mpsc::Sender;

/// A source of leader trade events.
#[async_trait]
pub trait Monitor: Send {
    /// Run until the source is exhausted or an unrecoverable error occurs,
    /// pushing observed events into `tx`. Returning `Ok(())` ends the stream.
    async fn run(self: Box<Self>, tx: Sender<TradeEvent>) -> anyhow::Result<()>;
}
