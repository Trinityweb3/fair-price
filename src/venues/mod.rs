//! Venue adapters and the shared connection runner (reconnect + heartbeat).

pub mod binance;
pub mod bingx;
pub mod bybit;
pub mod gate;
pub mod okx;

use crate::aggregator::Aggregator;
use crate::types::{SymbolSpec, Venue};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;

/// Reconnect backoff after a failed connection or a dropped stream.
const RECONNECT_BACKOFF_SECS: u64 = 2;
/// Force a reconnect when no inbound frame arrives within this window, even
/// if the socket has not errored (stalled NATs and the like).
const IDLE_TIMEOUT_SECS: u64 = 60;

/// One venue adapter.
pub trait VenueFeed: Send + Sync {
    /// Which venue this adapter feeds.
    fn venue(&self) -> Venue;
    /// WebSocket URL to connect to.
    fn url(&self) -> String;
    /// Subscription message sent right after connect, or `None` when the
    /// URL already selects the stream.
    fn subscribe_message(&self) -> Option<String>;
    /// Heartbeat frame sent every `ping_interval` while connected.
    fn ping_message(&self) -> Message;
    /// Heartbeat period.
    fn ping_interval(&self) -> Duration;
    /// Extract `(bid, ask)` from an inbound frame; `None` for control
    /// frames (pongs, subscribe acks, empty book deltas, ...).
    fn parse(&self, msg: &Message) -> Option<(f64, f64)>;
}

/// Build the adapter for an enabled venue.
pub fn make_feed(venue: Venue, symbol: &SymbolSpec) -> Box<dyn VenueFeed> {
    match venue {
        Venue::Binance => Box::new(binance::BinanceFeed::new(symbol)),
        Venue::Bybit => Box::new(bybit::BybitFeed::new(symbol)),
        Venue::Okx => Box::new(okx::OkxFeed::new(symbol)),
        Venue::Gate => Box::new(gate::GateFeed::new(symbol)),
        Venue::BingX => Box::new(bingx::BingXFeed::new(symbol)),
    }
}

/// Run one venue for the whole process lifetime: connect, subscribe, stream
/// quotes into the aggregator; on failure warn once, back off 2 s and retry.
/// Stalled-but-open connections are recycled by the idle watchdog. The
/// aggregator drops the venue from the Fair Price once its quote goes stale.
pub async fn run_venue(
    feed: Box<dyn VenueFeed>,
    agg: Arc<Aggregator>,
    verbose: bool,
    mut shutdown: watch::Receiver<bool>,
) {
    let venue = feed.venue();
    let mut warned = false;
    loop {
        if *shutdown.borrow_and_update() {
            return;
        }

        match tokio_tungstenite::connect_async(feed.url()).await {
            Err(e) => {
                if !warned {
                    eprintln!(
                        "[{venue}] connect failed: {e}; retrying every {RECONNECT_BACKOFF_SECS}s"
                    );
                    warned = true;
                }
                if sleep_or_shutdown(RECONNECT_BACKOFF_SECS, &mut shutdown).await {
                    return;
                }
                continue;
            }
            Ok((mut ws, _response)) => {
                if let Some(sub) = feed.subscribe_message() {
                    if let Err(e) = ws.send(Message::Text(sub)).await {
                        if !warned {
                            eprintln!("[{venue}] subscribe failed: {e}; retrying");
                            warned = true;
                        }
                        if sleep_or_shutdown(RECONNECT_BACKOFF_SECS, &mut shutdown).await {
                            return;
                        }
                        continue;
                    }
                }

                let mut ping = tokio::time::interval(feed.ping_interval());
                ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let mut lost = false;
                loop {
                    // Fresh on every iteration: any inbound frame or outbound
                    // heartbeat resets the idle watchdog.
                    let idle = tokio::time::sleep(Duration::from_secs(IDLE_TIMEOUT_SECS));
                    tokio::select! {
                        msg = ws.next() => {
                            match msg {
                                None => {
                                    lost = true;
                                    break;
                                }
                                Some(Ok(frame)) => match feed.parse(&frame) {
                                    Some((bid, ask)) => {
                                        let mid = (bid + ask) * 0.5;
                                        agg.update(venue, mid);
                                        warned = false; // venue healthy again
                                        if verbose {
                                            eprintln!("[{venue}] bid={bid:.4} ask={ask:.4} mid={mid:.6}");
                                        }
                                    }
                                    None => {
                                        if verbose {
                                            eprintln!("[{venue}] (frame) {}", frame_summary(&frame));
                                        }
                                    }
                                },
                                Some(Err(e)) => {
                                    if !warned {
                                        eprintln!("[{venue}] stream error: {e}; reconnecting");
                                        warned = true;
                                    }
                                    lost = true;
                                    break;
                                }
                            }
                        }
                        _ = ping.tick() => {
                            if let Err(e) = ws.send(feed.ping_message()).await {
                                if !warned {
                                    eprintln!("[{venue}] heartbeat failed: {e}; reconnecting");
                                    warned = true;
                                }
                                lost = true;
                                break;
                            }
                        }
                        _ = idle => {
                            if !warned {
                                eprintln!(
                                    "[{venue}] no frames for {IDLE_TIMEOUT_SECS}s; reconnecting"
                                );
                                warned = true;
                            }
                            lost = true;
                            break;
                        }
                        changed = shutdown.changed() => {
                            if changed.is_err() || *shutdown.borrow() {
                                return;
                            }
                        }
                    }
                }
                if lost {
                    if !warned {
                        eprintln!("[{venue}] connection lost; reconnecting");
                        warned = true;
                    }
                    if sleep_or_shutdown(RECONNECT_BACKOFF_SECS, &mut shutdown).await {
                        return;
                    }
                }
            }
        }
    }
}

/// Sleep, but wake up early on shutdown. Returns `true` when we should exit.
async fn sleep_or_shutdown(secs: u64, shutdown: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(Duration::from_secs(secs)) => false,
        changed = shutdown.changed() => changed.is_err() || *shutdown.borrow(),
    }
}

/// Short human-readable frame description for `--verbose` logs.
fn frame_summary(m: &Message) -> String {
    match m {
        Message::Text(t) => {
            let cut: String = t.chars().take(120).collect();
            format!("text: {cut}")
        }
        Message::Binary(b) => format!("binary: {} bytes", b.len()),
        Message::Ping(_) => "ping".to_string(),
        Message::Pong(_) => "pong".to_string(),
        Message::Close(c) => format!("close: {c:?}"),
        Message::Frame(_) => "raw frame".to_string(),
    }
}
