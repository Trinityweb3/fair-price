//! Settings resolution: CLI flags > `config.toml` > built-in defaults.

use crate::cli::Cli;
use crate::types::{SymbolSpec, Venue};
use std::collections::{BTreeMap, HashMap};

/// Raw `config.toml` representation; every field is optional.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct ConfigFile {
    pub symbol: Option<String>,
    pub print_interval_ms: Option<u64>,
    pub stale_after_ms: Option<u64>,
    pub venues: Option<HashMap<String, f64>>,
}

/// Fully resolved run settings.
#[derive(Debug)]
pub struct Settings {
    pub symbol: SymbolSpec,
    /// Enabled venues (weight > 0), ordered by `Venue` for stable output.
    pub active: Vec<(Venue, f64)>,
    pub print_interval_ms: u64,
    pub stale_after_ms: u64,
    pub verbose: bool,
}

const DEFAULT_WEIGHTS: &[(&str, f64)] = &[("binance", 0.5), ("bybit", 0.25), ("okx", 0.25)];

/// Parse a `--weights` value such as `binance:0.5,bybit:0.25,okx:0.25`.
pub fn parse_weights(spec: &str) -> Result<Vec<(Venue, f64)>, String> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (key, val) = part
            .split_once(':')
            .ok_or_else(|| format!("bad weights item `{part}`: expected `venue:weight`"))?;
        let venue = Venue::from_key(key).ok_or_else(|| {
            format!("unknown venue `{key}` (known: binance, bybit, okx, gate, bingx)")
        })?;
        let w: f64 = val
            .trim()
            .parse()
            .map_err(|e| format!("bad weight `{val}`: {e}"))?;
        if !(w >= 0.0 && w.is_finite()) {
            return Err(format!("weight for `{key}` must be >= 0, got {w}"));
        }
        out.push((venue, w));
    }
    if out.is_empty() {
        return Err("empty --weights value".to_string());
    }
    Ok(out)
}

/// Merge CLI flags, optional config file and built-in defaults.
pub fn merge(cli: &Cli, file: Option<&ConfigFile>) -> Result<Settings, String> {
    let symbol_raw = cli
        .symbol
        .clone()
        .or_else(|| file.and_then(|f| f.symbol.clone()))
        .unwrap_or_else(|| "SOLUSDT".to_string());
    let symbol = SymbolSpec::parse(&symbol_raw)?;

    let pairs: Vec<(Venue, f64)> = if let Some(spec) = &cli.weights {
        parse_weights(spec)?
    } else if let Some(venues) = file.and_then(|f| f.venues.as_ref()) {
        let mut v = Vec::new();
        for (key, w) in venues {
            let venue = Venue::from_key(key)
                .ok_or_else(|| format!("unknown venue in config: `{key}`"))?;
            if !(*w >= 0.0 && w.is_finite()) {
                return Err(format!("bad weight for `{key}` in config: {w}"));
            }
            v.push((venue, *w));
        }
        v
    } else {
        DEFAULT_WEIGHTS
            .iter()
            .map(|(k, w)| (Venue::from_key(k).unwrap(), *w))
            .collect()
    };

    let mut by_venue: BTreeMap<Venue, f64> = BTreeMap::new();
    for (v, w) in pairs {
        by_venue.insert(v, w);
    }
    let active: Vec<(Venue, f64)> = by_venue.into_iter().filter(|(_, w)| *w > 0.0).collect();
    if active.is_empty() {
        return Err("no venues enabled: all weights are zero".to_string());
    }

    let print_interval_ms = cli
        .print_interval_ms
        .or_else(|| file.and_then(|f| f.print_interval_ms))
        .unwrap_or(250);
    let stale_after_ms = cli
        .stale_after_ms
        .or_else(|| file.and_then(|f| f.stale_after_ms))
        .unwrap_or(3_000);

    Ok(Settings {
        symbol,
        active,
        print_interval_ms,
        stale_after_ms,
        verbose: cli.verbose,
    })
}

