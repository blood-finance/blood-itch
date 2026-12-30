use std::hint::black_box;
use std::time::Instant;

const EXPECTED_STREAM_BYTES: usize = 3_580;
const EXPECTED_PACKET_BYTES: usize = 3_600;
const EXPECTED_CHECKSUM: u64 = 684_000_641_170_170;
const MAX_TIMESTAMP_NS: u64 = 0xFFFF_FFFF_FFFF;
const MAX_MESSAGES_PER_PACKET: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Buy,
    Sell,
}

impl Side {
    #[inline]
    fn from_byte(b: u8) -> Result<Self, &'static str> {
        match b {
            b'B' => Ok(Side::Buy),
            b'S' => Ok(Side::Sell),
            _ => Err("invalid side"),
        }
    }

    #[inline]
    fn to_byte(self) -> u8 {
        match self {
            Side::Buy => b'B',
            Side::Sell => b'S',
        }
    }
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
struct ItchHeader {
    stock_locate: u16,
    tracking_number: u16,
    timestamp_ns: u64,
}

// =============================================================================
// 1. Owned String Representation (apples-to-apples owned struct vs Blood str)
// =============================================================================

#[allow(dead_code)]
enum ItchMsgOwned {
    AddOrder {
        header: ItchHeader,
        order_ref: u64,
        side: Side,
        shares: u32,
        stock: String,
        price4: u32,
    },
    OrderExecuted {
        header: ItchHeader,
        order_ref: u64,
        executed_shares: u32,
        match_number: u64,
    },
    OrderCancel {
        header: ItchHeader,
        order_ref: u64,
        canceled_shares: u32,
    },
    OrderReplace {
        header: ItchHeader,
        orig_order_ref: u64,
        new_order_ref: u64,
        shares: u32,
        price4: u32,
    },
    TradeNonCross {
        header: ItchHeader,
        order_ref: u64,
        side: Side,
        shares: u32,
        stock: String,
        price4: u32,
        match_number: u64,
    },
}

// =============================================================================
// 2. Borrowed &'a str Representation (zero-copy Rust reference)
// =============================================================================

#[allow(dead_code)]
enum ItchMsgBorrowed<'a> {
    AddOrder {
        header: ItchHeader,
        order_ref: u64,
        side: Side,
        shares: u32,
        stock: &'a str,
        price4: u32,
    },
    OrderExecuted {
        header: ItchHeader,
        order_ref: u64,
        executed_shares: u32,
        match_number: u64,
    },
    OrderCancel {
        header: ItchHeader,
        order_ref: u64,
        canceled_shares: u32,
    },
    OrderReplace {
        header: ItchHeader,
        orig_order_ref: u64,
        new_order_ref: u64,
        shares: u32,
        price4: u32,
    },
    TradeNonCross {
        header: ItchHeader,
        order_ref: u64,
        side: Side,
        shares: u32,
        stock: &'a str,
        price4: u32,
        match_number: u64,
    },
}

#[inline]
fn read_u16_be(b: &[u8], off: usize) -> u16 {
    u16::from_be_bytes([b[off], b[off + 1]])
}

#[inline]
fn read_u32_be(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn read_u48_be(b: &[u8], off: usize) -> u64 {
    ((b[off] as u64) << 40)
        | ((b[off + 1] as u64) << 32)
        | ((b[off + 2] as u64) << 24)
        | ((b[off + 3] as u64) << 16)
        | ((b[off + 4] as u64) << 8)
        | (b[off + 5] as u64)
}

#[inline]
fn read_u64_be(b: &[u8], off: usize) -> u64 {
    u64::from_be_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}

#[inline]
fn read_fixed_ascii_borrowed<'a>(b: &'a [u8], off: usize, width: usize) -> Result<&'a str, &'static str> {
    let slice = &b[off..off + width];
    for &ch in slice {
        if !(0x20..=0x7E).contains(&ch) {
            return Err("invalid ascii");
        }
    }
    let mut end = width;
    while end > 0 && slice[end - 1] == 0x20 {
        end -= 1;
    }
    std::str::from_utf8(&slice[..end]).map_err(|_| "invalid utf8")
}

#[inline]
fn write_u48_be(out: &mut Vec<u8>, v: u64) -> Result<(), &'static str> {
    if v > MAX_TIMESTAMP_NS {
        return Err("ts overflow");
    }
    out.push(((v >> 40) & 0xFF) as u8);
    out.push(((v >> 32) & 0xFF) as u8);
    out.push(((v >> 24) & 0xFF) as u8);
    out.push(((v >> 16) & 0xFF) as u8);
    out.push(((v >> 8) & 0xFF) as u8);
    out.push((v & 0xFF) as u8);
    Ok(())
}

