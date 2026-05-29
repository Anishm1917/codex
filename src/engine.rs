//! The trading engine: wires a [`Monitor`] to the [`Strategy`] and [`Executor`]
//! over a bounded channel.
//!
//! Latency-oriented design: the monitor runs on its own task and never blocks on
//! decision/fill work; the consumer owns the strategy + executor + portfolio with
//! no shared-state locking on the hot path. The channel is bounded so a burst of
//! leader activity applies natural backpressure instead of unbounded memory growth.

use crate::config::Config;
use crate::execution::Executor;
use crate::model::TradeEvent;
use crate::monitor::Monitor;
use crate::strategy::{Decision, PortfolioView, Strategy};
use tokio::sync::mpsc;
use tracing::{debug, info};

/// Channel depth between the monitor and the consumer. A few hundred events is
/// plenty of slack for bursts while bounding memory.
const CHANNEL_DEPTH: usize = 512;

pub struct Engine<E: Executor> {
    strategy: Strategy,
    executor: E,
    /// Count of orders actually filled, for the run summary.
    pub filled: u64,
    pub skipped: u64,
}

impl<E: Executor> Engine<E> {
    pub fn new(cfg: Config, executor: E) -> Self {
        Self {
            strategy: Strategy::new(cfg),
            executor,
            filled: 0,
            skipped: 0,
        }
    }

    /// Build a portfolio view for a specific token from the executor's portfolio.
    fn view_for(&self, mint: &str) -> PortfolioView {
        let p = self.executor.portfolio();
        PortfolioView {
            equity_sol: p.equity_sol(),
            cash_sol: p.cash_sol,
            open_positions: p.open_positions(),
            current_position_cost_sol: p.position_cost(mint),
            holds_token: p.positions.get(mint).map(|x| x.qty > 0.0).unwrap_or(false),
        }
    }

    /// Process one event end-to-end (decide → execute → mark).
    pub async fn process(&mut self, ev: &TradeEvent) -> anyhow::Result<()> {
        // Keep marks fresh for unrealized P&L even when we don't trade.
        let view = self.view_for(&ev.token_mint);
        match self.strategy.evaluate(ev, view) {
            Decision::Skipped(reason) => {
                self.skipped += 1;
                debug!(?reason, sig = %ev.signature, "skip");
            }
            Decision::Trade(order) => match self.executor.execute(&order).await? {
                Some(fill) => {
                    self.filled += 1;
                    info!(
                        side = ?fill.side,
                        token = %fill.symbol.clone().unwrap_or_else(|| fill.token_mint.clone()),
                        price = fill.price_sol,
                        sol = fill.sol_amount,
                        realized = fill.realized_sol,
                        "{}", order.reason
                    );
                }
                None => {
                    self.skipped += 1;
                    debug!(sig = %ev.signature, "order not filled");
                }
            },
        }
        Ok(())
    }

    /// Run the full pipeline against a monitor until the source is exhausted.
    /// Consumes the engine and returns it for inspection/reporting.
    pub async fn run(mut self, monitor: Box<dyn Monitor>) -> anyhow::Result<Self> {
        let (tx, mut rx) = mpsc::channel::<TradeEvent>(CHANNEL_DEPTH);

        // Producer: the monitor streams events on its own task.
        let producer = tokio::spawn(async move { monitor.run(tx).await });

        // Consumer: own all decision + execution state on this task (no locks).
        while let Some(ev) = rx.recv().await {
            self.process(&ev).await?;
        }

        // Surface monitor errors (e.g. WS disconnects) once it has finished.
        match producer.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(e),
            Err(join_err) => return Err(anyhow::anyhow!("monitor task panicked: {join_err}")),
        }

        info!(filled = self.filled, skipped = self.skipped, "run complete");
        Ok(self)
    }

    pub fn executor(&self) -> &E {
        &self.executor
    }
}
