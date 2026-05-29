//! `copytrade` — a speed-first Solana memecoin copy-trading bot.
//!
//! Pipeline: [`monitor`] → [`strategy`] → [`execution`], coordinated by
//! [`engine::Engine`], with [`portfolio`] accounting and a [`report`] summary.
//!
//! The default build is a fully deterministic paper-trading engine. Live,
//! on-chain monitoring is provided behind the `live-monitor` feature, and the
//! [`execution::Executor`] trait is the seam where a real swap submitter
//! (Jupiter / Jito) replaces paper fills.

pub mod config;
pub mod engine;
pub mod execution;
pub mod model;
pub mod monitor;
pub mod portfolio;
pub mod report;
pub mod strategy;
