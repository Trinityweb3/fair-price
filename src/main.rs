//! sol-fair-price — weighted Fair Price monitor over public CEX WebSocket feeds.
//!
//! Layout: `venues/*` stream quotes into the `Aggregator`, the printer task
//! renders one status line per print interval, Ctrl-C shuts everything down
//! cleanly. This is a monitoring tool: read-only public feeds, no keys,
//! no orders.

mod aggregator;
mod cli;
mod config;
mod printer;
mod types;
mod venues;

use aggregator::{evaluate, Aggregator};
use chrono::Local;
use clap::Parser;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use types::Venue;

#[tokio::main]
async fn main() {
    let cli = cli::Cli::parse();
    let settings = match config::resolve(&cli) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };

    let venues_desc = settings
        .active
        .iter()
        .map(|(v, w)| format!("{v}:{w}"))
        .collect::<Vec<_>>()
        .join(",");
    eprintln!(
        "sol-fair-price: symbol={} venues=[{}] print_interval_ms={} stale_after_ms={} (Ctrl-C to exit)",
        settings.symbol.display,
        venues_desc,
        settings.print_interval_ms,
        settings.stale_after_ms
    );

    let agg = Arc::new(Aggregator::new());
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let mut handles = Vec::new();
    for (venue, _weight) in settings.active.clone() {
        let feed = venues::make_feed(venue, &settings.symbol);
        handles.push(tokio::spawn(venues::run_venue(
            feed,
            agg.clone(),
            settings.verbose,
            shutdown_rx.clone(),
        )));
    }

    handles.push(tokio::spawn(run_printer(
        agg.clone(),
        settings.active,
        settings.print_interval_ms,
        settings.stale_after_ms,
        shutdown_rx,
    )));

    // Ctrl-C -> clean shutdown.
    if tokio::signal::ctrl_c().await.is_err() {
        eprintln!("error: failed to install Ctrl-C handler");
        std::process::exit(1);
    }
    let _ = shutdown_tx.send(true);
    eprintln!("\n[main] Ctrl-C received, shutting down.");

    // Every task selects on the shutdown flag; give them a bounded moment
    // to wind down before the process exits.
    for h in handles {
        let _ = tokio::time::timeout(Duration::from_secs(2), h).await;
    }
}

/// Console task: one status line every `print_interval_ms`, flushed to
/// stdout immediately.
async fn run_printer(
    agg: Arc<Aggregator>,
    active: Vec<(Venue, f64)>,
    print_interval_ms: u64,
    stale_after_ms: u64,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut tick = tokio::time::interval(Duration::from_millis(print_interval_ms.max(1)));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let (fair, rows) = evaluate(&active, &agg.snapshot(), stale_after_ms);
                println!("{}", printer::format_line(&Local::now(), fair, &rows));
                let _ = std::io::stdout().flush();
            }
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
        }
    }
}
