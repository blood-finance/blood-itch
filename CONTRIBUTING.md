# Contributing to `blood-itch`

`blood-itch` is a zero-capability (`caps: []`) NASDAQ TotalView-ITCH 5.0 big-endian binary market-data parser, canonical encoder, and MoldUDP64 / length-prefixed stream framer written in Blood.

## Non-Negotiable Invariants

- **`caps: []` stays empty:** Pure binary parser/encoder with zero `.Net`, `.Fs`, `.Clock`, or `.Process` host capabilities and zero production `needs {}` services.
- **Zero floating-point arithmetic:** All prices use exact 4-decimal fixed-point integer `Price4` (`u32`, scale `10^-4`).
- **Strict fail-closed wire parsing & encoding:** Enforce exact spec byte lengths for all 14 supported ITCH 5.0 message types, reject unknown message types, enforce 48-bit nanosecond timestamps (`<= 0xFFFF_FFFF_FFFF`), validate all enum discriminator bytes and printable ASCII fixed-width fields with zero silent truncation, and reject truncated or trailing-garbage MoldUDP64 packets and length-prefixed streams. Never trap on arbitrary or truncated bytes.
- **Keep benchmarks in `bench_tests.blood`:** So downstream `caps: []` consumers pass `blood check`.

## Local Verification

```sh
blood check --all-errors
blood lint
blood test
blood test --release --engine native
blood test --release --guard=underflow
blood test --release --asan
blood test --fuzz 5s
blood bench --samples 10 --min-ms 150
blood-mutants --repo . --workers 4 --fail-under 85
```

Contributions are dual-licensed under **`MIT OR Apache-2.0`**.
