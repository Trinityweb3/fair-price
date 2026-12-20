//! Bybit v5 spot: `wss://stream.bybit.com/v5/public/spot`, topic
//! `orderbook.1.<SYMBOL>`, heartbeat `{"op":"ping"}` every 20 s.

use super::VenueFeed;
use crate::types::{SymbolSpec, Venue};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, Deserialize)]
struct BookMsg {
    topic: String,
    data: Book,
}

#[derive(Debug, Deserialize)]
struct Book {
    #[serde(default)]
    b: Vec<Vec<String>>,
    #[serde(default)]
    a: Vec<Vec<String>>,
}

pub struct BybitFeed {
    symbol: SymbolSpec,
}

impl BybitFeed {
    pub fn new(symbol: &SymbolSpec) -> Self {
        BybitFeed { symbol: symbol.clone() }
    }
}

impl VenueFeed for BybitFeed {
    fn venue(&self) -> Venue {
        Venue::Bybit
    }

    fn url(&self) -> String {
        "wss://stream.bybit.com/v5/public/spot".to_string()
    }

    fn subscribe_message(&self) -> Option<String> {
        Some(
            json!({
                "op": "subscribe",
                "args": [format!("orderbook.1.{}", self.symbol.bybit_topic())],
            })
            .to_string(),
        )
    }

    fn ping_message(&self) -> Message {
        Message::Text(json!({"op": "ping"}).to_string())
    }

    fn ping_interval(&self) -> Duration {
        Duration::from_secs(20)
    }

    fn parse(&self, msg: &Message) -> Option<(f64, f64)> {
        let text = match msg {
            Message::Text(t) => t.as_str(),
            _ => return None,
        };
        let m: BookMsg = serde_json::from_str(text).ok()?;
        if !m.topic.starts_with("orderbook") {
            return None;
        }
        let bid = m.data.b.first()?.first()?.parse::<f64>().ok()?;
        let ask = m.data.a.first()?.first()?.parse::<f64>().ok()?;
        Some((bid, ask))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed() -> BybitFeed {
        BybitFeed::new(&SymbolSpec::parse("SOLUSDT").unwrap())
    }

    #[test]
    fn subscribe_targets_the_orderbook_topic() {
        let sub = feed().subscribe_message().unwrap();
        assert!(sub.contains("\"op\":\"subscribe\""));
        assert!(sub.contains("orderbook.1.SOLUSDT"));
    }

    #[test]
    fn heartbeat_is_the_documented_op_ping() {
        assert_eq!(
            feed().ping_message(),
            Message::Text(r#"{"op":"ping"}"#.to_string())
        );
        assert_eq!(feed().url(), "wss://stream.bybit.com/v5/public/spot");
    }

    #[test]
    fn parses_book_updates() {
        let snap = r#"{"topic":"orderbook.1.SOLUSDT","type":"snapshot","ts":1699999999999,"data":{"s":"SOLUSDT","b":[["146.94","45.3"]],"a":[["146.96","12.2"]],"u":123,"seq":1}}"#;
        assert_eq!(
            feed().parse(&Message::Text(snap.to_string())),
            Some((146.94, 146.96))
        );
    }

    #[test]
    fn ignores_pong_and_empty_sides() {
        assert_eq!(
            feed().parse(&Message::Text(r#"{"op":"pong"}"#.to_string())),
            None
        );
        let delta = r#"{"topic":"orderbook.1.SOLUSDT","type":"delta","ts":1699999999999,"data":{"b":[],"a":[["146.96","1.0"]]}}"#;
        assert_eq!(feed().parse(&Message::Text(delta.to_string())), None);
    }
}
