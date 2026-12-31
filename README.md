<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/banner-light.svg" />
    <img src="assets/banner-dark.svg" alt="blood-itch — Nasdaq TotalView-ITCH 5.0 binary market-data codec & MoldUDP64 framing" width="100%" />
  </picture>
</div>

<p align="center">
  <strong>Nasdaq TotalView-ITCH 5.0 binary market-data codec &amp; MoldUDP64 framing.</strong>
</p>

<p align="center">
  <a href="https://github.com/anomalyco/blood"><img src="https://img.shields.io/badge/Blood-0.0.28-dc2626?style=flat-square" alt="Blood 0.0.28" /></a>
  <img src="https://img.shields.io/badge/caps-none%20%5B%5D-dc2626?style=flat-square" alt="caps: []" />
  <a href="https://github.com/jackrdye/blood-mutants"><img src="https://img.shields.io/badge/mutants-100.00%25-238636?style=flat-square" alt="Mutation kill rate 100.00%" /></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-1f6feb?style=flat-square" alt="MIT OR Apache-2.0" /></a>
</p>

<p align="center">
  <a href="#install">Quickstart</a> ·
  <a href="#quick-example">Demo</a> ·
  <a href="#verification--performance-scorecard">Scorecard</a> ·
  <a href="https://github.com/blood-finance">Blood Finance Org</a>
</p>

> [!WARNING]
> **Pre-alpha / unaudited.** Built on pre-alpha `anomalyco/blood` (`v0.0.28`). Not audited and not intended for production real-money funds — use synthetic data only.

## Real-Feed Edge Case: Mixed MoldUDP64 Packet (14 Typed + 9 Auxiliary Pass-Through)

Production NASDAQ ITCH 5.0 packets interleave core order-book events with auxiliary regulatory messages (`Y`, `L`, `V`, `W`, `K`, `J`, `h`, `N`, `O`). Instead of aborting the packet or silently skipping unvalidated bytes, `blood-itch` decodes all 14 core types into typed structs and preserves all 9 auxiliary types losslessly as `ItchMessage.Unsupported { msg_type, raw }` with exact spec-length validation (verified in [`itch_tests.blood`](itch_tests.blood)):

| Packet Slot | Message Type | Spec Length | `blood-itch` Behavior |
| :--- | :--- | ---: | :--- |
| `[0]` | `A` Add Order (`AAPL`, `500 @ 185.4250`) | `36 B` | Typed `ItchMessage.AddOrder` (`Price4 = 1_854_250u32`, zero floats) |
| `[1..=9]` | `Y`, `L`, `V`, `W`, `K`, `J`, `h`, `N`, `O` | `12–48 B` | Lossless `ItchMessage.Unsupported { msg_type, raw }`; ±1 byte -> `Error.InvalidLength` |
| `[10]` | `E` Order Executed (`50` shares) | `31 B` | Typed `ItchMessage.OrderExecuted` preserved at exact sequence offset |
| `[11]` | `X` Order Cancel (`25` shares) | `23 B` | Typed `ItchMessage.OrderCancel`; unknown tag (e.g. `'?'`) -> `Error.UnknownMessageType` |

On a 100-message mixed ITCH 5.0 stream (`3,580 B`, Apple M4 Max `-O3`), `blood-itch` decodes in **1,377.0 ns** (~72.6M msgs/sec) — within **1.02x** of owned-`String` Rust (**1,348.6 ns**), **39.4x faster** than Python (**54,238.2 ns**), while **zero-copy `&'a str` Rust is 1.74x faster at 789.2 ns** (see [bench/compare](bench/compare/README.md)). Reproduce with `blood test && ./bench/compare/run.sh`.

> Star `blood-itch` to keep these ITCH 5.0 wire layouts, MoldUDP64 edge cases, and cross-language benchmarks handy.

## Install

```sh
blood pkg add github:blood-finance/blood-itch@v0.1.0 --name blood_itch
```

Or pin directly in `package.blood` with zero ambient capabilities:

```blood
deps: [
    Dep {
        name: "blood_itch"
        source: .Git {
            url: "https://github.com/blood-finance/blood-itch"
            tag: "v0.1.0"
        }
        caps: []
    }
]
```

```sh
blood pkg lock && blood map blood_itch
```

## Quick Example

