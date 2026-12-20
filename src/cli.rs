//! Command-line interface (clap derive).

use clap::Parser;

/// Weighted Fair Price monitor: aggregates mid prices from public CEX
/// WebSocket feeds and prints them to the console. Monitoring only — no
/// orders, no keys.
#[derive(Debug, Parser)]
#[command(name = "sol-fair-price", version)]
pub struct Cli {
    /// Trading symbol, e.g. SOLUSDT, BTCUSDT, ETHUSDT.
    #[arg(long)]
    pub symbol: Option<String>,

    /// Venue weights as `venue:weight` pairs, comma-separated, e.g.
    /// `binance:0.5,bybit:0.25,okx:0.25`. Replaces the config file's venue
    /// table entirely. A weight of 0 disables the venue.
    #[arg(long, value_name = "VENUE:WEIGHT,...")]
    pub weights: Option<String>,

    /// TOML config path; defaults to ./config.toml when that file exists.
    #[arg(long, value_name = "PATH")]
    pub config: Option<String>,

    /// Minimum delay between console lines, in milliseconds.
    #[arg(long, value_name = "MS")]
    pub print_interval_ms: Option<u64>,

    /// A venue's quote is stale once it is older than this, in milliseconds.
    #[arg(long, value_name = "MS")]
    pub stale_after_ms: Option<u64>,

    /// Verbose per-message logs on stderr.
    #[arg(short, long)]
    pub verbose: bool,
}