#[inline]
fn write_fixed_ascii(out: &mut Vec<u8>, s: &str, width: usize) -> Result<(), &'static str> {
    let bytes = s.as_bytes();
    if bytes.len() > width {
        return Err("field too long");
    }
    for &ch in bytes {
        if !(0x20..=0x7E).contains(&ch) {
            return Err("invalid ascii");
        }
        out.push(ch);
    }
    for _ in bytes.len()..width {
        out.push(b' ');
    }
    Ok(())
}

fn parse_msg_owned(buf: &[u8]) -> Result<ItchMsgOwned, &'static str> {
    if buf.is_empty() {
        return Err("empty");
    }
    let t = buf[0];
    let expected = match t {
        b'A' => 36,
        b'E' => 31,
        b'X' => 23,
        b'U' => 35,
        b'P' => 44,
        _ => return Err("unknown type"),
    };
    if buf.len() != expected {
        return Err("bad len");
    }
    let header = ItchHeader {
        stock_locate: read_u16_be(buf, 1),
        tracking_number: read_u16_be(buf, 3),
        timestamp_ns: read_u48_be(buf, 5),
    };
    match t {
        b'A' => Ok(ItchMsgOwned::AddOrder {
            header,
            order_ref: read_u64_be(buf, 11),
            side: Side::from_byte(buf[19])?,
            shares: read_u32_be(buf, 20),
            stock: read_fixed_ascii_borrowed(buf, 24, 8)?.to_owned(),
            price4: read_u32_be(buf, 32),
        }),
        b'E' => Ok(ItchMsgOwned::OrderExecuted {
            header,
            order_ref: read_u64_be(buf, 11),
            executed_shares: read_u32_be(buf, 19),
            match_number: read_u64_be(buf, 23),
        }),
        b'X' => Ok(ItchMsgOwned::OrderCancel {
            header,
            order_ref: read_u64_be(buf, 11),
            canceled_shares: read_u32_be(buf, 19),
        }),
        b'U' => Ok(ItchMsgOwned::OrderReplace {
            header,
            orig_order_ref: read_u64_be(buf, 11),
            new_order_ref: read_u64_be(buf, 19),
            shares: read_u32_be(buf, 27),
            price4: read_u32_be(buf, 31),
        }),
        _ => Ok(ItchMsgOwned::TradeNonCross {
            header,
            order_ref: read_u64_be(buf, 11),
            side: Side::from_byte(buf[19])?,
            shares: read_u32_be(buf, 20),
            stock: read_fixed_ascii_borrowed(buf, 24, 8)?.to_owned(),
            price4: read_u32_be(buf, 32),
            match_number: read_u64_be(buf, 36),
        }),
    }
}

fn parse_msg_borrowed<'a>(buf: &'a [u8]) -> Result<ItchMsgBorrowed<'a>, &'static str> {
    if buf.is_empty() {
        return Err("empty");
    }
    let t = buf[0];
    let expected = match t {
        b'A' => 36,
        b'E' => 31,
        b'X' => 23,
        b'U' => 35,
        b'P' => 44,
        _ => return Err("unknown type"),
    };
    if buf.len() != expected {
        return Err("bad len");
    }
    let header = ItchHeader {
        stock_locate: read_u16_be(buf, 1),
        tracking_number: read_u16_be(buf, 3),
        timestamp_ns: read_u48_be(buf, 5),
    };
    match t {
        b'A' => Ok(ItchMsgBorrowed::AddOrder {
            header,
            order_ref: read_u64_be(buf, 11),
            side: Side::from_byte(buf[19])?,
            shares: read_u32_be(buf, 20),
            stock: read_fixed_ascii_borrowed(buf, 24, 8)?,
            price4: read_u32_be(buf, 32),
        }),
        b'E' => Ok(ItchMsgBorrowed::OrderExecuted {
            header,
            order_ref: read_u64_be(buf, 11),
            executed_shares: read_u32_be(buf, 19),
            match_number: read_u64_be(buf, 23),
        }),
        b'X' => Ok(ItchMsgBorrowed::OrderCancel {
            header,
            order_ref: read_u64_be(buf, 11),
            canceled_shares: read_u32_be(buf, 19),
        }),
        b'U' => Ok(ItchMsgBorrowed::OrderReplace {
            header,
            orig_order_ref: read_u64_be(buf, 11),
            new_order_ref: read_u64_be(buf, 19),
            shares: read_u32_be(buf, 27),
            price4: read_u32_be(buf, 31),
        }),
        _ => Ok(ItchMsgBorrowed::TradeNonCross {
            header,
            order_ref: read_u64_be(buf, 11),
            side: Side::from_byte(buf[19])?,
            shares: read_u32_be(buf, 20),
            stock: read_fixed_ascii_borrowed(buf, 24, 8)?,
            price4: read_u32_be(buf, 32),
            match_number: read_u64_be(buf, 36),
        }),
    }
}

