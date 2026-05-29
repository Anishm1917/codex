//! Configuration loading (TOML file + a few env overrides).

use serde::{Deserialize, Serialize};
use std::path::Path;

/// How to size our copy of a leader's buy.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizingMode {
    /// Always spend a fixed amount of SOL per copied buy.
    Fixed,
    /// Spend `scale * leader_sol_amount`.
    Proportional,
    /// Spend `equity_pct` of current total equity (cash + positions).
    EquityPct,
}

fn default_true() -> bool {
    true
}

/// Strategy / risk parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyConfig {
    /// Sizing mode for buys.
    pub sizing_mode: SizingMode,
    /// SOL per buy when `sizing_mode = fixed`.
    #[serde(default = "default_fixed_sol")]
    pub fixed_sol: f64,
    /// Multiplier applied to the leader's SOL when `sizing_mode = proportional`.
    #[serde(default = "default_scale")]
    pub scale: f64,
    /// Fraction of equity per buy when `sizing_mode = equity_pct`, in `(0, 1]`.
    #[serde(default = "default_equity_pct")]
    pub equity_pct: f64,

    /// Skip a leader buy smaller than this many SOL (filters dust / noise).
    #[serde(default)]
    pub min_leader_sol: f64,
    /// Hard cap on SOL deployed into a single token (buys are clamped down to fit).
    #[serde(default = "default_max_position_sol")]
    pub max_position_sol: f64,
    /// Maximum number of distinct tokens held at once. New buys are skipped when full.
    #[serde(default = "default_max_open_positions")]
    pub max_open_positions: usize,

    /// Mirror leader sells using the leader's sold fraction when available.
    #[serde(default = "default_true")]
    pub mirror_sell_fraction: bool,
}

fn default_fixed_sol() -> f64 {
    0.25
}
fn default_scale() -> f64 {
    0.1
}
fn default_equity_pct() -> f64 {
    0.05
}
fn default_max_position_sol() -> f64 {
    1.0
}
fn default_max_open_positions() -> usize {
    20
}

impl Default for StrategyConfig {
    fn default() -> Self {
        Self {
            sizing_mode: SizingMode::Fixed,
            fixed_sol: default_fixed_sol(),
            scale: default_scale(),
            equity_pct: default_equity_pct(),
            min_leader_sol: 0.0,
            max_position_sol: default_max_position_sol(),
            max_open_positions: default_max_open_positions(),
            mirror_sell_fraction: true,
        }
    }
}

/// Fill model used by the paper executor (and a sane default for live slippage caps).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionConfig {
    /// Starting paper balance, in SOL.
    #[serde(default = "default_start_sol")]
    pub start_sol: f64,
    /// Assumed adverse slippage, in basis points (1% = 100 bps).
    #[serde(default = "default_slippage_bps")]
    pub slippage_bps: f64,
    /// Swap/DEX fee, in basis points, applied to notional.
    #[serde(default = "default_fee_bps")]
    pub fee_bps: f64,
    /// Flat priority/transaction fee charged per fill, in SOL.
    #[serde(default = "default_priority_fee_sol")]
    pub priority_fee_sol: f64,
}

fn default_start_sol() -> f64 {
    10.0
}
fn default_slippage_bps() -> f64 {
    100.0
}
fn default_fee_bps() -> f64 {
    25.0
}
fn default_priority_fee_sol() -> f64 {
    0.0005
}

impl Default for ExecutionConfig {
    fn default() -> Self {
        Self {
            start_sol: default_start_sol(),
            slippage_bps: default_slippage_bps(),
            fee_bps: default_fee_bps(),
            priority_fee_sol: default_priority_fee_sol(),
        }
    }
}

/// Live monitor connection settings (only used with the `live-monitor` feature).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MonitorConfig {
    /// WebSocket RPC endpoint, e.g. `wss://api.mainnet-beta.solana.com`.
    #[serde(default)]
    pub ws_url: Option<String>,
    /// HTTP RPC endpoint used to fetch full transactions, e.g. `https://api.mainnet-beta.solana.com`.
    #[serde(default)]
    pub http_url: Option<String>,
}

/// Top-level bot configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    /// Leader wallets to copy (base58 pubkeys). Empty = copy everything seen.
    #[serde(default)]
    pub leaders: Vec<String>,
    #[serde(default)]
    pub strategy: StrategyConfig,
    #[serde(default)]
    pub execution: ExecutionConfig,
    #[serde(default)]
    pub monitor: MonitorConfig,
}

impl Config {
    /// Load configuration from a TOML file.
    pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|e| anyhow::anyhow!("reading config {}: {e}", path.as_ref().display()))?;
        let cfg: Config = toml::from_str(&text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Basic sanity checks so misconfiguration fails fast rather than silently
    /// trading wrong sizes.
    pub fn validate(&self) -> anyhow::Result<()> {
        let s = &self.strategy;
        if s.fixed_sol < 0.0 || s.scale < 0.0 || s.equity_pct < 0.0 {
            anyhow::bail!("strategy sizing values must be non-negative");
        }
        if s.equity_pct > 1.0 {
            anyhow::bail!("strategy.equity_pct must be <= 1.0");
        }
        if s.max_position_sol <= 0.0 {
            anyhow::bail!("strategy.max_position_sol must be > 0");
        }
        if self.execution.start_sol < 0.0 {
            anyhow::bail!("execution.start_sol must be non-negative");
        }
        Ok(())
    }
}
