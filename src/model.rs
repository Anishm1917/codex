//! Core domain types shared across the monitor → strategy → executor pipeline.
//!
//! Everything here is cheap to clone and `Send`, so events can be moved across
//! tokio tasks via bounded channels without locking the hot path.

use serde::{Deserialize, Serialize};

/// Direction of a trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Buy,
    Sell,
}

/// A swap performed by a *leader* (a wallet we are copying), as observed by a
/// [`crate::monitor::Monitor`].
///
/// Amounts are denominated in SOL on the quote side and raw token units on the
/// base side. `price_sol` is SOL per token and is the price *we* will reference
/// when simulating (or, in live mode, when bounding slippage on) our own fill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeEvent {
    /// Leader wallet (base58 pubkey) that performed the swap.
    pub leader: String,
    /// Transaction signature — also used to de-duplicate replays.
    pub signature: String,
    /// Slot the trade landed in (used for ordering / latency accounting).
    #[serde(default)]
    pub slot: u64,
    /// Wall-clock time of observation, milliseconds since the Unix epoch.
    #[serde(default)]
    pub timestamp_ms: i64,
    /// Mint address of the token being traded.
    pub token_mint: String,
    /// Human-readable symbol, if known.
    #[serde(default)]
    pub token_symbol: Option<String>,
    pub side: Side,
    /// SOL spent (buy) or received (sell) by the leader.
    pub sol_amount: f64,
    /// Token units bought (buy) or sold (sell) by the leader.
    pub token_amount: f64,
    /// Fraction of the leader's position that this sell represents, in `(0, 1]`,
    /// when known. Lets us mirror "sold 50% of the bag" rather than a raw size.
    #[serde(default)]
    pub leader_fraction: Option<f64>,
}

impl TradeEvent {
    /// SOL per token for this swap. Falls back to 0.0 for degenerate inputs so
    /// callers never divide by zero.
    pub fn price_sol(&self) -> f64 {
        if self.token_amount > 0.0 {
            self.sol_amount / self.token_amount
        } else {
            0.0
        }
    }
}

/// An order emitted by the [`crate::strategy::Strategy`] for the executor to fill.
///
/// The reference price travels with the order so the executor stays decoupled
/// from any price oracle: in paper mode we fill near the leader's price.
#[derive(Debug, Clone)]
pub struct Order {
    pub token_mint: String,
    pub token_symbol: Option<String>,
    pub side: Side,
    /// For buys: SOL to spend. Ignored for sells.
    pub sol_amount: f64,
    /// For sells: fraction of our current holding to sell, in `(0, 1]`. Ignored for buys.
    pub token_fraction: f64,
    /// Reference price (SOL per token) used to bound/simulate the fill.
    pub ref_price_sol: f64,
    /// Originating leader signature, for traceability and dedupe.
    pub source_sig: String,
    /// Why the strategy produced this order (useful in logs / reports).
    pub reason: String,
}