```blood
namespace example

test "roundtrip ITCH 5.0 AddOrder inside MoldUDP64" {
    let add: blood_itch.ItchMessage = blood_itch.ItchMessage.AddOrder(blood_itch.AddOrder {
        header: blood_itch.ItchHeader {
            stock_locate: 13u16,
            tracking_number: 1u16,
            timestamp_ns: 34_200_000_000_000,
        },
        order_ref: 1_000_001,
        side: blood_itch.Side.Buy,
        shares: 500u32,
        stock: "AAPL",
        price4: 1_854_250u32,
    })

    let wire: Vec<u8> = blood_itch.encode_moldudp64_packet("NSDQ-ITCH5", 42, [add])?
    let pkt: blood_itch.MoldUdp64Packet = blood_itch.parse_moldudp64_packet(wire)?

    assert pkt.session == "NSDQ-ITCH5"
    assert pkt.sequence_number == 42
    assert pkt.messages.len() == 1
    assert blood_itch.format_price4(1_854_250u32) == "185.4250"
}
```

## Verification & Performance Scorecard

Check/lint/test/fuzz verified on Blood `0.0.28` `#43475fb3`; baseline mutants/benchmarks measured on Apple M4 Max (`macos-arm64`, Blood `0.0.26` `#26b18274`; timings vary with CPU model and system load):

