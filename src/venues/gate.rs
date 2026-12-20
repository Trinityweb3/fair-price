//! Gate.io v4: `wss://api.gateio.ws/ws/v4/`, channel `spot.book_ticker`
//! with pair `<BASE>_<QUOTE>`, `{"channel":"spot.ping"}` every 15 s.

use super::VenueFeed;
use crate::types::{SymbolSpec, Venue};
use serde::Deserialize;
use serde_json::json;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, Deserialize)]
struct UpdateMsg {
    channel: String,
    result: Ticker,
}

#[derive(Debug, Deserialize)]
struct Ticker {
    b: String,
    a: String,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub struct GateFeed {
    symbol: SymbolSpec,
}

impl GateFeed {
    pub fn new(symbol: &SymbolSpec) -> Self {
        GateFeed { symbol: symbol.clone() }
    }
}

impl VenueFeed for GateFeed {
    fn venue(&self) -> Venue {
        Venue::Gate
    }

    fn url(&self) -> String {
        "wss://api.gateio.ws/ws/v4/".to_string()
    }

    fn subscribe_message(&self) -> Option<String> {
        Some(
            json!({
                "time": unix_now(),
                "channel": "spot.book_ticker",
                "event": "subscribe",
                "payload": [self.symbol.gate_pair()],
            })
            .to_string(),
        )
    }

    fn ping_message(&self) -> Message {
        Message::Text(json!({"time": unix_now(), "channel": "spot.ping"}).to_string())
    }

    fn ping_interval(&self) -> Duration {
        Duration::from_secs(15)
    }

    fn parse(&self, msg: &Message) -> Option<(f64, f64)> {
        let text = match msg {
            Message::Text(t) => t.as_str(),
            _ => return None,
        };
        let m: UpdateMsg = serde_json::from_str(text).ok()?;
        if m.channel != "spot.book_ticker" {
            return None;
        }
        let bid = m.result.b.parse::<f64>().ok()?;
        let ask = m.result.a.parse::<f64>().ok()?;
        Some((bid, ask))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed() -> GateFeed {
        GateFeed::new(&SymbolSpec::parse("SOLUSDT").unwrap())
    }

    #[test]
    fn subscribe_uses_the_pair_form() {
        let sub = feed().subscribe_message().unwrap();
        assert!(sub.contains("\"channel\":\"spot.book_ticker\""));
        assert!(sub.contains("\"event\":\"subscribe\""));
        assert!(sub.contains("\"SOL_USDT\""));
    }

    #[test]
    fn heartbeat_is_spot_ping() {
        match feed().ping_message() {
            Message::Text(t) => assert!(t.contains("\"channel\":\"spot.ping\"")),
            other => panic!("expected text ping, got {other:?}"),
        }
        assert_eq!(feed().url(), "wss://api.gateio.ws/ws/v4/");
    }

    #[test]
    fn parses_book_ticker_updates() {
        let upd = r#"{"time":1699999999,"timeMs":1699999999000,"channel":"spot.book_ticker","event":"update","result":{"t":1699999999000,"u":123,"s":"SOL_USDT","b":"146.94","B":"45.3","a":"146.96","A":"12.2"}}"#;
        assert_eq!(
            feed().parse(&Message::Text(upd.to_string())),
            Some((146.94, 146.96))
        );
    }

    #[test]
    fn ignores_ping_replies() {
        let pong = r#"{"time":1699999999,"channel":"spot.ping","event":null,"error":null,"result":{"status":"success"}}"#;
        assert_eq!(feed().parse(&Message::Text(pong.to_string())), None);
    }
}
