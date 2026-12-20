//! Fair Price aggregation: the latest mid per venue, plus the pure
//! staleness-renormalizing weighted average.

use crate::types::Venue;
use std::collections::HashMap;
use std::sync::RwLock;
use std::time::Instant;

/// A venue's most recent quote.
#[derive(Debug, Clone, Copy)]
pub struct VenueQuote {
    /// Mid price `(bid + ask) / 2`.
    pub mid: f64,
    /// When the quote was received.
    pub at: Instant,
}

/// Shared state: latest quote per venue, written by venue tasks and read by
/// the printer task.
pub struct Aggregator {
    quotes: RwLock<HashMap<Venue, VenueQuote>>,
}

impl Aggregator {
    pub fn new() -> Self {
        Aggregator {
            quotes: RwLock::new(HashMap::new()),
        }
    }

    /// Record a fresh mid price for a venue.
    pub fn update(&self, venue: Venue, mid: f64) {
        if !mid.is_finite() {
            return;
        }
        let mut guard = self.quotes.write().expect("aggregator lock poisoned");
        guard.insert(venue, VenueQuote { mid, at: Instant::now() });
    }

    /// Clone of the current quotes.
    pub fn snapshot(&self) -> HashMap<Venue, VenueQuote> {
        self.quotes
            .read()
            .expect("aggregator lock poisoned")
            .clone()
    }
}

/// Pure input to [`fair_price`]: a weight, a mid and the quote's age.
#[derive(Debug, Clone, Copy)]
pub struct WeightedQuote {
    pub weight: f64,
    pub mid: f64,
    pub age_ms: u64,
}

/// Weighted Fair Price over fresh venues only:
///
/// ```text
/// fair = sum(w_i * mid_i) / sum(w_i)   for venues with age_ms <= stale_after_ms and w_i > 0
/// ```
///
/// When a venue goes stale its weight drops out of both sums, which
/// renormalizes the remaining weights. Returns `None` if no venue is fresh
/// (or every fresh weight is zero) — the price is never guessed from stale
/// data.
pub fn fair_price(items: &[WeightedQuote], stale_after_ms: u64) -> Option<f64> {
    let mut weight_sum = 0.0_f64;
    let mut weighted_mid_sum = 0.0_f64;
    for item in items {
        if item.weight > 0.0 && item.mid.is_finite() && item.age_ms <= stale_after_ms {
            weight_sum += item.weight;
            weighted_mid_sum += item.weight * item.mid;
        }
    }
    if weight_sum > 0.0 {
        Some(weighted_mid_sum / weight_sum)
    } else {
        None
    }
}

/// Per-venue display status for the console line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuoteStatus {
    /// Fresh quote carrying this mid.
    Fresh(f64),
    /// Enabled, but nothing received yet.
    NoData,
    /// Last quote is older than the stale threshold.
    Stale,
}

/// One rendered venue column of the console line.
#[derive(Debug, Clone, Copy)]
pub struct VenueRow {
    pub venue: Venue,
    pub weight: f64,
    pub status: QuoteStatus,
}

/// Evaluate every enabled venue against the current quotes.
///
/// Returns the Fair Price (`None` when nothing is fresh) and one row per
/// enabled venue, in input order.
pub fn evaluate(
    active: &[(Venue, f64)],
    quotes: &HashMap<Venue, VenueQuote>,
    stale_after_ms: u64,
) -> (Option<f64>, Vec<VenueRow>) {
    let now = Instant::now();
    let mut fresh: Vec<WeightedQuote> = Vec::new();
    let mut rows = Vec::with_capacity(active.len());
    for &(venue, weight) in active {
        let status = match quotes.get(&venue) {
            None => QuoteStatus::NoData,
            Some(q) => {
                let age_ms = now.duration_since(q.at).as_millis() as u64;
                if age_ms <= stale_after_ms {
                    QuoteStatus::Fresh(q.mid)
                } else {
                    QuoteStatus::Stale
                }
            }
        };
        if let QuoteStatus::Fresh(mid) = status {
            fresh.push(WeightedQuote { weight, mid, age_ms: 0 });
        }
        rows.push(VenueRow { venue, weight, status });
    }
    (fair_price(&fresh, stale_after_ms), rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wq(weight: f64, mid: f64, age_ms: u64) -> WeightedQuote {
        WeightedQuote { weight, mid, age_ms }
    }

    #[test]
    fn renormalizes_when_a_venue_is_stale() {
        // 0.5 @ 100 fresh, 0.25 @ 110 fresh, 0.25 @ 105 stale.
        let items = [wq(0.5, 100.0, 0), wq(0.25, 110.0, 0), wq(0.25, 105.0, 5_000)];
        let fair = fair_price(&items, 3_000).unwrap();
        let expected = (100.0 * 0.5 + 110.0 * 0.25) / (0.5 + 0.25);
        assert!((fair - expected).abs() < 1e-12, "fair={fair} expected={expected}");
    }

    #[test]
    fn all_stale_returns_none() {
        let items = [wq(0.5, 100.0, 4_000), wq(0.25, 110.0, 9_000)];
        assert!(fair_price(&items, 3_000).is_none());
    }

    #[test]
    fn no_venues_returns_none() {
        assert!(fair_price(&[], 3_000).is_none());
    }

    #[test]
    fn exact_weighted_average_when_all_fresh() {
        let items = [wq(0.5, 100.0, 0), wq(0.25, 110.0, 1_000), wq(0.25, 90.0, 2_999)];
        let fair = fair_price(&items, 3_000).unwrap();
        let expected = 100.0 * 0.5 + 110.0 * 0.25 + 90.0 * 0.25;
        assert!((fair - expected).abs() < 1e-12);
    }

    #[test]
    fn zero_weight_venues_are_excluded() {
        let items = [wq(0.0, 999.0, 0), wq(0.5, 100.0, 0), wq(0.5, 200.0, 0)];
        let fair = fair_price(&items, 3_000).unwrap();
        assert!((fair - 150.0).abs() < 1e-12);
    }

    #[test]
    fn all_weights_zero_returns_none() {
        assert!(fair_price(&[wq(0.0, 100.0, 0)], 3_000).is_none());
    }

    #[test]
    fn age_equal_to_threshold_is_still_fresh() {
        let items = [wq(1.0, 42.0, 3_000)];
        assert_eq!(fair_price(&items, 3_000), Some(42.0));
    }

    #[test]
    fn nonfinite_mids_are_excluded() {
        let items = [wq(1.0, f64::NAN, 0), wq(1.0, 50.0, 0)];
        assert_eq!(fair_price(&items, 3_000), Some(50.0));
    }

    #[test]
    fn evaluate_reports_fresh_nodata_and_fair() {
        let agg = Aggregator::new();
        agg.update(Venue::Binance, 100.0);
        let (fair, rows) = evaluate(
            &[(Venue::Binance, 0.5), (Venue::Bybit, 0.5)],
            &agg.snapshot(),
            u64::MAX,
        );
        assert!((fair.unwrap() - 100.0).abs() < 1e-12);
        assert_eq!(rows[0].status, QuoteStatus::Fresh(100.0));
        assert_eq!(rows[1].status, QuoteStatus::NoData);
    }
}