fn parse_stream_owned(buf: &[u8]) -> Result<Vec<ItchMsgOwned>, &'static str> {
    let mut out = Vec::with_capacity(buf.len() / 32);
    let mut pos = 0;
    while pos < buf.len() {
        if buf.len() - pos < 2 {
            return Err("trunc len");
        }
        let mlen = read_u16_be(buf, pos) as usize;
        pos += 2;
        if mlen == 0 || buf.len() - pos < mlen {
            return Err("bad frame");
        }
        out.push(parse_msg_owned(&buf[pos..pos + mlen])?);
        pos += mlen;
    }
    Ok(out)
}

fn parse_stream_borrowed<'a>(buf: &'a [u8]) -> Result<Vec<ItchMsgBorrowed<'a>>, &'static str> {
    let mut out = Vec::with_capacity(buf.len() / 32);
    let mut pos = 0;
    while pos < buf.len() {
        if buf.len() - pos < 2 {
            return Err("trunc len");
        }
        let mlen = read_u16_be(buf, pos) as usize;
        pos += 2;
        if mlen == 0 || buf.len() - pos < mlen {
            return Err("bad frame");
        }
        out.push(parse_msg_borrowed(&buf[pos..pos + mlen])?);
        pos += mlen;
    }
    Ok(out)
}

fn encode_msg_into(msg: &ItchMsgOwned, out: &mut Vec<u8>) -> Result<(), &'static str> {
    let write_hdr = |out: &mut Vec<u8>, tag: u8, h: ItchHeader| -> Result<(), &'static str> {
        out.push(tag);
        out.extend_from_slice(&h.stock_locate.to_be_bytes());
        out.extend_from_slice(&h.tracking_number.to_be_bytes());
        write_u48_be(out, h.timestamp_ns)
    };
    match msg {
        ItchMsgOwned::AddOrder { header, order_ref, side, shares, stock, price4 } => {
            write_hdr(out, b'A', *header)?;
            out.extend_from_slice(&order_ref.to_be_bytes());
            out.push(side.to_byte());
            out.extend_from_slice(&shares.to_be_bytes());
            write_fixed_ascii(out, stock, 8)?;
            out.extend_from_slice(&price4.to_be_bytes());
        }
        ItchMsgOwned::OrderExecuted { header, order_ref, executed_shares, match_number } => {
            write_hdr(out, b'E', *header)?;
            out.extend_from_slice(&order_ref.to_be_bytes());
            out.extend_from_slice(&executed_shares.to_be_bytes());
            out.extend_from_slice(&match_number.to_be_bytes());
        }
        ItchMsgOwned::OrderCancel { header, order_ref, canceled_shares } => {
            write_hdr(out, b'X', *header)?;
            out.extend_from_slice(&order_ref.to_be_bytes());
            out.extend_from_slice(&canceled_shares.to_be_bytes());
        }
        ItchMsgOwned::OrderReplace { header, orig_order_ref, new_order_ref, shares, price4 } => {
            write_hdr(out, b'U', *header)?;
            out.extend_from_slice(&orig_order_ref.to_be_bytes());
            out.extend_from_slice(&new_order_ref.to_be_bytes());
            out.extend_from_slice(&shares.to_be_bytes());
            out.extend_from_slice(&price4.to_be_bytes());
        }
        ItchMsgOwned::TradeNonCross { header, order_ref, side, shares, stock, price4, match_number } => {
            write_hdr(out, b'P', *header)?;
            out.extend_from_slice(&order_ref.to_be_bytes());
            out.push(side.to_byte());
            out.extend_from_slice(&shares.to_be_bytes());
            write_fixed_ascii(out, stock, 8)?;
            out.extend_from_slice(&price4.to_be_bytes());
            out.extend_from_slice(&match_number.to_be_bytes());
        }
    }
    Ok(())
}

fn msg_wire_len(msg: &ItchMsgOwned) -> u16 {
    match msg {
        ItchMsgOwned::AddOrder { .. } => 36,
        ItchMsgOwned::OrderExecuted { .. } => 31,
        ItchMsgOwned::OrderCancel { .. } => 23,
        ItchMsgOwned::OrderReplace { .. } => 35,
        ItchMsgOwned::TradeNonCross { .. } => 44,
    }
}

