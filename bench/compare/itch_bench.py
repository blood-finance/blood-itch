#!/usr/bin/env python3
"""Idiomatic Python stdlib baseline matching blood_itch 100-message ITCH 5.0 & MoldUDP64 benchmarks."""

import statistics
import struct
import time

EXPECTED_STREAM_BYTES = 3_580
EXPECTED_PACKET_BYTES = 3_600
EXPECTED_CHECKSUM = 684_000_641_170_170
MAX_TIMESTAMP_NS = 0xFFFF_FFFF_FFFF
MAX_MESSAGES_PER_PACKET = 4096

U16_BE = struct.Struct(">H")
HDR_BE = struct.Struct(">HH")
ADD_BE = struct.Struct(">QcI8sI")
EXEC_BE = struct.Struct(">QIQ")
CXL_BE = struct.Struct(">QI")
REP_BE = struct.Struct(">QQII")
TRD_BE = struct.Struct(">QcI8sIQ")
MOLD_HDR = struct.Struct(">10sQH")


def read_u48_be(buf: bytes, off: int) -> int:
    return int.from_bytes(buf[off : off + 6], "big")


def decode_fixed_ascii(raw: bytes) -> str:
    for b in raw:
        if b < 0x20 or b > 0x7E:
            raise ValueError("invalid ascii")
    return raw.rstrip(b" ").decode("ascii")


def encode_fixed_ascii(s: str, width: int) -> bytes:
    b = s.encode("ascii")
    if len(b) > width:
        raise ValueError("field too long")
    for ch in b:
        if ch < 0x20 or ch > 0x7E:
            raise ValueError("invalid ascii")
    return b.ljust(width, b" ")


def parse_message(buf: bytes) -> tuple:
    if not buf:
        raise ValueError("empty")
    t = buf[0]
    locate, tracking = HDR_BE.unpack_from(buf, 1)
    ts = read_u48_be(buf, 5)
    if t == 65:  # 'A'
        if len(buf) != 36:
            raise ValueError("bad len")
        oid, side, shares, stock_b, px = ADD_BE.unpack_from(buf, 11)
        if side not in (b"B", b"S"):
            raise ValueError("bad side")
        return ("A", locate, tracking, ts, oid, side, shares, decode_fixed_ascii(stock_b), px)
    if t == 69:  # 'E'
        if len(buf) != 31:
            raise ValueError("bad len")
        oid, exec_sh, match_no = EXEC_BE.unpack_from(buf, 11)
        return ("E", locate, tracking, ts, oid, exec_sh, match_no)
    if t == 88:  # 'X'
        if len(buf) != 23:
            raise ValueError("bad len")
        oid, cxl_sh = CXL_BE.unpack_from(buf, 11)
        return ("X", locate, tracking, ts, oid, cxl_sh)
    if t == 85:  # 'U'
        if len(buf) != 35:
            raise ValueError("bad len")
        orig_id, new_id, shares, px = REP_BE.unpack_from(buf, 11)
        return ("U", locate, tracking, ts, orig_id, new_id, shares, px)
    if t == 80:  # 'P'
        if len(buf) != 44:
            raise ValueError("bad len")
        oid, side, shares, stock_b, px, match_no = TRD_BE.unpack_from(buf, 11)
        if side not in (b"B", b"S"):
            raise ValueError("bad side")
        return ("P", locate, tracking, ts, oid, side, shares, decode_fixed_ascii(stock_b), px, match_no)
    raise ValueError("unknown type")


def encode_message(msg: tuple) -> bytes:
    tag = msg[0]
    ts = msg[3]
    if ts > MAX_TIMESTAMP_NS:
        raise ValueError("ts overflow")
    hdr = tag.encode("ascii") + HDR_BE.pack(msg[1], msg[2]) + ts.to_bytes(6, "big")
    if tag == "A":
        return hdr + ADD_BE.pack(msg[4], msg[5], msg[6], encode_fixed_ascii(msg[7], 8), msg[8])
    if tag == "E":
        return hdr + EXEC_BE.pack(msg[4], msg[5], msg[6])
    if tag == "X":
        return hdr + CXL_BE.pack(msg[4], msg[5])
    if tag == "U":
        return hdr + REP_BE.pack(msg[4], msg[5], msg[6], msg[7])
    if tag == "P":
        return hdr + TRD_BE.pack(msg[4], msg[5], msg[6], encode_fixed_ascii(msg[7], 8), msg[8], msg[9])
    raise ValueError("unknown tag")


def parse_itch_stream(buf: bytes) -> list:
    out = []
    pos = 0
    n = len(buf)
    while pos < n:
        if n - pos < 2:
            raise ValueError("trunc len")
        (mlen,) = U16_BE.unpack_from(buf, pos)
        pos += 2
        if mlen == 0 or n - pos < mlen:
            raise ValueError("bad frame")
        out.append(parse_message(buf[pos : pos + mlen]))
        pos += mlen
    return out