/// Load the config: `--config PATH` (error when missing) or `./config.toml`
/// when it happens to exist.
pub fn load(cli: &Cli) -> Result<Option<ConfigFile>, String> {
    let path = match &cli.config {
        Some(p) => std::path::PathBuf::from(p),
        None => {
            let default = std::path::PathBuf::from("config.toml");
            if !default.exists() {
                return Ok(None);
            }
            default
        }
    };
    if !path.exists() {
        return Err(format!("config file not found: {}", path.display()));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let cfg: ConfigFile = toml::from_str(&text)
        .map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
    Ok(Some(cfg))
}

/// `load` + `merge`.
pub fn resolve(cli: &Cli) -> Result<Settings, String> {
    let file = load(cli)?;
    merge(cli, file.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn cli(args: &[&str]) -> Cli {
        Cli::parse_from(std::iter::once("sol-fair-price").chain(args.iter().copied()))
    }

    #[test]
    fn parses_weights_string() {
        let v = parse_weights("binance:0.5, bybit:0.25,okx:1").unwrap();
        assert_eq!(
            v,
            vec![
                (Venue::Binance, 0.5),
                (Venue::Bybit, 0.25),
                (Venue::Okx, 1.0)
            ]
        );
    }

    #[test]
    fn rejects_bad_weights() {
        assert!(parse_weights("kraken:1").is_err());
        assert!(parse_weights("binance:abc").is_err());
        assert!(parse_weights("binance:-1").is_err());
        assert!(parse_weights("binance").is_err());
        assert!(parse_weights("").is_err());
    }

    #[test]
    fn defaults_without_config() {
        let s = merge(&cli(&[]), None).unwrap();
        assert_eq!(s.symbol.display, "SOLUSDT");
        assert_eq!(
            s.active,
            vec![
                (Venue::Binance, 0.5),
                (Venue::Bybit, 0.25),
                (Venue::Okx, 0.25)
            ]
        );
        assert_eq!(s.print_interval_ms, 250);
        assert_eq!(s.stale_after_ms, 3000);
        assert!(!s.verbose);
    }

    #[test]
    fn cli_overrides_config_and_defaults() {
        let text = r#"
symbol = "BTCUSDT"
print_interval_ms = 500
stale_after_ms = 8000

[venues]
binance = 0.4
bybit = 0.6
okx = 0.0
"#;
        let f: ConfigFile = toml::from_str(text).unwrap();
        let s = merge(
            &cli(&["--symbol", "ETHUSDT", "--print-interval-ms", "100"]),
            Some(&f),
        )
        .unwrap();
        assert_eq!(s.symbol.display, "ETHUSDT");
        assert_eq!(s.print_interval_ms, 100);
        assert_eq!(s.stale_after_ms, 8000);
        assert_eq!(s.active, vec![(Venue::Binance, 0.4), (Venue::Bybit, 0.6)]);
    }

    #[test]
    fn zero_weights_disable_venues() {
        let f: ConfigFile = toml::from_str("[venues]\nokx = 0.5\n").unwrap();
        let s = merge(&cli(&[]), Some(&f)).unwrap();
        assert_eq!(s.active, vec![(Venue::Okx, 0.5)]);
    }

    #[test]
    fn all_disabled_is_an_error() {
        let f: ConfigFile = toml::from_str("[venues]\nokx = 0.0\n").unwrap();
        assert!(merge(&cli(&[]), Some(&f)).is_err());
    }

    #[test]
    fn cli_weights_replace_config_weights() {
        let f: ConfigFile = toml::from_str("[venues]\nokx = 0.9\n").unwrap();
        let s = merge(&cli(&["--weights", "binance:1"]), Some(&f)).unwrap();
        assert_eq!(s.active, vec![(Venue::Binance, 1.0)]);
    }
}
