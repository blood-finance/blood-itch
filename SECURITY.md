# Security Policy (`blood-itch`)

> **Pre-Alpha / Unaudited:** Built on pre-alpha `anomalyco/blood` (`v0.0.28`). Do not deploy in production market-data ingestion or trading systems without an independent security and protocol audit.

## Security Scope

High-priority issues for `blood-itch` include:
- Framing desynchronization in MoldUDP64 packets or 2-byte length-prefixed ITCH 5.0 streams (truncated headers, length mismatches, trailing-byte acceptance, or unbounded packet counts)
- Silent truncation of fixed-width ASCII fields (`stock`, `attribution`, `reason`, `issue_subtype`, `session`) or 48-bit nanosecond timestamps (`>= 2^48`)
- Control-byte or non-ASCII byte acceptance inside printable ASCII fields or invalid enum discriminator acceptance
- Decoder traps, panics, out-of-bounds reads, or integer overflows/underflows on arbitrary untrusted wire bytes

## Private Disclosure

Do **not** file public issues for security bugs. Report privately via **GitHub Security Advisories** ("Security" -> "Report a vulnerability") with a minimal reproducer.