def encode_moldudp64_packet(session: str, seq: int, msgs: list) -> bytes:
    if len(msgs) > MAX_MESSAGES_PER_PACKET:
        raise ValueError("too many")
    parts = [MOLD_HDR.pack(encode_fixed_ascii(session, 10), seq, len(msgs))]
    for m in msgs:
        b = encode_message(m)
        parts.append(U16_BE.pack(len(b)))
        parts.append(b)
    return b"".join(parts)


def parse_moldudp64_packet(buf: bytes) -> tuple:
    if len(buf) < 20:
        raise ValueError("short hdr")
    sess_b, seq, count = MOLD_HDR.unpack_from(buf, 0)
    session = decode_fixed_ascii(sess_b)
    if count > MAX_MESSAGES_PER_PACKET:
        raise ValueError("too many")
    pos = 20
    n = len(buf)
    msgs = []
    for _ in range(count):
        if n - pos < 2:
            raise ValueError("short len")
        (mlen,) = U16_BE.unpack_from(buf, pos)
        pos += 2
        if mlen == 0 or n - pos < mlen:
            raise ValueError("bad frame")
        msgs.append(parse_message(buf[pos : pos + mlen]))
        pos += mlen
    if pos != n:
        raise ValueError("trailing")
    return (session, seq, msgs)


def build_100_msgs() -> list:
    stocks = ("AAPL", "MSFT", "NVDA", "AMZN")
    msgs = []
    for k in range(20):
        locate = (k % 4) + 1
        stock = stocks[k % 4]
        ts_base = 34_200_000_000_000 + k * 1_000_000
        oid = 1_000_000 + k * 10
        px = 1_850_000 + k * 250
        add_side = b"B" if k % 2 == 0 else b"S"
        trade_side = b"S" if k % 2 == 0 else b"B"
        msgs.append(("A", locate, 1, ts_base, oid, add_side, 100 + k * 10, stock, px))
        msgs.append(("E", locate, 2, ts_base + 100, oid, 50, 5_000_000 + k))
        msgs.append(("X", locate, 3, ts_base + 200, oid, 25))
        msgs.append(("U", locate, 4, ts_base + 300, oid, oid + 1, 200 + k * 5, px + 100))
        msgs.append(("P", locate, 5, ts_base + 400, oid + 1, trade_side, 75, stock, px + 100, 6_000_000 + k))
    return msgs


def checksum_messages(msgs: list) -> int:
    acc = 0
    for m in msgs:
        t = m[0]
        if t == "A":
            acc += m[4] + m[6] + m[8] + m[3]
        elif t == "E":
            acc += m[4] + m[5] + m[6]
        elif t == "X":
            acc += m[4] + m[5]
        elif t == "U":
            acc += m[4] + m[5] + m[6] + m[7]
        elif t == "P":
            acc += m[4] + m[6] + m[8] + m[9]
    return acc & 0xFFFF_FFFF_FFFF_FFFF


def run_bench(name: str, iters: int, samples: int, fn) -> None:
    for _ in range(50):
        fn()
    vals = []
    for _ in range(samples):
        t0 = time.perf_counter_ns()
        for _ in range(iters):
            fn()
        vals.append((time.perf_counter_ns() - t0) / iters)
    vals.sort()
    med = statistics.median(vals)
    p95 = vals[int(samples * 0.95)]
    print(f"{name:<48} median={med:8.1f} ns/iter  p95={p95:8.1f} ns/iter")


if __name__ == "__main__":
    msgs = build_100_msgs()
    stream = b"".join(U16_BE.pack(len(b)) + b for b in (encode_message(m) for m in msgs))
    assert len(stream) == EXPECTED_STREAM_BYTES
    decoded = parse_itch_stream(stream)
    cs = checksum_messages(decoded)
    assert cs == EXPECTED_CHECKSUM

    pkt = encode_moldudp64_packet("NSDQ-ITCH5", 100_001, msgs)
    assert len(pkt) == EXPECTED_PACKET_BYTES
    _, seq, pkt_msgs = parse_moldudp64_packet(pkt)
    assert seq == 100_001 and checksum_messages(pkt_msgs) == EXPECTED_CHECKSUM

    print(f"checksum={cs} stream_bytes={len(stream)} packet_bytes={len(pkt)}")

    run_bench("python_decode_itch_100_msgs", 2_000, 15, lambda: checksum_messages(parse_itch_stream(stream)))
    run_bench(
        "python_roundtrip_moldudp64_packet",
        1_000,
        15,
        lambda: checksum_messages(parse_moldudp64_packet(encode_moldudp64_packet("NSDQ-ITCH5", 100_001, msgs))[2]),
    )
