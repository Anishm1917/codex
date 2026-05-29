//! CLI entry point for the copy-trading bot.

use anyhow::Context;
use clap::{Parser, Subcommand};
use copytrade::config::Config;
use copytrade::engine::Engine;
use copytrade::execution::paper::PaperExecutor;
use copytrade::execution::Executor;
use copytrade::monitor::mock::ReplayMonitor;
use copytrade::monitor::Monitor;
use copytrade::report;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "copytrade",
    about = "Speed-first Solana memecoin copy-trading bot (paper trading)",
    version
)]
struct Cli {
    /// Path to the TOML config file.
    #[arg(short, long, default_value = "config.toml")]
    config: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Back-test / paper-trade by replaying a JSON file of leader trades.
    Simulate {
        /// JSON array of leader TradeEvents to replay.
        #[arg(short, long)]
        events: PathBuf,
        /// Sleep between events to reproduce their original cadence.
        #[arg(long)]
        respect_timing: bool,
    },
    /// Run against a live Solana wallet stream (requires the `live-monitor` feature).
    Run,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();
    let cfg = Config::load(&cli.config)
        .with_context(|| format!("loading config from {}", cli.config.display()))?;

    match cli.command {
        Command::Simulate {
            events,
            respect_timing,
        } => {
            let monitor: Box<dyn Monitor> =
                Box::new(ReplayMonitor::from_file(&events, respect_timing).with_context(
                    || format!("loading events from {}", events.display()),
                )?);
            let executor = PaperExecutor::new(cfg.execution.clone());
            let engine = Engine::new(cfg, executor).run(monitor).await?;
            print!("{}", report::render(engine.executor().portfolio()));
        }
        Command::Run => {
            run_live(cfg).await?;
        }
    }
    Ok(())
}

#[cfg(feature = "live-monitor")]
async fn run_live(cfg: Config) -> anyhow::Result<()> {
    use copytrade::monitor::ws::WsMonitor;

    let monitor: Box<dyn Monitor> = Box::new(WsMonitor::from_config(&cfg)?);
    let executor = PaperExecutor::new(cfg.execution.clone());

    // Run until Ctrl-C, then print the report.
    let engine = Engine::new(cfg, executor);
    tokio::select! {
        res = engine.run(monitor) => {
            let engine = res?;
            print!("{}", report::render(engine.executor().portfolio()));
        }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("shutdown signal received");
        }
    }
    Ok(())
}

#[cfg(not(feature = "live-monitor"))]
async fn run_live(_cfg: Config) -> anyhow::Result<()> {
    anyhow::bail!(
        "live monitoring is not compiled in.\n\
         Rebuild with: cargo run --features live-monitor -- run\n\
         and set monitor.ws_url / monitor.http_url in your config."
    )
}
