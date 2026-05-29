# copytrade — Solana memecoin copy-trading bot

A speed-first copy-trading bot for Solana memecoins. It watches "leader" wallets
(top traders you choose), mirrors their buys and sells into your own portfolio
using configurable sizing and risk rules, and tracks P&L.

It ships today as a **paper-trading engine** (no real funds at risk). The
architecture is built so that real on-chain execution drops in behind a single
trait once you've validated a strategy.

```
leader wallets ──▶ Monitor ──▶ Strategy ──▶ Executor ──▶ Portfolio / P&L report
                  (replay |    (sizing +    (paper now,
                   Solana WS,   risk         live later)
                   Geyser-ready) filters)
```

## Why this design is fast

In memecoin trading, latency is everything. The pipeline is built for it:

- **Streaming, not polling.** Events flow over a bounded async channel; the
  monitor never blocks on decision/fill work.
- **Lock-free hot path.** One task owns the strategy, executor, and portfolio —
  no shared-state mutexes between observing a trade and acting on it.
- **Backpressure, not bloat.** The bounded channel absorbs activity bursts
  instead of growing memory without limit.
- **Geyser-ready.** The included live monitor uses Solana's `logsSubscribe`
  WebSocket (the most accessible source). For production-grade latency, drop in
  a [Yellowstone/Geyser gRPC](https://github.com/rpcpool/yellowstone-grpc)
  monitor implementing the same `Monitor` trait — nothing else changes.
- **Release profile tuned** for the latency-sensitive path (`lto`, single
  codegen unit, `opt-level=3`).

## Quick start (paper trading / back-test)

```bash
# 1. Configure
cp config.example.toml config.toml
# edit config.toml: add leader wallets, set sizing & risk

# 2. Replay a JSON file of leader trades through the engine
cargo run --release -- --config config.toml \
  simulate --events examples/events.sample.json
```

You'll get a P&L report:

```
===== Paper Trading Report =====
Starting balance :      10.0000 SOL
Equity           :      10.1329 SOL
Realized P&L     :       0.0134 SOL
Unrealized P&L   :       0.1195 SOL
Total P&L        :       0.1329 SOL  (+1.33%)
...
```

`--respect-timing` replays events at their original cadence (using
`timestamp_ms`) for a realistic, time-accurate back-test.

## Live monitoring (paper fills against real on-chain activity)

This watches real leader wallets and paper-fills against the prices they get.
It's compiled behind a feature flag to keep the default build lean.

```bash
# set monitor.ws_url + monitor.http_url and leaders in config.toml first
cargo run --release --features live-monitor -- --config config.toml run
```

It subscribes to each leader's logs, fetches each transaction, infers the swap
from SOL/token balance deltas, and feeds it through the same strategy + paper
executor. Ctrl-C prints the report.

> A public RPC works for testing but will rate-limit and lag. Use a dedicated
> RPC (Helius, Triton, QuickNode, …) for anything serious, and Geyser gRPC for
> lowest latency.

## Configuration

See `config.example.toml` for all options. Highlights:

| Key | Meaning |
| --- | --- |
| `leaders` | Wallets to copy (empty = copy every wallet in the stream) |
| `strategy.sizing_mode` | `fixed` / `proportional` / `equity_pct` |
| `strategy.max_position_sol` | Hard cap of SOL per token |
| `strategy.max_open_positions` | Max distinct tokens held at once |
| `strategy.mirror_sell_fraction` | Sell the same % the leader exits |
| `execution.slippage_bps` / `fee_bps` / `priority_fee_sol` | Fill cost model |

## Project layout

| File | Responsibility |
| --- | --- |
| `src/model.rs` | Core types: `TradeEvent`, `Order`, `Side` |
| `src/monitor/` | Event sources: `mock` (replay), `ws` (live Solana) |
| `src/strategy.rs` | Sizing + risk filters → `Order` |
| `src/execution/` | `Executor` trait + `paper` fill simulator |
| `src/portfolio.rs` | Cash, positions, realized/unrealized P&L |
| `src/engine.rs` | Wires monitor → strategy → executor |
| `src/report.rs` | End-of-run P&L summary |

## Tests

```bash
cargo test                       # engine + accounting tests
cargo test --features live-monitor   # also the live tx-parser tests
```

## Going live (not yet implemented — intentionally)

Real execution is deliberately **not** wired up. To add it:

1. Implement `execution::Executor` with a real swap submitter (e.g. Jupiter swap
   API + a Jito bundle for priority), reusing `ref_price_sol` to bound slippage.
2. Load a wallet key from a path **outside** the repo / from an env var or KMS —
   never commit keys (`.gitignore` already blocks common key files).
3. Start with tiny `max_position_sol`, validate fills against the paper book,
   then scale.

## ⚠️ Risk disclaimer

Memecoin trading is extremely high risk — most tokens go to zero, and copied
trades fill *after* the leader's, often at worse prices. This software is for
research and education. Paper results do not predict live results. Nothing here
is financial advice. Use at your own risk, and never trade more than you can
afford to lose.
