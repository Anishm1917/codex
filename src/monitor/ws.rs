//! Live Solana monitor over JSON-RPC WebSocket (`logsSubscribe`).
//!
//! Flow: subscribe to each leader's logs → on each signature, fetch the full
//! transaction over HTTP RPC → infer the swap (side, SOL, tokens) from the
//! pre/post balance deltas → emit a [`TradeEvent`].
//!
//! `logsSubscribe` on a public RPC is the most *accessible* live source. For the
//! lowest latency in production, swap this module for a Geyser/Yellowstone gRPC
//! monitor implementing the same [`Monitor`] trait — the rest of the pipeline is
//! unchanged.
//!
//! Compiled only with the `live-monitor` feature.

use super::Monitor;
use crate::config::Config;
use crate::model::{Side, TradeEvent};
use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, error, info, warn};

/// Wrapped Solana (WSOL) mint — treated as the SOL/quote side, not a position.
const WSOL_MINT: &str = "So11111111111111111111111111111111111111112";

pub struct WsMonitor {
    ws_url: String,
    http_url: String,
    leaders: Vec<String>,
}

impl WsMonitor {
    pub fn from_config(cfg: &Config) -> anyhow::Result<Self> {
        let ws_url = cfg
            .monitor
            .ws_url
            .clone()
            .ok_or_else(|| anyhow::anyhow!("monitor.ws_url is required for live mode"))?;
        let http_url = cfg
            .monitor
            .http_url
            .clone()
            .ok_or_else(|| anyhow::anyhow!("monitor.http_url is required for live mode"))?;
        if cfg.leaders.is_empty() {
            anyhow::bail!("at least one leader wallet is required for live mode");
        }
        Ok(Self {
            ws_url,
            http_url,
            leaders: cfg.leaders.clone(),
        })
    }

    /// Connect, subscribe, and pump notifications until the socket drops.
    /// Returns `Ok(())` on a clean close so the caller can reconnect.
    async fn run_once(&self, client: &reqwest::Client, tx: &Sender<TradeEvent>) -> anyhow::Result<()> {
        let (mut ws, _) = connect_async(&self.ws_url).await?;
        info!(url = %self.ws_url, "connected to Solana WS");

        // One logsSubscribe per leader, filtered by `mentions`.
        for (i, leader) in self.leaders.iter().enumerate() {
            let sub = json!({
                "jsonrpc": "2.0",
                "id": i + 1,
                "method": "logsSubscribe",
                "params": [
                    { "mentions": [leader] },
                    { "commitment": "confirmed" }
                ]
            });
            ws.send(Message::Text(sub.to_string())).await?;
        }

        while let Some(msg) = ws.next().await {
            let msg = msg?;
            let text = match msg {
                Message::Text(t) => t,
                Message::Ping(p) => {
                    ws.send(Message::Pong(p)).await?;
                    continue;
                }
                Message::Close(_) => break,
                _ => continue,
            };

            let v: Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    debug!("non-JSON ws frame: {e}");
                    continue;
                }
            };

            // logsNotification carries the signature; ignore subscription acks.
            let params = match v.get("params") {
                Some(p) => p,
                None => continue,
            };
            let signature = params
                .pointer("/result/value/signature")
                .and_then(Value::as_str);
            let err = params.pointer("/result/value/err");
            let (signature, failed) = match signature {
                Some(s) => (s.to_string(), !err.map(Value::is_null).unwrap_or(true)),
                None => continue,
            };
            if failed {
                debug!(%signature, "skipping failed tx");
                continue;
            }

