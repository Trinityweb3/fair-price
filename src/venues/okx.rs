//! OKX v5 public: `wss://ws.okx.com:443/ws/v5/public`, channel `bbo-tbt`
//! with `instId` `<BASE>-<QUOTE>`, text `ping` heartbeat every 25 s.

use super::VenueFeed;
use crate::types::{SymbolSpec, Venue};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, Deserialize)]
struct BboMsg {
    #[serde(default)]
    data: Vec<Bbo>,
}

#[derive(Debug, Deserialize)]
struct Bbo {
    bidPx: String,
    askPx: String,
}

pub struct OkxFeed {
    symbol: SymbolSpec,
}

impl OkxFeed {
    pub fn new(symbol: &SymbolSpec) -> Self {
        OkxFeed { symbol: symbol.clone() }
    }
}

impl VenueFeed for OkxFeed {
    fn venue(&self) -> Venue {
        Venue::Okx
    }

    fn url(&self) -> String {
        "wss://ws.okx.com:443/ws/v5/public".to_string()
    }

    fn subscribe_message(&self) -> Option<String> {
        Some(
            json!({
                "op": "subscribe",
                "args": [
                    {"channel": "bbo-tbt", "instId": self.symbol.okx_inst_id()}
                ]
            })
            .to_string(),
        )
    }

    fn ping_message(&self) -> Message {
        Message::Text("ping".to_string())
    }

    fn ping_interval(&self) -> Duration {
        Duration::from_secs(25)
    }

    fn parse(&self, msg: &Message) -> Option<(f64, f64)> {
        let text = match msg {
            Message::Text(t) => t.as_str(),
            _ => return None,
        };
        let m: BboMsg = serde_json::from_str(text).ok()?;
        let bbo = m.data.first()?;
        let bid = bbo.bidPx.parse::<f64>().ok()?;
        let ask = bbo.askPx.parse::<f64>().ok()?;
        Some((bid, ask))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed() -> OkxFeed {
        OkxFeed::new(&SymbolSpec::parse("SOLUSDT").unwrap())
    }

    #[test]
    fn subscribe_uses_the_inst_id_form() {
        let sub = feed().subscribe_message().unwrap();
        assert!(sub.contains("\"channel\":\"bbo-tbt\""));
        assert!(sub.contains("\"instId\":\"SOL-USDT\""));
    }

    #[test]
    fn heartbeat_is_the_text_ping() {
        assert_eq!(feed().ping_message(), Message::Text("ping".to_string()));
        assert_eq!(feed().url(), "wss://ws.okx.com:443/ws/v5/public");
    }

    #[test]
    fn parses_bbo_payload() {
        let payload = r#"{"arg":{"channel":"bbo-tbt","instId":"SOL-USDT"},"data":[{"askPx":"146.96","askSz":"12.2","bidPx":"146.94","bidSz":"45.3","ts":"1699999999999"}]}"#;
        assert_eq!(
            feed().parse(&Message::Text(payload.to_string())),
            Some((146.94, 146.96))
        );
    }

    #[test]
    fn ignores_pong_and_subscribe_ack() {
        assert_eq!(feed().parse(&Message::Text("pong".to_string())), None);
        let ack = r#"{"event":"subscribe","arg":{"channel":"bbo-tbt","instId":"SOL-USDT"}}"#;
        assert_eq!(feed().parse(&Message::Text(ack.to_string())), None);
    }
}
