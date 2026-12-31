# `blood-itch` — Agent & Contributor Guide

Pure `caps: []` Nasdaq TotalView-ITCH 5.0 binary market-data codec with `MoldUDP64` and length-prefixed stream framing (`v0.1.0`, verified on Blood `0.0.28`).

## 1. Fast Orientation
```sh
blood map .                        # Public codec & message types
blood show blood_itch.ItchMessage  # All ITCH 5.0 message variants
```

## 2. File Map
- `types.blood` — `Error`, ITCH enums (`EventCode`, `TradingState`, `Side`, `CrossType`, `ImbalanceDirection`), `ItchHeader`, typed message structs, and `ItchMessage`.
- `codec.blood` — Strict big-endian binary decoders and encoders enforcing exact ITCH 5.0 byte lengths, 48-bit timestamps, and printable ASCII fixed fields.
- `frame.blood` — `MoldUDP64` packet framing and 2-byte length-prefixed ITCH stream parsers/encoders (`parse_itch_stream_bounded`).
- `itch_tests.blood`, `bench_tests.blood` — Roundtrip, hostile-frame, fuzz, and benchmark suites.

## 3. Hard Invariants
- **Strict `caps: []` & zero floats:** Prices stay scaled integers (4-decimal / 8-decimal fixed-point per ITCH 5.0 spec).
- **Exact byte fidelity & fail-closed decoding:** Enforce exact message byte lengths, 48-bit timestamp bounds (`<= 0xFFFF_FFFF_FFFF`), printable ASCII (`0x20..=0x7E`), valid enum discriminator bytes, and `encode(decode(bytes)) == bytes`.
- **Keep `bench_*` in `bench_tests.blood`** and `blood lint` at `0` findings (`{"lexicon": true}`).

## 4. Mandatory Verification Gate
```sh
blood check --all-errors && blood lint
blood test && blood test --release --engine native
blood test --release --guard=underflow && blood test --release --asan
blood test --fuzz 5s
blood-mutants --repo . --diff origin/main --fail-under 90
```