fn encode_moldudp64_packet(session: &str, seq: u64, msgs: &[ItchMsgOwned]) -> Result<Vec<u8>, &'static str> {
    if msgs.len() > MAX_MESSAGES_PER_PACKET {
        return Err("too many");
    }
    let mut out = Vec::with_capacity(20 + msgs.len() * 40);
    write_fixed_ascii(&mut out, session, 10)?;
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(&(msgs.len() as u16).to_be_bytes());
    for m in msgs {
        out.extend_from_slice(&msg_wire_len(m).to_be_bytes());
        encode_msg_into(m, &mut out)?;
    }
    Ok(out)
}

fn parse_moldudp64_packet_owned(buf: &[u8]) -> Result<(String, u64, Vec<ItchMsgOwned>), &'static str> {
    if buf.len() < 20 {
        return Err("short hdr");
    }
    let session = read_fixed_ascii_borrowed(buf, 0, 10)?.to_owned();
    let seq = read_u64_be(buf, 10);
    let count = read_u16_be(buf, 18) as usize;
    if count > MAX_MESSAGES_PER_PACKET {
        return Err("too many");
    }
    let mut msgs = Vec::with_capacity(count);
    let mut pos = 20;
    for _ in 0..count {
        if buf.len() - pos < 2 {
            return Err("short len");
        }
        let mlen = read_u16_be(buf, pos) as usize;
        pos += 2;
        if mlen == 0 || buf.len() - pos < mlen {
            return Err("bad msg");
        }
        msgs.push(parse_msg_owned(&buf[pos..pos + mlen])?);
        pos += mlen;
    }
    if pos != buf.len() {
        return Err("trailing");
    }
    Ok((session, seq, msgs))
}

fn checksum_owned(msgs: &[ItchMsgOwned]) -> u64 {
    let mut acc = 0u64;
    for m in msgs {
        let d = match m {
            ItchMsgOwned::AddOrder { header, order_ref, shares, price4, .. } => {
                *order_ref + *shares as u64 + *price4 as u64 + header.timestamp_ns
            }
            ItchMsgOwned::OrderExecuted { order_ref, executed_shares, match_number, .. } => {
                *order_ref + *executed_shares as u64 + *match_number
            }
            ItchMsgOwned::OrderCancel { order_ref, canceled_shares, .. } => {
                *order_ref + *canceled_shares as u64
            }
            ItchMsgOwned::OrderReplace { orig_order_ref, new_order_ref, shares, price4, .. } => {
                *orig_order_ref + *new_order_ref + *shares as u64 + *price4 as u64
            }
            ItchMsgOwned::TradeNonCross { order_ref, shares, price4, match_number, .. } => {
                *order_ref + *shares as u64 + *price4 as u64 + *match_number
            }
        };
        acc = acc.wrapping_add(d);
    }
    acc
}

