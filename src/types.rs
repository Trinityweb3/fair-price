//! Shared types: the venue registry and per-venue symbol normalization.

use std::fmt;

/// Supported venues. Variant order is the console display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Venue {
    Binance,
    Bybit,
    Okx,
    Gate,
    BingX,
}

impl Venue {
    /// Parse a CLI/config key such as "binance" (case-insensitive).
    pub fn from_key(s: &str) -> Option<Venue> {
        match s.trim().to_ascii_lowercase().as_str() {
            "binance" => Some(Venue::Binance),
            "bybit" => Some(Venue::Bybit),
            "okx" => Some(Venue::Okx),
            "gate" | "gateio" | "gate.io" => Some(Venue::Gate),
            "bingx" => Some(Venue::BingX),
            _ => None,
        }
    }

    /// Lowercase venue name as used in the console line and in weights.
    pub fn name(&self) -> &'static str {
        match self {
            Venue::Binance => "binance",
            Venue::Bybit => "bybit",
            Venue::Okx => "okx",
            Venue::Gate => "gate",
            Venue::BingX => "bingx",
        }
    }
}

impl fmt::Display for Venue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A trading symbol in canonical upper form, e.g. `SOLUSDT`.
///
/// Only `<BASE>USDT` pairs are supported; per-venue spellings are derived
/// from `base`/`quote` on demand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolSpec {
    /// Canonical display form, e.g. `SOLUSDT`.
    pub display: String,
    /// Base currency, e.g. `SOL`.
    pub base: String,
    /// Quote currency, always `USDT`.
    pub quote: String,
}

impl SymbolSpec {
    /// Parse and normalize a user-supplied symbol, e.g. "solusdt" -> SOLUSDT.
    pub fn parse(raw: &str) -> Result<SymbolSpec, String> {
        let up = raw.trim().to_ascii_uppercase();
        if up.is_empty() || !up.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(format!(
                "symbol `{raw}` must be alphanumeric, e.g. SOLUSDT, BTCUSDT, ETHUSDT"
            ));
        }
        let quote = "USDT";
        if !up.ends_with(quote) || up.len() <= quote.len() {
            return Err(format!(
                "symbol `{raw}` must be a <BASE>USDT pair, e.g. SOLUSDT, BTCUSDT, ETHUSDT"
            ));
        }
        let base = up[..up.len() - quote.len()].to_string();
        Ok(SymbolSpec {
            display: up,
            base,
            quote: quote.to_string(),
        })
    }

    /// Binance stream name, e.g. `solusdt@bookTicker`.
    pub fn binance_stream(&self) -> String {
        format!(
            "{}{}@bookTicker",
            self.base.to_ascii_lowercase(),
            self.quote.to_ascii_lowercase()
        )
    }

    /// Bybit orderbook topic, e.g. `SOLUSDT`.
    pub fn bybit_topic(&self) -> String {
        self.display.clone()
    }

    /// OKX instrument id, e.g. `SOL-USDT`.
    pub fn okx_inst_id(&self) -> String {
        format!("{}-{}", self.base, self.quote)
    }

    /// Gate.io currency pair, e.g. `SOL_USDT`.
    pub fn gate_pair(&self) -> String {
        format!("{}_{}", self.base, self.quote)
    }

    /// BingX data type, e.g. `SOLUSDT@depth20`.
    pub fn bingx_data_type(&self) -> String {
        format!("{}@depth20", self.display)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalizes_symbols() {
        let s = SymbolSpec::parse("solusdt").unwrap();
        assert_eq!(s.display, "SOLUSDT");
        assert_eq!(s.base, "SOL");
        assert_eq!(s.quote, "USDT");
        assert_eq!(s.binance_stream(), "solusdt@bookTicker");
        assert_eq!(s.bybit_topic(), "SOLUSDT");
        assert_eq!(s.okx_inst_id(), "SOL-USDT");
        assert_eq!(s.gate_pair(), "SOL_USDT");
        assert_eq!(s.bingx_data_type(), "SOLUSDT@depth20");
    }

    #[test]
    fn supported_reference_symbols() {
        for sym in ["SOLUSDT", "BTCUSDT", "ETHUSDT"] {
            assert!(SymbolSpec::parse(sym).is_ok(), "{sym} should parse");
        }
    }

    #[test]
    fn rejects_non_usdt_and_garbage() {
        assert!(SymbolSpec::parse("SOLEUR").is_err());
        assert!(SymbolSpec::parse("USDT").is_err());
        assert!(SymbolSpec::parse("SOL/USDT").is_err());
        assert!(SymbolSpec::parse("").is_err());
        assert!(SymbolSpec::parse("S OL").is_err());
    }

    #[test]
    fn venue_keys_parse_case_insensitively() {
        assert_eq!(Venue::from_key("Binance"), Some(Venue::Binance));
        assert_eq!(Venue::from_key("BYBIT"), Some(Venue::Bybit));
        assert_eq!(Venue::from_key("okx"), Some(Venue::Okx));
        assert_eq!(Venue::from_key("gate.io"), Some(Venue::Gate));
        assert_eq!(Venue::from_key("bingx"), Some(Venue::BingX));
        assert_eq!(Venue::from_key("kraken"), None);
    }
}
