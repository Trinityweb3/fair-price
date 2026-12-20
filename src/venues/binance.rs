//! Binance: `wss://stream.binance.com:9443/ws/<symbol_lower>@bookTicker`
//! with `b` (best bid) and `a` (best ask) string fields.

use super::VenueFeed;
use crate::types::{SymbolSpec, Venue};
use serde::Deserialize;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, Deserialize)]
struct BookTicker {
    b: String,
    a: String,
}

pub struct BinanceFeed {
    symbol: SymbolSpec,
}

impl BinanceFeed {
    pub fn new(symbol: &SymbolSpec) -> Self {
        BinanceFeed { symbol: symbol.clone() }
    }
}

impl VenueFeed for BinanceFeed {
    fn venue(&self) -> Venue {
        Venue::Binance
    }

    fn url(&self) -> String {
        format!(
            "wss://stream.binance.com:9443/ws/{}",
            self.symbol.binance_stream()
        )
    }

    fn subscribe_message(&self) -> Option<String> {
        None // the URL path already selects the stream
    }

    fn ping_message(&self) -> Message {
        // Binance defines no app-level ping; keep NATs open with a
        // protocol-level ping. (Server pings are auto-ponged on read.)
        Message::Ping(b"ping".to_vec())
    }

    fn ping_interval(&self) -> Duration {
        Duration::from_secs(30)
    }

    fn parse(&self, msg: &Message) -> Option<(f64, f64)> {
        let text = match msg {
            Message::Text(t) => t.as_str(),
            _ => return None,
        };
        let t: BookTicker = serde_json::from_str(text).ok()?;
        let bid = t.b.parse::<f64>().ok()?;
        let ask = t.a.parse::<f64>().ok()?;
        Some((bid, ask))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed() -> BinanceFeed {
        BinanceFeed::new(&SymbolSpec::parse("SOLUSDT").unwrap())
    }

    #[test]
    fn url_selects_the_book_ticker_stream() {
        assert_eq!(
            feed().url(),
            "wss://stream.binance.com:9443/ws/solusdt@bookTicker"
        );
        assert!(feed().subscribe_message().is_none());
    }

    #[test]
    fn parses_book_ticker_payload() {
        let payload = r#"{"u":400900217,"s":"SOLUSDT","b":"146.94","B":"45.30","a":"146.96","A":"12.2"}"#;
        assert_eq!(
            feed().parse(&Message::Text(payload.to_string())),
            Some((146.94, 146.96))
        );
    }

    #[test]
    fn rejects_control_frames() {
        assert_eq!(feed().parse(&Message::Pong(Vec::new())), None);
        assert_eq!(feed().parse(&Message::Binary(vec![1, 2, 3])), None);
    }
}