            // We don't yet know which leader; fetch the tx and attribute it.
            match self.fetch_and_parse(client, &signature).await {
                Ok(Some(ev)) => {
                    if tx.send(ev).await.is_err() {
                        return Ok(()); // consumer gone
                    }
                }
                Ok(None) => debug!(%signature, "tx had no copyable swap"),
                Err(e) => warn!(%signature, "failed to fetch/parse tx: {e}"),
            }
        }
        Ok(())
    }

    /// Fetch a confirmed transaction and parse it for any of our leaders.
    async fn fetch_and_parse(
        &self,
        client: &reqwest::Client,
        signature: &str,
    ) -> anyhow::Result<Option<TradeEvent>> {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getTransaction",
            "params": [
                signature,
                { "encoding": "jsonParsed", "commitment": "confirmed", "maxSupportedTransactionVersion": 0 }
            ]
        });
        let resp: Value = client
            .post(&self.http_url)
            .json(&req)
            .send()
            .await?
            .json()
            .await?;
        let result = match resp.get("result") {
            Some(r) if !r.is_null() => r,
            _ => return Ok(None),
        };
        // Try each leader until one matches a balance change in this tx.
        for leader in &self.leaders {
            if let Some(ev) = parse_transaction(result, leader, signature) {
                return Ok(Some(ev));
            }
        }
        Ok(None)
    }
}

#[async_trait]
impl Monitor for WsMonitor {
    async fn run(self: Box<Self>, tx: Sender<TradeEvent>) -> anyhow::Result<()> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()?;

        // Reconnect loop with capped exponential backoff.
        let mut backoff = Duration::from_secs(1);
        loop {
            match self.run_once(&client, &tx).await {
                Ok(()) => {
                    if tx.is_closed() {
                        return Ok(());
                    }
                    warn!("WS stream ended; reconnecting in {:?}", backoff);
                }
                Err(e) => {
                    error!("WS error: {e}; reconnecting in {:?}", backoff);
                }
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(30));
        }
    }
}

/// Pure parser: given a `getTransaction` result and a leader pubkey, infer the
/// leader's swap by netting their SOL delta against their token balance deltas.
///
/// Returns `None` if the leader isn't involved or no single token moved.
/// Kept free of I/O so it can be unit-tested against recorded fixtures.
pub fn parse_transaction(result: &Value, leader: &str, signature: &str) -> Option<TradeEvent> {
    let meta = result.get("meta")?;
    let slot = result.get("slot").and_then(Value::as_u64).unwrap_or(0);
    let block_time = result.get("blockTime").and_then(Value::as_i64).unwrap_or(0);

    // Account keys (jsonParsed): message.accountKeys is an array of objects with `pubkey`.
    let account_keys = result.pointer("/transaction/message/accountKeys")?;
    let leader_idx = account_keys.as_array()?.iter().position(|k| {
        k.get("pubkey").and_then(Value::as_str) == Some(leader)
            || k.as_str() == Some(leader)
    })?;

    // Net SOL delta for the leader (lamports → SOL). Includes fees if fee payer.
    let pre_bal = meta.get("preBalances")?.as_array()?;
    let post_bal = meta.get("postBalances")?.as_array()?;
    let pre_lamports = pre_bal.get(leader_idx).and_then(Value::as_u64).unwrap_or(0) as i128;
    let post_lamports = post_bal.get(leader_idx).and_then(Value::as_u64).unwrap_or(0) as i128;
    let sol_delta = (post_lamports - pre_lamports) as f64 / 1e9;

    // Net token delta for the leader, per mint (excluding WSOL).
    let token_delta = leader_token_delta(meta, leader)?;
    let (mint, delta_tokens) = token_delta;
    if delta_tokens.abs() <= 0.0 {
        return None;
    }

    let (side, token_amount, sol_amount) = if delta_tokens > 0.0 {
        // Acquired tokens → buy; SOL went down.
        (Side::Buy, delta_tokens, (-sol_delta).max(0.0))
    } else {
        // Disposed tokens → sell; SOL went up.
        (Side::Sell, -delta_tokens, sol_delta.max(0.0))
    };

    if token_amount <= 0.0 || sol_amount <= 0.0 {
        return None;
    }

    Some(TradeEvent {
        leader: leader.to_string(),
        signature: signature.to_string(),
        slot,
        timestamp_ms: block_time.saturating_mul(1000),
        token_mint: mint,
        token_symbol: None,
        side,
        sol_amount,
        token_amount,
        // Sell fraction isn't directly observable from a single tx without the
        // prior balance; the strategy falls back to a full exit when None.
        leader_fraction: None,
    })
}

