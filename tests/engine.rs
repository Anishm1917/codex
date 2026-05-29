//! End-to-end engine tests over the deterministic replay monitor.

use copytrade::config::{Config, ExecutionConfig, SizingMode, StrategyConfig};
use copytrade::engine::Engine;
use copytrade::execution::paper::PaperExecutor;
use copytrade::execution::Executor;
use copytrade::model::{Side, TradeEvent};
use copytrade::monitor::mock::ReplayMonitor;
use copytrade::monitor::Monitor;

fn buy(leader: &str, sig: &str, mint: &str, sol: f64, tokens: f64) -> TradeEvent {
    TradeEvent {
        leader: leader.into(),
        signature: sig.into(),
        slot: 0,
        timestamp_ms: 0,
        token_mint: mint.into(),
        token_symbol: Some(mint.into()),
        side: Side::Buy,
        sol_amount: sol,
        token_amount: tokens,
        leader_fraction: None,
    }
}

fn sell(leader: &str, sig: &str, mint: &str, sol: f64, tokens: f64, frac: f64) -> TradeEvent {
    TradeEvent {
        leader: leader.into(),
        signature: sig.into(),
        slot: 0,
        timestamp_ms: 0,
        token_mint: mint.into(),
        token_symbol: Some(mint.into()),
        side: Side::Sell,
        sol_amount: sol,
        token_amount: tokens,
        leader_fraction: Some(frac),
    }
}

fn cfg_with(strategy: StrategyConfig, execution: ExecutionConfig, leaders: Vec<String>) -> Config {
    Config {
        leaders,
        strategy,
        execution,
        monitor: Default::default(),
    }
}

/// Zero-friction fixture so accounting math is exact and easy to reason about.
fn frictionless_exec(start: f64) -> ExecutionConfig {
    ExecutionConfig {
        start_sol: start,
        slippage_bps: 0.0,
        fee_bps: 0.0,
        priority_fee_sol: 0.0,
    }
}

#[tokio::test]
async fn buy_then_full_sell_at_double_books_profit() {
    let strat = StrategyConfig {
        sizing_mode: SizingMode::Fixed,
        fixed_sol: 1.0,
        ..Default::default()
    };
    let cfg = cfg_with(strat, frictionless_exec(10.0), vec!["L".into()]);

    // Buy 1 SOL worth at price 0.001 SOL/token (1000 tokens), then leader exits
    // 100% at price 0.002 (price doubled) — we should net +1 SOL realized.
    let events = vec![
        buy("L", "b1", "MINT", 1.0, 1000.0),
        sell("L", "s1", "MINT", 2.0, 1000.0, 1.0), // price 0.002/token (2x)
    ];

    let exec = PaperExecutor::new(cfg.execution.clone());
    let monitor: Box<dyn Monitor> = Box::new(ReplayMonitor::new(events, false));
    let engine = Engine::new(cfg, exec).run(monitor).await.unwrap();
    let p = engine.executor().portfolio();

    assert_eq!(engine.filled, 2);
    assert!((p.realized_pnl_sol - 1.0).abs() < 1e-9, "realized={}", p.realized_pnl_sol);
    assert!(p.positions.is_empty(), "position should be closed");
    assert!((p.equity_sol() - 11.0).abs() < 1e-9, "equity={}", p.equity_sol());
}

#[tokio::test]
async fn mirror_sell_fraction_sells_half() {
    let strat = StrategyConfig {
        sizing_mode: SizingMode::Fixed,
        fixed_sol: 1.0,
        ..Default::default()
    };
    let cfg = cfg_with(strat, frictionless_exec(10.0), vec!["L".into()]);
    let events = vec![
        buy("L", "b1", "MINT", 1.0, 1000.0),       // we hold 1000 tokens
        sell("L", "s1", "MINT", 1.0, 500.0, 0.5),  // leader sells 50%
    ];
    let exec = PaperExecutor::new(cfg.execution.clone());
    let monitor: Box<dyn Monitor> = Box::new(ReplayMonitor::new(events, false));
    let engine = Engine::new(cfg, exec).run(monitor).await.unwrap();
    let p = engine.executor().portfolio();

    let pos = p.positions.get("MINT").expect("still holding half");
    assert!((pos.qty - 500.0).abs() < 1e-9, "qty={}", pos.qty);
}

#[tokio::test]
async fn non_leader_events_are_ignored() {
    let cfg = cfg_with(StrategyConfig::default(), frictionless_exec(10.0), vec!["L".into()]);
    let events = vec![buy("SOMEONE_ELSE", "b1", "MINT", 1.0, 1000.0)];
    let exec = PaperExecutor::new(cfg.execution.clone());
    let monitor: Box<dyn Monitor> = Box::new(ReplayMonitor::new(events, false));
    let engine = Engine::new(cfg, exec).run(monitor).await.unwrap();
    assert_eq!(engine.filled, 0);
    assert!(engine.executor().portfolio().positions.is_empty());
}

#[tokio::test]
async fn duplicate_signatures_are_filled_once() {
    let strat = StrategyConfig {
        sizing_mode: SizingMode::Fixed,
        fixed_sol: 1.0,
        ..Default::default()
    };
    let cfg = cfg_with(strat, frictionless_exec(10.0), vec!["L".into()]);
    let events = vec![
        buy("L", "dup", "MINT", 1.0, 1000.0),
        buy("L", "dup", "MINT", 1.0, 1000.0),
    ];
    let exec = PaperExecutor::new(cfg.execution.clone());
    let monitor: Box<dyn Monitor> = Box::new(ReplayMonitor::new(events, false));
    let engine = Engine::new(cfg, exec).run(monitor).await.unwrap();
    assert_eq!(engine.filled, 1);
}

#[tokio::test]
async fn max_position_sol_caps_deployment() {
    let strat = StrategyConfig {
        sizing_mode: SizingMode::Fixed,
        fixed_sol: 5.0,
        max_position_sol: 2.0,
        ..Default::default()
    };
    let cfg = cfg_with(strat, frictionless_exec(10.0), vec!["L".into()]);
    let events = vec![
        buy("L", "b1", "MINT", 5.0, 5000.0),
        buy("L", "b2", "MINT", 5.0, 5000.0),
    ];
    let exec = PaperExecutor::new(cfg.execution.clone());
    let monitor: Box<dyn Monitor> = Box::new(ReplayMonitor::new(events, false));
    let engine = Engine::new(cfg, exec).run(monitor).await.unwrap();
    let p = engine.executor().portfolio();
    // First buy clamped to 2.0; second buy hits the cap and is skipped.
    assert!((p.position_cost("MINT") - 2.0).abs() < 1e-9, "cost={}", p.position_cost("MINT"));
}
