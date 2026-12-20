# sol-fair-price

Weighted **Fair Price** monitor for CEX order books, built as a single Rust
CLI. It connects to several exchanges' **public WebSocket market feeds** (no
API keys, no auth), tracks each venue's best bid/ask, computes the mid price
and prints a running weighted average to the console.

> **This is a monitoring tool, not a trading bot.** It places no orders,
> signs nothing and only reads public market data.

## Build & run

```sh
git clone <this-repo> sol-fair-price
cd sol-fair-price
cargo build --release
./target/release/sol-fair-price
```

A default run uses symbol `SOLUSDT`, weights `binance:0.5, bybit:0.25,
okx:0.25`, one line every 250 ms. If a `config.toml` sits next to the
binary (or you pass `--config`), it fills in whatever the CLI does not
override.

More examples:

```sh
./target/release/sol-fair-price --symbol BTCUSDT
./target/release/sol-fair-price --symbol ETHUSDT --weights binance:0.6,okx:0.4
./target/release/sol-fair-price --print-interval-ms 100 --stale-after-ms 2000 --verbose
./target/release/sol-fair-price --weights binance:0.5,bybit:0.25,okx:0.25,gate:0.0,bingx:0.0
```

## Output

One line every `print_interval_ms`, flushed to stdout immediately:

```
HH:MM:SS.mmm FAIR=150.123456 | binance=150.10 (0.50) bybit=150.12 (0.25) okx=150.15 (0.25) | stale=none
14:03:07.123 FAIR=150.120250 | binance=150.10 (0.50) bybit=STALE (0.25) okx=150.15 (0.25) | stale=bybit
```

- A stale venue renders as `venue=STALE (weight)` and is dropped from the
  average; the remaining weights are renormalized.
- A venue with no quote yet renders `venue=-- (weight)`.
- If **no** venue is fresh, the line shows `FAIR=--`.
- `--verbose` logs every inbound frame to stderr; stdout stays machine-parseable.

## Flags

| Flag | Default | Meaning |
| ---- | ------- | ------- |
| `--symbol` | `SOLUSDT` | a `<BASE>USDT` pair, e.g. `SOLUSDT`, `BTCUSDT`, `ETHUSDT` |
| `--weights` | config / `binance:0.5,bybit:0.25,okx:0.25` | comma-separated `venue:weight`; weight `0` disables |
| `--config` | `config.toml` if present | TOML config path |
| `--print-interval-ms` | `250` | console throttle |
| `--stale-after-ms` | `3000` | staleness threshold per venue |
| `--verbose` | off | per-message logs on stderr |

Precedence: CLI > config file > built-in defaults. `--weights` replaces the
config venue table entirely. Ctrl-C exits cleanly.

## Config example (`config.toml`)

```toml
symbol = "SOLUSDT"
print_interval_ms = 250
stale_after_ms = 3000

[venues]
binance = 0.5
bybit = 0.25
okx = 0.25
gate = 0.0
bingx = 0.0
```

Weights of `0` — or venues missing from the table — are disabled.

## Supported venues

| Venue | WebSocket URL | Subscription | Mid source | Ping |
| ----- | ------------- | ------------ | ---------- | ---- |
| binance | `wss://stream.binance.com:9443/ws/<lower>@bookTicker` | (in the URL) | `b`, `a` | protocol-level, 30 s |
| bybit | `wss://stream.bybit.com/v5/public/spot` | `{"op":"subscribe","args":["orderbook.1.<SYM>"]}` | `data.b[0][0]`, `data.a[0][0]` | `{"op":"ping"}` every 20 s |
| okx | `wss://ws.okx.com:443/ws/v5/public` | `{"op":"subscribe","args":[{"channel":"bbo-tbt","instId":"<BASE>-USDT"}]}` | `data[0].bidPx`, `data[0].askPx` | text `ping` every 25 s |
| gate | `wss://api.gateio.ws/ws/v4/` | `{"channel":"spot.book_ticker","event":"subscribe","payload":["<BASE>_USDT"]}` | `result.b`, `result.a` | `{"channel":"spot.ping"}` every 15 s |
| bingx | `wss://open-api-ws.bingx.com/market` | `{"reqType":"sub","dataType":"<SYM>@depth20"}` (gzip frames) | first entry of `bids`/`asks` | text `Ping` every 20 s |

Symbols are normalized per venue: `SOLUSDT` becomes `solusdt@bookTicker`
(binance), `SOLUSDT` (bybit topic), `SOL-USDT` (okx instId), `SOL_USDT`
(gate pair), `SOLUSDT@depth20` (bingx dataType).

## Formula and staleness renormalization

Each venue contributes its mid price `mid_i = (bid_i + ask_i) / 2` and a
weight `w_i`. The Fair Price is the weighted average over **fresh** venues
only (quote age <= `stale_after_ms`):

```
fair = sum(w_i * mid_i) / sum(w_i)    over fresh venues
```

When a venue goes stale it disappears from **both** sums, which implicitly
renormalizes the remaining weights. With `binance:0.5, bybit:0.25, okx:0.25`
and OKX stale:

```
fair = (0.5 * binance_mid + 0.25 * bybit_mid) / (0.5 + 0.25)
```

If no venue is fresh the tool prints `FAIR=--` (the aggregation returns
`None`); it never falls back to a stale price. The renormalization logic is
unit-tested in `src/aggregator.rs`.

## Reliability model

- Every venue runs in its own `tokio` task with a reconnect loop (2 s
  backoff) and the heartbeat from the table above; a 60 s idle watchdog
  recycles connections that stall without closing.
- A failing venue logs one warning per outage and keeps going; the
  aggregator excludes it automatically once it goes stale.
- Ctrl-C flips a shutdown flag; every task unwinds and the process exits 0.

## Dependencies

`tokio`, `tokio-tungstenite` (rustls), `futures-util`, `serde`,
`serde_json`, `toml`, `flate2` (BingX gzip), `clap`, `chrono`.
No `unsafe`, no gRPC, no Solana crates — plain WebSocket + JSON.

## Tests

```sh
cargo test
```

covers the renormalization math, symbol normalization, config precedence,
per-venue frame parsers (including a BingX gzip round-trip) and the console
line format.

## Repo layout

```
sol-fair-price/
├── Cargo.toml
├── README.md
├── config.toml
├── .gitignore
└── src/
    ├── main.rs          # wiring: spawn venues + printer, Ctrl-C shutdown
    ├── cli.rs           # clap flags
    ├── config.rs        # CLI > config.toml > defaults resolution
    ├── types.rs         # Venue registry + per-venue symbol normalization
    ├── aggregator.rs    # RwLock<HashMap<Venue, VenueQuote>> + fair price math
    ├── printer.rs       # console line rendering
    └── venues/
        ├── mod.rs       # VenueFeed trait, reconnect runner, idle watchdog
        ├── binance.rs
        ├── bybit.rs
        ├── okx.rs
        ├── gate.rs
        └── bingx.rs
```

## Disclaimer

Monitoring tool only. No trading, no orders, no API keys. Feed reliability
and prices belong to the exchanges; this repo makes no guarantee of fitness
for trading purposes.