/// Sum the leader's owned token balance change across pre/post token balances,
/// returning the single non-WSOL mint with the largest absolute change.
fn leader_token_delta(meta: &Value, leader: &str) -> Option<(String, f64)> {
    use std::collections::HashMap;
    let mut deltas: HashMap<String, f64> = HashMap::new();

    let collect = |arr: Option<&Value>, sign: f64, map: &mut HashMap<String, f64>| {
        if let Some(items) = arr.and_then(Value::as_array) {
            for it in items {
                if it.get("owner").and_then(Value::as_str) != Some(leader) {
                    continue;
                }
                let mint = match it.get("mint").and_then(Value::as_str) {
                    Some(m) if m != WSOL_MINT => m.to_string(),
                    _ => continue,
                };
                let amt = it
                    .pointer("/uiTokenAmount/uiAmount")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                *map.entry(mint).or_insert(0.0) += sign * amt;
            }
        }
    };

    collect(meta.get("preTokenBalances"), -1.0, &mut deltas);
    collect(meta.get("postTokenBalances"), 1.0, &mut deltas);

    deltas
        .into_iter()
        .filter(|(_, d)| d.abs() > 0.0)
        .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap_or(std::cmp::Ordering::Equal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_buy_from_balance_deltas() {
        // Leader spends ~1 SOL and receives 1000 tokens of MINT.
        let result = json!({
            "slot": 123,
            "blockTime": 1_700_000_000,
            "transaction": { "message": { "accountKeys": [ { "pubkey": "LEADER" } ] } },
            "meta": {
                "preBalances": [2_000_000_000u64],
                "postBalances": [1_000_000_000u64],
                "preTokenBalances": [],
                "postTokenBalances": [
                    { "owner": "LEADER", "mint": "MINT",
                      "uiTokenAmount": { "uiAmount": 1000.0, "decimals": 6, "amount": "1000000000" } }
                ]
            }
        });
        let ev = parse_transaction(&result, "LEADER", "sig1").expect("should parse");
        assert_eq!(ev.side, Side::Buy);
        assert_eq!(ev.token_mint, "MINT");
        assert!((ev.token_amount - 1000.0).abs() < 1e-9);
        assert!((ev.sol_amount - 1.0).abs() < 1e-9);
    }

    #[test]
    fn parses_a_sell_from_balance_deltas() {
        // Leader disposes 1000 tokens and gains ~2 SOL.
        let result = json!({
            "slot": 200,
            "blockTime": 1_700_000_100,
            "transaction": { "message": { "accountKeys": [ { "pubkey": "LEADER" } ] } },
            "meta": {
                "preBalances": [1_000_000_000u64],
                "postBalances": [3_000_000_000u64],
                "preTokenBalances": [
                    { "owner": "LEADER", "mint": "MINT",
                      "uiTokenAmount": { "uiAmount": 1000.0, "decimals": 6, "amount": "1000000000" } }
                ],
                "postTokenBalances": []
            }
        });
        let ev = parse_transaction(&result, "LEADER", "sig2").expect("should parse");
        assert_eq!(ev.side, Side::Sell);
        assert!((ev.token_amount - 1000.0).abs() < 1e-9);
        assert!((ev.sol_amount - 2.0).abs() < 1e-9);
    }

    #[test]
    fn ignores_txs_not_involving_leader() {
        let result = json!({
            "transaction": { "message": { "accountKeys": [ { "pubkey": "SOMEONE" } ] } },
            "meta": { "preBalances": [1u64], "postBalances": [1u64],
                      "preTokenBalances": [], "postTokenBalances": [] }
        });
        assert!(parse_transaction(&result, "LEADER", "sig3").is_none());
    }
}
