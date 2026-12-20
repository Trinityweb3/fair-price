//! BingX: `wss://open-api-ws.bingx.com/market`, dataType `<SYMBOL>@depth20`
//! with gzip-compressed binary frames, text `Ping` heartbeat every 20 s.

use super::VenueFeed;
use crate::types::{SymbolSpec, Venue};
use flate2::read::{GzDecoder, ZlibDecoder};
use serde::Deserialize;
use serde_json::json;
use std::io::Read;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug, Deserialize)]
struct DepthMsg {
    data: Depth,
}

#[derive(Debug, Deserialize)]
struct Depth {
    #[serde(default)]
    bids: Vec<Vec<String>>,
    #[serde(default)]
    asks: Vec<Vec<String>>,
}

/// BingX pushes gzip (sometimes zlib) binary frames; heartbeats and pongs
/// arrive as plain text. Try each in turn.
fn inflate_any(data: &[u8]) -> Option<String> {
    let mut out = String::new();
    if GzDecoder::new(data).read_to_string(&mut out).is_ok() {
        return Some(out);
    }
    let mut out = String::new();
    if ZlibDecoder::new(data).read_to_string(&mut out).is_ok() {
        return Some(out);
    }
    String::from_utf8(data.to_vec()).ok()
}

pub struct BingXFeed {
    symbol: SymbolSpec,
}

impl BingXFeed {
    pub fn new(symbol: &SymbolSpec) -> Self {
        BingXFeed { symbol: symbol.clone() }
    }
}

impl VenueFeed for BingXFeed {
    fn venue(&self) -> Venue {
        Venue::BingX
    }

    fn url(&self) -> String {
        "wss://open-api-ws.bingx.com/market".to_string()
    }

    fn subscribe_message(&self) -> Option<String> {
        Some(
            json!({
                "reqType": "sub",
                "dataType": self.symbol.bingx_data_type(),
            })
            .to_string(),
        )
    }

    fn ping_message(&self) -> Message {
        Message::Text("Ping".to_string())
    }

    fn ping_interval(&self) -> Duration {
        Duration::from_secs(20)
    }

    fn parse(&self, msg: &Message) -> Option<(f64, f64)> {
        let text = match msg {
            Message::Binary(b) => inflate_any(b)?,
            Message::Text(t) => t.clone(),
            _ => return None,
        };
        let m: DepthMsg = serde_json::from_str(&text).ok()?;
        let bid = m.data.bids.first()?.first()?.parse::<f64>().ok()?;
        let ask = m.data.asks.first()?.first()?.parse::<f64>().ok()?;
        Some((bid, ask))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed() -> BingXFeed {
        BingXFeed::new(&SymbolSpec::parse("SOLUSDT").unwrap())
    }

    #[test]
    fn subscribe_targets_depth20() {
        let sub = feed().subscribe_message().unwrap();
        assert!(sub.contains("\"reqType\":\"sub\""));
        assert!(sub.contains("SOLUSDT@depth20"));
        assert_eq!(feed().url(), "wss://open-api-ws.bingx.com/market");
    }

    #[test]
    fn heartbeat_is_the_text_ping() {
        assert_eq!(feed().ping_message(), Message::Text("Ping".to_string()));
    }

    #[test]
    fn parses_gzip_frames() {
        use flate2::write::GzEncoder;
        use std::io::Write;
        let payload = r#"{"dataType":"SOLUSDT@depth20","data":{"bids":[["146.94","10.5"],["146.9","8.1"]],"asks":[["146.96","3.2"],["147.0","4.4"]]}}"#;
        let mut enc = GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(payload.as_bytes()).unwrap();
        let bytes = enc.finish().unwrap();
        assert_eq!(
            feed().parse(&Message::Binary(bytes)),
            Some((146.94, 146.96))
        );
    }

    #[test]
    fn plain_pong_text_is_ignored() {
        assert_eq!(feed().parse(&Message::Text("Pong".to_string())), None);
    }
}
