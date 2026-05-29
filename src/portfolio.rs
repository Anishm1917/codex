//! Portfolio accounting: cash, positions, and realized/unrealized P&L.
//!
//! Owned exclusively by the executor task, so it needs no synchronization.

use crate::model::Side;
use std::collections::HashMap;

/// A single open position in one token, tracked with average-cost basis.
#[derive(Debug, Clone, Default)]
pub struct Position {
    /// Token units held.
    pub qty: f64,
    /// Total SOL cost basis of the held units (including fees paid to acquire).
    pub cost_sol: f64,
    pub symbol: Option<String>,
    /// Last reference price seen (SOL per token), for unrealized P&L marks.
    pub last_price_sol: f64,
}

impl Position {
    /// Average cost per token unit, in SOL.
    pub fn avg_price_sol(&self) -> f64 {
        if self.qty > 0.0 {
            self.cost_sol / self.qty
        } else {
            0.0
        }
    }

    /// Current mark value of the position, in SOL.
    pub fn value_sol(&self) -> f64 {
        self.qty * self.last_price_sol
    }
}

/// A recorded fill (paper or live), for the trade blotter / report.
#[derive(Debug, Clone)]
pub struct Fill {
    pub token_mint: String,
    pub symbol: Option<String>,
    pub side: Side,
    pub price_sol: f64,
    pub token_amount: f64,
    pub sol_amount: f64,
    pub fee_sol: f64,
    /// Realized P&L booked by this fill (sells only), in SOL.
    pub realized_sol: f64,
    pub source_sig: String,
}

/// The paper (or live-shadow) portfolio.
#[derive(Debug, Clone)]
pub struct Portfolio {
    pub cash_sol: f64,
    pub start_sol: f64,
    pub positions: HashMap<String, Position>,
    pub realized_pnl_sol: f64,
    pub fees_paid_sol: f64,
    pub fills: Vec<Fill>,
}

impl Portfolio {
    pub fn new(start_sol: f64) -> Self {
        Self {
            cash_sol: start_sol,
            start_sol,
            positions: HashMap::new(),
            realized_pnl_sol: 0.0,
            fees_paid_sol: 0.0,
            fills: Vec::new(),
        }
    }

    /// Number of tokens currently held with a non-zero balance.
    pub fn open_positions(&self) -> usize {
        self.positions.values().filter(|p| p.qty > 0.0).count()
    }

    /// SOL currently deployed into a given token at cost basis.
    pub fn position_cost(&self, mint: &str) -> f64 {
        self.positions.get(mint).map(|p| p.cost_sol).unwrap_or(0.0)
    }

    /// Mark-to-market value of all open positions, in SOL.
    pub fn positions_value(&self) -> f64 {
        self.positions.values().map(Position::value_sol).sum()
    }

    /// Total equity = cash + marked position value.
    pub fn equity_sol(&self) -> f64 {
        self.cash_sol + self.positions_value()
    }

    /// Unrealized P&L across open positions, in SOL.
    pub fn unrealized_pnl_sol(&self) -> f64 {
        self.positions
            .values()
            .map(|p| p.value_sol() - p.cost_sol)
            .sum()
    }

    /// Apply a buy that has already been priced (fill price + fee computed by the
    /// executor). Mutates cash and the position's average cost.
    #[allow(clippy::too_many_arguments)] // priced fill components, passed explicitly for clarity
    pub fn apply_buy(
        &mut self,
        mint: &str,
        symbol: Option<String>,
        fill_price_sol: f64,
        tokens: f64,
        gross_sol: f64,
        fee_sol: f64,
        source_sig: String,
    ) {
        let total_out = gross_sol + fee_sol;
        self.cash_sol -= total_out;
        self.fees_paid_sol += fee_sol;
        let pos = self.positions.entry(mint.to_string()).or_default();
        if pos.symbol.is_none() {
            pos.symbol = symbol.clone();
        }
        pos.qty += tokens;
        pos.cost_sol += total_out;
        pos.last_price_sol = fill_price_sol;
        self.fills.push(Fill {
            token_mint: mint.to_string(),
            symbol,
            side: Side::Buy,
            price_sol: fill_price_sol,
            token_amount: tokens,
            sol_amount: gross_sol,
            fee_sol,
            realized_sol: 0.0,
            source_sig,
        });
    }

    /// Apply a sell of `tokens` units at `fill_price_sol`. Books realized P&L
    /// against the average cost basis and returns the realized amount.
    pub fn apply_sell(
        &mut self,
        mint: &str,
        fill_price_sol: f64,
        tokens: f64,
        gross_sol: f64,
        fee_sol: f64,
        source_sig: String,
    ) -> f64 {
        let pos = match self.positions.get_mut(mint) {
            Some(p) if p.qty > 0.0 => p,
            _ => return 0.0,
        };
        let tokens = tokens.min(pos.qty);
        let fraction = if pos.qty > 0.0 { tokens / pos.qty } else { 0.0 };
        let cost_portion = pos.cost_sol * fraction;
        let net_in = gross_sol - fee_sol;
        let realized = net_in - cost_portion;

        pos.qty -= tokens;
        pos.cost_sol -= cost_portion;
        pos.last_price_sol = fill_price_sol;
        let symbol = pos.symbol.clone();
        if pos.qty <= 1e-12 {
            // Clean up dust so open-position counts stay honest.
            self.positions.remove(mint);
        }

        self.cash_sol += net_in;
        self.fees_paid_sol += fee_sol;
        self.realized_pnl_sol += realized;
        self.fills.push(Fill {
            token_mint: mint.to_string(),
            symbol,
            side: Side::Sell,
            price_sol: fill_price_sol,
            token_amount: tokens,
            sol_amount: gross_sol,
            fee_sol,
            realized_sol: realized,
            source_sig,
        });
        realized
    }

    /// Update the mark price for a held token (used for unrealized P&L).
    pub fn mark(&mut self, mint: &str, price_sol: f64) {
        if let Some(p) = self.positions.get_mut(mint) {
            p.last_price_sol = price_sol;
        }
    }
}
