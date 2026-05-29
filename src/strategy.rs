//! Copy-trading strategy: turns a leader's [`TradeEvent`] into an [`Order`] for us,
//! applying sizing rules and risk filters. Pure and synchronous — trivial to test.

use crate::config::{Config, SizingMode};
use crate::model::{Order, Side, TradeEvent};
use std::collections::HashSet;

/// Snapshot of our portfolio that the strategy needs to make a decision. Keeps
/// the strategy decoupled from the full [`crate::portfolio::Portfolio`] type.
#[derive(Debug, Clone, Copy)]
pub struct PortfolioView {
    pub equity_sol: f64,
    pub cash_sol: f64,
    pub open_positions: usize,
    /// SOL already deployed (at cost) into the token in question.
    pub current_position_cost_sol: f64,
    /// Whether we currently hold the token in question.
    pub holds_token: bool,
}

/// Reasons a leader event was not acted upon. Surfaced for logging/metrics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    NotALeader,
    Duplicate,
    BelowMinLeaderSol,
    MaxOpenPositions,
    PositionFull,
    InsufficientCash,
    NoPositionToSell,
    ZeroSize,
}

/// Outcome of evaluating one event.
#[derive(Debug)]
pub enum Decision {
    Trade(Order),
    Skipped(Skip),
}

pub struct Strategy {
    cfg: Config,
    leaders: Option<HashSet<String>>,
    seen_sigs: HashSet<String>,
}

impl Strategy {
    pub fn new(cfg: Config) -> Self {
        let leaders = if cfg.leaders.is_empty() {
            None // empty allowlist => follow every observed wallet
        } else {
            Some(cfg.leaders.iter().cloned().collect())
        };
        Self {
            cfg,
            leaders,
            seen_sigs: HashSet::new(),
        }
    }

    fn is_leader(&self, wallet: &str) -> bool {
        match &self.leaders {
            Some(set) => set.contains(wallet),
            None => true,
        }
    }

    /// Evaluate a leader event against config and the current portfolio view.
    pub fn evaluate(&mut self, ev: &TradeEvent, view: PortfolioView) -> Decision {
        if !self.is_leader(&ev.leader) {
            return Decision::Skipped(Skip::NotALeader);
        }
        // De-dupe replays / WS reconnect overlap by signature.
        if !self.seen_sigs.insert(ev.signature.clone()) {
            return Decision::Skipped(Skip::Duplicate);
        }

        match ev.side {
            Side::Buy => self.evaluate_buy(ev, view),
            Side::Sell => self.evaluate_sell(ev, view),
        }
    }

    fn evaluate_buy(&self, ev: &TradeEvent, view: PortfolioView) -> Decision {
        let s = &self.cfg.strategy;
        if ev.sol_amount < s.min_leader_sol {
            return Decision::Skipped(Skip::BelowMinLeaderSol);
        }
        // Opening a brand-new position when already at the cap.
        if !view.holds_token && view.open_positions >= s.max_open_positions {
            return Decision::Skipped(Skip::MaxOpenPositions);
        }

        let mut size = match s.sizing_mode {
            SizingMode::Fixed => s.fixed_sol,
            SizingMode::Proportional => ev.sol_amount * s.scale,
            SizingMode::EquityPct => view.equity_sol * s.equity_pct,
        };

        // Clamp to the per-token cap (accounting for what's already deployed).
        let headroom = s.max_position_sol - view.current_position_cost_sol;
        if headroom <= 0.0 {
            return Decision::Skipped(Skip::PositionFull);
        }
        size = size.min(headroom);

        // Never spend more cash than we have.
        size = size.min(view.cash_sol);
        if size <= 0.0 {
            return Decision::Skipped(Skip::InsufficientCash);
        }

        Decision::Trade(Order {
            token_mint: ev.token_mint.clone(),
            token_symbol: ev.token_symbol.clone(),
            side: Side::Buy,
            sol_amount: size,
            token_fraction: 0.0,
            ref_price_sol: ev.price_sol(),
            source_sig: ev.signature.clone(),
            reason: format!(
                "leader {} bought {:.4} SOL of {}",
                short(&ev.leader),
                ev.sol_amount,
                ev.token_symbol.as_deref().unwrap_or(&ev.token_mint)
            ),
        })
    }

    fn evaluate_sell(&self, ev: &TradeEvent, view: PortfolioView) -> Decision {
        if !view.holds_token {
            return Decision::Skipped(Skip::NoPositionToSell);
        }
        let s = &self.cfg.strategy;
        // Mirror the leader's exit fraction when known & enabled, else exit fully.
        let fraction = if s.mirror_sell_fraction {
            ev.leader_fraction.unwrap_or(1.0)
        } else {
            1.0
        }
        .clamp(0.0, 1.0);

        if fraction <= 0.0 {
            return Decision::Skipped(Skip::ZeroSize);
        }

        Decision::Trade(Order {
            token_mint: ev.token_mint.clone(),
            token_symbol: ev.token_symbol.clone(),
            side: Side::Sell,
            sol_amount: 0.0,
            token_fraction: fraction,
            ref_price_sol: ev.price_sol(),
            source_sig: ev.signature.clone(),
            reason: format!(
                "leader {} sold {:.0}% of {}",
                short(&ev.leader),
                fraction * 100.0,
                ev.token_symbol.as_deref().unwrap_or(&ev.token_mint)
            ),
        })
    }
}

/// Shorten a base58 pubkey for human-readable logs.
fn short(s: &str) -> String {
    if s.len() <= 8 {
        s.to_string()
    } else {
        format!("{}..{}", &s[..4], &s[s.len() - 4..])
    }
}