| Axis | Verified Status (`Blood 0.0.28 #43475fb3` check/lint/test/fuzz; baseline mutants/benches `0.0.26`, Apple M4 Max) |
| :--- | :--- |
| **Capability Isolation** | `caps: []` · zero production `needs {}` host services · zero floating-point arithmetic |
| **Checks & Sanitizers** | `blood check --all-errors` · `0` lint findings (`{"lexicon": true}`) · **10/10** VM & `-O3` native · `--guard=underflow` · `--asan` |
| **Timed VM Fuzzing** | `blood test --fuzz 5s` — **0 failures** (**2,076** cases, **61** corpus, **1,119** edges) |
| **Mutation Testing** | [`blood-mutants`](https://github.com/jackrdye/blood-mutants) unfiltered: **100.00%** (**60/60** killed, **0** survived, **0** unviable, **0** timeouts) |
| **Native `-O3` Speed** | `decode_itch_100_msgs`: **1,377.0 ns** (~13.8 ns/msg, ~72.6M msgs/sec; **1.02x** of owned-`String` Rust **1,348.6 ns**, **39.4x faster** than Python **54,238.2 ns**; zero-copy `&'a str` Rust is **1.74x faster** at **789.2 ns**) — see [bench/compare](bench/compare/README.md) |

```sh
blood check --all-errors
blood lint
blood test
blood test --release --engine native
blood test --release --guard=underflow
blood test --release --asan
blood test --fuzz 5s
blood bench --samples 15 --min-ms 150
./bench/compare/run.sh
```

| Benchmark | Sampled Median (`-O3`, `--samples 15 --min-ms 150`) | Peak RSS | Notes |
| :--- | ---: | ---: | :--- |
| `blood_itch.bench_decode_itch_100_msgs` | **1,377.0 ns/iter** | 1.8 MiB | 100-message mixed ITCH 5.0 stream (`3,580 B`, ~72.6M msgs/sec, ~2.60 GB/s; zero-copy `&'a str` Rust: **789.2 ns**, owned-`String` Rust: **1,348.6 ns**) |
| `blood_itch.bench_roundtrip_moldudp64_packet` | **3,783.2 ns/iter** | 1.8 MiB | Full 100-message MoldUDP64 encode + decode roundtrip (`3,600 B`; Rust `-O3`: **2,394.2 ns**, Python: **91,228.0 ns**) |

See [bench/compare/README.md](bench/compare/README.md) for the reproducible Rust `-O3` (owned `String` and zero-copy `&'a str`) and Python stdlib comparison harness and methodology caveats.

## Supported NASDAQ TotalView-ITCH 5.0 Messages (`v0.1.0`)

All 14 typed core ITCH 5.0 message types follow exact NASDAQ big-endian byte offsets, 48-bit unsigned nanosecond timestamps (`<= 0xFFFF_FFFF_FFFF`), and 4-decimal fixed-point integer `Price4` (`u32`, scale `10^-4`, zero floats):

| Type | Message | Wire Size | Key Fields |
| :---: | :--- | ---: | :--- |
| `S` | System Event | `12 B` | `event_code` (`O`/`S`/`Q`/`M`/`E`/`C`) |
| `R` | Stock Directory | `39 B` | `stock` (8B), `market_category`, `financial_status`, `round_lot_size`, `issue_subtype` (2B), `etp_leverage_factor`, flags |
| `H` | Stock Trading Action | `25 B` | `stock`, `trading_state` (`H`/`P`/`Q`/`T`), `reserved`, `reason` (4B) |
| `A` | Add Order (No MPID) | `36 B` | `order_ref`, `side` (`B`/`S`), `shares`, `stock`, `price4` |
| `F` | Add Order (MPID) | `40 B` | `A` + `attribution` (4B MPID) |
| `E` | Order Executed | `31 B` | `order_ref`, `executed_shares`, `match_number` |
| `C` | Order Executed With Price | `36 B` | `E` + `printable` (`Y`/`N`), `execution_price4` |
| `X` | Order Cancel | `23 B` | `order_ref`, `canceled_shares` |
| `D` | Order Delete | `19 B` | `order_ref` |
| `U` | Order Replace | `35 B` | `orig_order_ref`, `new_order_ref`, `shares`, `price4` |
| `P` | Non-Cross Trade | `44 B` | `order_ref`, `side`, `shares`, `stock`, `price4`, `match_number` |
| `Q` | Cross Trade | `40 B` | `shares: u64`, `stock`, `cross_price4`, `match_number`, `cross_type` (`O`/`C`/`H`/`I`) |
| `B` | Broken Trade | `19 B` | `match_number` |
| `I` | Net Order Imbalance (NOII) | `50 B` | `paired_shares`, `imbalance_shares`, `imbalance_direction` (`B`/`S`/`N`/`O`/`P`), `stock`, `far`/`near`/`ref` `price4`, `cross_type` (`O`/`C`/`H`/`A`), `price_variation_indicator` |

### Length-Validated Auxiliary ITCH 5.0 Messages (`ItchMessage.Unsupported`)

All 9 remaining NASDAQ TotalView-ITCH 5.0 auxiliary message types decode losslessly into `ItchMessage.Unsupported { msg_type: u8, raw: Vec<u8> }` with exact wire-length enforcement (rejecting wrong lengths with `Error.InvalidLength` and truly unknown message types with `Error.UnknownMessageType`), allowing real historical ITCH 5.0 feeds and MoldUDP64 packets to parse and roundtrip without dropping co-located order-book messages:

| Type | Auxiliary Message | Wire Size |
| :---: | :--- | ---: |
| `Y` | Reg SHO Short Sale Price Test Restricted Indicator | `20 B` |
| `L` | Market Participant Position | `26 B` |
| `V` | MWCB Decline Level | `35 B` |
| `W` | MWCB Status | `12 B` |
| `K` | IPO Quoting Period Update | `28 B` |
| `J` | LULD Auction Collar | `35 B` |
| `h` | Operational Halt | `21 B` |
| `N` | Retail Interest Message (RPII) | `20 B` |
| `O` | Direct Listing with Capital Raise Price Discovery | `48 B` |

### Framing & Fail-Closed Validation

- **MoldUDP64 (`frame.blood`):** `parse_moldudp64_packet`, `encode_moldudp64_packet`, `encode_moldudp64_end_of_session`, and `encode_moldudp64` handle 10-byte ASCII sessions, 64-bit big-endian sequence numbers, heartbeats (`message_count == 0`), End-of-Session (`0xFFFF`), and bounded data packets (`MAX_MESSAGES_PER_PACKET = 4096`), rejecting truncated headers, zero-length blocks, length mismatches, and trailing garbage.
- **Length-Prefixed ITCH Stream (`frame.blood`):** `parse_itch_stream`, `parse_itch_stream_bounded`, and `encode_itch_stream` handle historical 2-byte big-endian length-prefixed NASDAQ ITCH 5.0 binary feed files.
- **Strict Bidirectional Validation:** Both parse and encode enforce exact spec byte lengths across all 23 ITCH 5.0 message types (14 typed + 9 auxiliary), reject truly unknown message types, validate 48-bit timestamp bounds (`<= 0xFFFF_FFFF_FFFF`, rejecting `>= 2^48` with `Error.TimestampOverflow`), enforce message-specific `CrossType` rules (`Q`: `O`/`C`/`H`/`I`, `I`: `O`/`C`/`H`/`A`), validate all enum discriminator bytes, and enforce printable ASCII (`0x20..=0x7E`) with zero silent truncation on fixed-width fields (`stock`, `attribution`, `reason`, `issue_subtype`, `session`).

## Contributing & Security

See [AGENTS.md](AGENTS.md) (for coding agents & fast repo orientation), [CONTRIBUTING.md](CONTRIBUTING.md), and [SECURITY.md](SECURITY.md).

## License

Dual-licensed under **`MIT OR Apache-2.0`** ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)).
