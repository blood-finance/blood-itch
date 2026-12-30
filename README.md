# `blood-itch`

> **Experimental / Pre-Alpha — Unaudited:** Built on pre-alpha `anomalyco/blood` (`v0.0.26`). Implements a strict **NASDAQ TotalView-ITCH 5.0** big-endian binary parser, canonical encoder, and **MoldUDP64** / 2-byte length-prefixed stream framer covering all 14 typed core order-book, trade, directory, and auction-imbalance message types plus lossless length-validated passthrough (`ItchMessage.Unsupported`) for all 9 auxiliary ITCH 5.0 message types. Not audited for production market-data ingestion or trading systems.

**`blood-itch`** is a zero-capability (`caps: []`), zero-float NASDAQ TotalView-ITCH 5.0 wire codec and MoldUDP64 packet framer written in [Blood](https://github.com/anomalyco/blood).

## Verification & Performance Scorecard

| Axis | Verified Status (`Blood 0.0.26 #26b18274`, Apple M4 Max) |
| :--- | :--- |
| **Capability Isolation** | `caps: []` · zero production `needs {}` host services · zero floating-point arithmetic |
| **Checks & Sanitizers** | `blood check --all-errors` · `0` lint findings (`{"lexicon": true}`) · **10/10** VM & `-O3` native · `--guard=underflow` · `--asan` |
| **Timed VM Fuzzing** | `blood test --fuzz 5s` — **0 failures** (**2,076** cases, **61** corpus, **1,119** edges) |
| **Mutation Testing** | [`blood-mutants`](https://github.com/jackrdye/blood-mutants) unfiltered: **100.00%** (**60/60** killed, **0** survived, **0** unviable, **0** timeouts) |
| **Native `-O3` Speed** | `decode_itch_100_msgs`: **1,377.0 ns** (~13.8 ns/msg, ~72.6M msgs/sec; **1.02x** of owned-`String` Rust, **39.4x faster** than Python; zero-copy `&str` Rust is 1.74x faster) — see [bench/compare](bench/compare/README.md) |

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

## Install

```sh
blood pkg add github:blood-finance/blood-itch@v0.1.0 --name blood_itch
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

## Verification & Benchmarks

Verified on Apple M4 Max (`macos-arm64`, Blood `0.0.26` `#26b18274`; timings vary with CPU model and system load):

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
| `blood_itch.bench_decode_itch_100_msgs` | **1,377.0 ns/iter** | 1.8 MiB | 100-message mixed ITCH 5.0 stream (`3,580 B`, ~72.6M msgs/sec, ~2.60 GB/s) |
| `blood_itch.bench_roundtrip_moldudp64_packet` | **3,783.2 ns/iter** | 1.8 MiB | Full 100-message MoldUDP64 encode + decode roundtrip (`3,600 B`) |

See [bench/compare/README.md](bench/compare/README.md) for the reproducible Rust `-O3` (owned `String` and zero-copy `&'a str`) and Python stdlib comparison harness and methodology caveats.

## Contributing & Security

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md).

## License

Dual-licensed under **`MIT OR Apache-2.0`** ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)).