fn checksum_borrowed(msgs: &[ItchMsgBorrowed<'_>]) -> u64 {
    let mut acc = 0u64;
    for m in msgs {
        let d = match m {
            ItchMsgBorrowed::AddOrder { header, order_ref, shares, price4, .. } => {
                *order_ref + *shares as u64 + *price4 as u64 + header.timestamp_ns
            }
            ItchMsgBorrowed::OrderExecuted { order_ref, executed_shares, match_number, .. } => {
                *order_ref + *executed_shares as u64 + *match_number
            }
            ItchMsgBorrowed::OrderCancel { order_ref, canceled_shares, .. } => {
                *order_ref + *canceled_shares as u64
            }
            ItchMsgBorrowed::OrderReplace { orig_order_ref, new_order_ref, shares, price4, .. } => {
                *orig_order_ref + *new_order_ref + *shares as u64 + *price4 as u64
            }
            ItchMsgBorrowed::TradeNonCross { order_ref, shares, price4, match_number, .. } => {
                *order_ref + *shares as u64 + *price4 as u64 + *match_number
            }
        };
        acc = acc.wrapping_add(d);
    }
    acc
}

fn build_100_msgs() -> Vec<ItchMsgOwned> {
    let stocks = ["AAPL", "MSFT", "NVDA", "AMZN"];
    let mut msgs = Vec::with_capacity(100);
    for k in 0..20u64 {
        let locate = ((k % 4) + 1) as u16;
        let stock = stocks[(k % 4) as usize];
        let ts_base = 34_200_000_000_000 + k * 1_000_000;
        let oid = 1_000_000 + k * 10;
        let px = 1_850_000u32 + (k * 250) as u32;
        let add_side = if k % 2 == 0 { Side::Buy } else { Side::Sell };
        let trade_side = if k % 2 == 0 { Side::Sell } else { Side::Buy };
        msgs.push(ItchMsgOwned::AddOrder {
            header: ItchHeader { stock_locate: locate, tracking_number: 1, timestamp_ns: ts_base },
            order_ref: oid,
            side: add_side,
            shares: (100 + k * 10) as u32,
            stock: stock.to_owned(),
            price4: px,
        });
        msgs.push(ItchMsgOwned::OrderExecuted {
            header: ItchHeader { stock_locate: locate, tracking_number: 2, timestamp_ns: ts_base + 100 },
            order_ref: oid,
            executed_shares: 50,
            match_number: 5_000_000 + k,
        });
        msgs.push(ItchMsgOwned::OrderCancel {
            header: ItchHeader { stock_locate: locate, tracking_number: 3, timestamp_ns: ts_base + 200 },
            order_ref: oid,
            canceled_shares: 25,
        });
        msgs.push(ItchMsgOwned::OrderReplace {
            header: ItchHeader { stock_locate: locate, tracking_number: 4, timestamp_ns: ts_base + 300 },
            orig_order_ref: oid,
            new_order_ref: oid + 1,
            shares: (200 + k * 5) as u32,
            price4: px + 100,
        });
        msgs.push(ItchMsgOwned::TradeNonCross {
            header: ItchHeader { stock_locate: locate, tracking_number: 5, timestamp_ns: ts_base + 400 },
            order_ref: oid + 1,
            side: trade_side,
            shares: 75,
            stock: stock.to_owned(),
            price4: px + 100,
            match_number: 6_000_000 + k,
        });
    }
    msgs
}

fn bench<F: FnMut() -> u64>(name: &str, iters: usize, samples: usize, mut f: F) {
    for _ in 0..500 {
        black_box(f());
    }
    let mut vals = Vec::with_capacity(samples);
    for _ in 0..samples {
        let t0 = Instant::now();
        let mut acc = 0u64;
        for _ in 0..iters {
            acc = acc.wrapping_add(f());
        }
        black_box(acc);
        vals.push(t0.elapsed().as_nanos() as f64 / iters as f64);
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = vals[samples / 2];
    let p95 = vals[(samples * 95) / 100];
    println!("{name:<48} median={med:8.1} ns/iter  p95={p95:8.1} ns/iter");
}

fn main() {
    let msgs = build_100_msgs();
    assert_eq!(msgs.len(), 100);
    let mut stream = Vec::with_capacity(EXPECTED_STREAM_BYTES);
    for m in &msgs {
        stream.extend_from_slice(&msg_wire_len(m).to_be_bytes());
        encode_msg_into(m, &mut stream).unwrap();
    }
    assert_eq!(stream.len(), EXPECTED_STREAM_BYTES);

    let decoded_owned = parse_stream_owned(&stream).unwrap();
    let cs_owned = checksum_owned(&decoded_owned);
    assert_eq!(cs_owned, EXPECTED_CHECKSUM);

    let decoded_borrowed = parse_stream_borrowed(&stream).unwrap();
    let cs_borrowed = checksum_borrowed(&decoded_borrowed);
    assert_eq!(cs_borrowed, EXPECTED_CHECKSUM);

    let pkt = encode_moldudp64_packet("NSDQ-ITCH5", 100_001, &msgs).unwrap();
    assert_eq!(pkt.len(), EXPECTED_PACKET_BYTES);
    let (_, seq, pkt_msgs) = parse_moldudp64_packet_owned(&pkt).unwrap();
    assert_eq!(seq, 100_001);
    assert_eq!(checksum_owned(&pkt_msgs), EXPECTED_CHECKSUM);

    println!("checksum={cs_owned} stream_bytes={} packet_bytes={}", stream.len(), pkt.len());

    bench("rust_decode_itch_100_msgs_owned_string", 50_000, 15, || {
        let d = parse_stream_owned(black_box(&stream)).unwrap();
        checksum_owned(&d)
    });
    bench("rust_decode_itch_100_msgs_borrowed_str", 100_000, 15, || {
        let d = parse_stream_borrowed(black_box(&stream)).unwrap();
        checksum_borrowed(&d)
    });
    bench("rust_roundtrip_moldudp64_packet_owned", 25_000, 15, || {
        let w = encode_moldudp64_packet("NSDQ-ITCH5", 100_001, black_box(&msgs)).unwrap();
        let (_, seq, d) = parse_moldudp64_packet_owned(&w).unwrap();
        seq.wrapping_add(checksum_owned(&d))
    });
}
