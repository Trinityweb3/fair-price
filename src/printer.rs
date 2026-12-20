//! Console line rendering: `HH:MM:SS.mmm FAIR=... | venue=... | stale=...`.

use crate::aggregator::{QuoteStatus, VenueRow};
use chrono::{DateTime, Local};
use std::fmt::Write as _;

/// Render the line body after the timestamp (unit-testable).
pub fn format_body(fair: Option<f64>, rows: &[VenueRow]) -> String {
    let mut line = String::with_capacity(160);
    match fair {
        Some(f) => {
            let _ = write!(line, "FAIR={f:.6}");
        }
        None => line.push_str("FAIR=--"),
    }
    line.push_str(" | ");
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            line.push(' ');
        }
        let value = match row.status {
            QuoteStatus::Fresh(mid) => format!("{mid:.2}"),
            QuoteStatus::NoData => "--".to_string(),
            QuoteStatus::Stale => "STALE".to_string(),
        };
        let _ = write!(line, "{}={} ({:.2})", row.venue, value, row.weight);
    }
    line.push_str(" | stale=");
    let stale: Vec<&str> = rows
        .iter()
        .filter(|r| !matches!(r.status, QuoteStatus::Fresh(_)))
        .map(|r| r.venue.name())
        .collect();
    if stale.is_empty() {
        line.push_str("none");
    } else {
        line.push_str(&stale.join(","));
    }
    line
}

/// Full console line with a local timestamp.
pub fn format_line(now: &DateTime<Local>, fair: Option<f64>, rows: &[VenueRow]) -> String {
    format!("{} {}", now.format("%H:%M:%S%.3f"), format_body(fair, rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Venue;

    fn row(venue: Venue, weight: f64, status: QuoteStatus) -> VenueRow {
        VenueRow { venue, weight, status }
    }

    #[test]
    fn body_matches_the_documented_shape() {
        let rows = vec![
            row(Venue::Binance, 0.5, QuoteStatus::Fresh(150.104)),
            row(Venue::Bybit, 0.25, QuoteStatus::Fresh(150.121)),
            row(Venue::Okx, 0.25, QuoteStatus::Fresh(150.152)),
        ];
        let fair = Some(150.104 * 0.5 + 150.121 * 0.25 + 150.152 * 0.25);
        let body = format_body(fair, &rows);
        assert_eq!(
            body,
            "FAIR=150.120250 | binance=150.10 (0.50) bybit=150.12 (0.25) okx=150.15 (0.25) | stale=none"
        );
    }

    #[test]
    fn stale_venues_show_and_renormalize_fair() {
        let rows = vec![
            row(Venue::Binance, 0.5, QuoteStatus::Fresh(100.0)),
            row(Venue::Bybit, 0.25, QuoteStatus::Stale),
            row(Venue::Okx, 0.25, QuoteStatus::NoData),
        ];
        let fair = Some(100.0); // 0.5 / 0.5 renormalized over the fresh venue
        let body = format_body(fair, &rows);
        assert_eq!(
            body,
            "FAIR=100.000000 | binance=100.00 (0.50) bybit=STALE (0.25) okx=-- (0.25) | stale=bybit,okx"
        );
    }

    #[test]
    fn no_fresh_venues_shows_dash() {
        let rows = vec![row(Venue::Binance, 0.5, QuoteStatus::Stale)];
        assert_eq!(
            format_body(None, &rows),
            "FAIR=-- | binance=STALE (0.50) | stale=binance"
        );
    }
}
