//! Paper-trading executor: simulates fills against a reference price using a
//! configurable slippage + fee model, and books the result into the portfolio.
//!
//! Because real copy trades land moments after the leader's, filling near the
//! leader's price (plus adverse slippage) is a reasonable first-order model.

use super::Executor;
use crate::config::ExecutionConfig;
use crate::model::{Order, Side};
use crate::portfolio::{Fill, Portfolio};
use async_trait::async_trait;

pub struct PaperExecutor {
    cfg: ExecutionConfig,
    portfolio: Portfolio,
}

impl PaperExecutor {
    pub fn new(cfg: ExecutionConfig) -> Self {
        let portfolio = Portfolio::new(cfg.start_sol);
        Self { cfg, portfolio }
    }

    pub fn into_portfolio(self) -> Portfolio {
        self.portfolio
    }

    fn slippage(&self) -> f64 {
        self.cfg.slippage_bps / 10_000.0
    }

    fn fee_rate(&self) -> f64 {
        self.cfg.fee_bps / 10_000.0
    }
}

#[async_trait]
impl Executor for PaperExecutor {
    async fn execute(&mut self, order: &Order) -> anyhow::Result<Option<Fill>> {
        if order.ref_price_sol <= 0.0 {
            return Ok(None);
        }
        let fills_before = self.portfolio.fills.len();

        match order.side {
            Side::Buy => {
                // Buyers pay *up*: fill price is worse than reference by slippage.
                let fill_price = order.ref_price_sol * (1.0 + self.slippage());
                let gross = order.sol_amount;
                let fee = gross * self.fee_rate() + self.cfg.priority_fee_sol;
                if gross + fee > self.portfolio.cash_sol + 1e-9 {
                    return Ok(None); // can't afford after fees
                }
                let tokens = gross / fill_price;
                self.portfolio.apply_buy(
                    &order.token_mint,
                    order.token_symbol.clone(),
                    fill_price,
                    tokens,
                    gross,
                    fee,
                    order.source_sig.clone(),
                );
            }
            Side::Sell => {
                let qty = match self.portfolio.positions.get(&order.token_mint) {
                    Some(p) if p.qty > 0.0 => p.qty * order.token_fraction.clamp(0.0, 1.0),
                    _ => return Ok(None),
                };
                if qty <= 0.0 {
                    return Ok(None);
                }
                // Sellers receive *less*: fill price is worse than reference by slippage.
                let fill_price = order.ref_price_sol * (1.0 - self.slippage());
                let gross = qty * fill_price;
                let fee = gross * self.fee_rate() + self.cfg.priority_fee_sol;
                self.portfolio.apply_sell(
                    &order.token_mint,
                    fill_price,
                    qty,
                    gross,
                    fee,
                    order.source_sig.clone(),
                );
            }
        }

        Ok(self.portfolio.fills.get(fills_before).cloned())
    }

    fn portfolio(&self) -> &Portfolio {
        &self.portfolio
    }
}
