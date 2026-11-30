//! Independent pure-Rust RFC 1950 (zlib), RFC 1951 (DEFLATE), RFC 1952 (gzip),
//! and PKZIP test oracle used to verify `Text.Zlib`, `Text.Flate`, `Text.Gzip`,
//! and `Text.Zip` in both directions without invoking Python.
#![allow(dead_code)]

use std::collections::HashMap;

// ---------------------------------------------------------------- checksums

pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// ---------------------------------------------------------------- RFC 1951 tables

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn reverse_bits(mut v: u32, len: u8) -> u32 {
    let mut r = 0u32;
    for _ in 0..len {
        r = (r << 1) | (v & 1);
        v >>= 1;
    }
    r
}

// ---------------------------------------------------------------- bit I/O

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            bits: 0,
        }
    }

    fn ensure(&mut self, n: u8) -> Result<(), String> {
        while self.bits < n {
            if self.pos >= self.data.len() {
                return Err("truncated DEFLATE bitstream".into());
            }
            self.buf |= u64::from(self.data[self.pos]) << self.bits;
            self.pos += 1;
            self.bits += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, n: u8) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure(n)?;
        let val = (self.buf & ((1u64 << n) - 1)) as u32;
        self.buf >>= n;
        self.bits -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop = self.bits % 8;
        self.buf >>= drop;
        self.bits -= drop;
    }

    fn read_u16_aligned(&mut self) -> Result<u16, String> {
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }

    fn read_bytes_aligned(&mut self, len: usize, out: &mut Vec<u8>) -> Result<(), String> {
        let mut remaining = len;
        while remaining > 0 && self.bits >= 8 {
            out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
            remaining -= 1;
        }
        if self.pos + remaining > self.data.len() {
            return Err("truncated stored DEFLATE block".into());
        }
        out.extend_from_slice(&self.data[self.pos..self.pos + remaining]);
        self.pos += remaining;
        Ok(())
    }

    fn bytes_consumed(&self) -> usize {
        self.pos - usize::from(self.bits / 8)
    }
}

struct BitWriter {
    out: Vec<u8>,
    buf: u64,
    bits: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            buf: 0,
            bits: 0,
        }
    }

    fn write_bits(&mut self, val: u32, n: u8) {
        if n == 0 {
            return;
        }
        self.buf |= u64::from(val & ((1u32 << n) - 1)) << self.bits;
        self.bits += n;
        while self.bits >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.buf & 0xFF) as u8);
        }
        self.out
    }
}

// ---------------------------------------------------------------- Huffman decoder

struct HuffDecoder {
    counts: [u16; 16],
    symbols: Vec<u16>,
    max_bits: u8,
}

impl HuffDecoder {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        let mut max_bits = 0u8;
        for &len in lengths {
            if len > 15 {
                return Err("Huffman code length > 15".into());
            }
            if len > 0 {
                counts[len as usize] += 1;
                max_bits = max_bits.max(len);
            }
        }
        if max_bits == 0 {
            return Ok(Self {
                counts,
                symbols: Vec::new(),
                max_bits: 0,
            });
        }
        let mut left: i32 = 1;
        for bits in 1..=max_bits as usize {
            left = (left << 1) - i32::from(counts[bits]);
            if left < 0 {
                return Err("over-subscribed Huffman tree".into());
            }
        }
        let mut offsets = [0usize; 16];
        for bits in 1..15 {
            offsets[bits + 1] = offsets[bits] + usize::from(counts[bits]);
        }
        let total: usize = counts.iter().map(|&c| usize::from(c)).sum();
        let mut symbols = vec![0u16; total];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                symbols[offsets[len as usize]] = sym as u16;
                offsets[len as usize] += 1;
            }
        }
        Ok(Self {
            counts,
            symbols,
            max_bits,
        })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: usize = 0;
        for len in 1..=self.max_bits as usize {
            code |= reader.read_bits(1)? as i32;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                return Ok(self.symbols[index + (code - first) as usize]);
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("invalid Huffman code".into())
    }
}

fn fixed_lengths() -> (Vec<u8>, Vec<u8>) {
    let mut lit = vec![0u8; 288];
    for b in &mut lit[0..=143] {
        *b = 8;
    }
    for b in &mut lit[144..=255] {
        *b = 9;
    }
    for b in &mut lit[256..=279] {
        *b = 7;
    }
    for b in &mut lit[280..=287] {
        *b = 8;
    }
    (lit, vec![5u8; 32])
}

pub fn inflate_raw(data: &[u8]) -> Result<(Vec<u8>, usize), String> {
    let mut reader = BitReader::new(data);
    let mut out = Vec::new();
    loop {
        let bfinal = reader.read_bits(1)?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                reader.align_byte();
                let len = reader.read_u16_aligned()?;
                let nlen = reader.read_u16_aligned()?;
                if len != !nlen {
                    return Err("stored block LEN/NLEN mismatch".into());
                }
                reader.read_bytes_aligned(usize::from(len), &mut out)?;
            }
            1 | 2 => {
                let (lit_dec, dist_dec) = if btype == 1 {
                    let (ll, dl) = fixed_lengths();
                    (
                        HuffDecoder::from_lengths(&ll)?,
                        HuffDecoder::from_lengths(&dl)?,
                    )
                } else {
                    let hlit = reader.read_bits(5)? as usize + 257;
                    let hdist = reader.read_bits(5)? as usize + 1;
                    let hclen = reader.read_bits(4)? as usize + 4;
                    if hlit > 286 || hdist > 30 {
                        return Err("invalid dynamic Huffman header counts".into());
                    }
                    let mut cl_lens = [0u8; 19];
                    for i in 0..hclen {
                        cl_lens[CL_ORDER[i]] = reader.read_bits(3)? as u8;
                    }
                    let cl_dec = HuffDecoder::from_lengths(&cl_lens)?;
                    let total = hlit + hdist;
                    let mut lens = Vec::with_capacity(total);
                    while lens.len() < total {
                        let sym = cl_dec.decode(&mut reader)?;
                        match sym {
                            0..=15 => lens.push(sym as u8),
                            16 => {
                                let prev = *lens
                                    .last()
                                    .ok_or("repeat previous code length with empty history")?;
                                let repeat = reader.read_bits(2)? as usize + 3;
                                for _ in 0..repeat {
                                    lens.push(prev);
                                }
                            }
                            17 => {
                                let repeat = reader.read_bits(3)? as usize + 3;
                                lens.resize(lens.len() + repeat, 0);
                            }
                            18 => {
                                let repeat = reader.read_bits(7)? as usize + 11;
                                lens.resize(lens.len() + repeat, 0);
                            }
                            _ => return Err("invalid code-length symbol".into()),
                        }
                    }
                    if lens.len() != total {
                        return Err("code-length repeat overflow".into());
                    }
                    (
                        HuffDecoder::from_lengths(&lens[..hlit])?,
                        HuffDecoder::from_lengths(&lens[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_dec.decode(&mut reader)?;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else if sym <= 285 {
                        let lidx = (sym - 257) as usize;
                        let length = usize::from(LEN_BASE[lidx])
                            + reader.read_bits(LEN_EXTRA[lidx])? as usize;
                        let dsym = dist_dec.decode(&mut reader)? as usize;
                        if dsym >= 30 {
                            return Err("invalid distance symbol".into());
                        }
                        let dist = usize::from(DIST_BASE[dsym])
                            + reader.read_bits(DIST_EXTRA[dsym])? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("distance exceeds output history".into());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    } else {
                        return Err("invalid literal/length symbol".into());
                    }
                }
            }
            _ => return Err("reserved DEFLATE block type 3".into()),
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok((out, reader.bytes_consumed()))
}

// ---------------------------------------------------------------- RFC 1951 encoder

fn canonical_codes(lengths: &[u8]) -> Vec<(u32, u8)> {
    let mut counts = [0u32; 16];
    for &l in lengths {
        if l > 0 {
            counts[l as usize] += 1;
        }
    }
    let mut next_code = [0u32; 16];
    let mut code = 0u32;
    for bits in 1..=15 {
        code = (code + counts[bits - 1]) << 1;
        next_code[bits] = code;
    }
    lengths
        .iter()
        .map(|&l| {
            if l == 0 {
                (0, 0)
            } else {
                let c = next_code[l as usize];
                next_code[l as usize] += 1;
                (reverse_bits(c, l), l)
            }
        })
        .collect()
}

/// Build length-limited Huffman code lengths (<= max_bits) via Huffman tree + Kraft fixup.
fn build_code_lengths(freqs: &[u32], max_bits: u8) -> Vec<u8> {
    let n = freqs.len();
    let active: Vec<usize> = freqs
        .iter()
        .enumerate()
        .filter(|(_, &f)| f > 0)
        .map(|(i, _)| i)
        .collect();
    let mut lengths = vec![0u8; n];
    if active.is_empty() {
        return lengths;
    }
    if active.len() == 1 {
        lengths[active[0]] = 1;
        return lengths;
    }
    // Simple binary heap Huffman tree
    #[derive(Clone, Eq, PartialEq)]
    enum Node {
        Leaf(usize),
        Branch(Box<Node>, Box<Node>),
    }
    let mut heap: Vec<(u64, usize, Node)> = active
        .iter()
        .enumerate()
        .map(|(tie, &sym)| (u64::from(freqs[sym]), tie, Node::Leaf(sym)))
        .collect();
    let mut next_tie = active.len();
    while heap.len() > 1 {
        heap.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        let (f1, _, n1) = heap.pop().unwrap();
        let (f2, _, n2) = heap.pop().unwrap();
        heap.push((f1 + f2, next_tie, Node::Branch(Box::new(n1), Box::new(n2))));
        next_tie += 1;
    }
    fn walk(node: &Node, depth: u8, out: &mut [u8]) {
        match node {
            Node::Leaf(sym) => out[*sym] = depth.max(1),
            Node::Branch(l, r) => {
                walk(l, depth + 1, out);
                walk(r, depth + 1, out);
            }
        }
    }
    walk(&heap[0].2, 0, &mut lengths);

    // Clamp to max_bits while preserving Kraft inequality sum(2^(max_bits - l)) <= 2^max_bits.
    let limit = 1i64 << max_bits;
    for l in &mut lengths {
        if *l > max_bits {
            *l = max_bits;
        }
    }
    let kraft = |lens: &[u8]| -> i64 {
        lens.iter()
            .filter(|&&l| l > 0)
            .map(|&l| 1i64 << (max_bits - l))
            .sum()
    };
    while kraft(&lengths) > limit {
        // Lengthen the deepest symbol with l < max_bits (prefer lowest frequency).
        let mut best: Option<usize> = None;
        for &sym in &active {
            if lengths[sym] < max_bits {
                best = match best {
                    None => Some(sym),
                    Some(prev) => {
                        if lengths[sym] > lengths[prev]
                            || (lengths[sym] == lengths[prev] && freqs[sym] < freqs[prev])
                        {
                            Some(sym)
                        } else {
                            Some(prev)
                        }
                    }
                };
            }
        }
        let sym = best.expect("valid Huffman length budget");
        lengths[sym] += 1;
    }
    lengths
}

enum Token {
    Lit(u8),
    Match { len: u16, dist: u16 },
}

fn lz77_tokens(data: &[u8], max_chain: usize) -> Vec<Token> {
    let mut tokens = Vec::with_capacity(data.len() / 2 + 16);
    let mut head: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut i = 0usize;
    while i < data.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 3 <= data.len() {
            let key = (u32::from(data[i]) << 16)
                | (u32::from(data[i + 1]) << 8)
                | u32::from(data[i + 2]);
            if let Some(positions) = head.get(&key) {
                let mut checked = 0usize;
                for &pos in positions.iter().rev() {
                    if checked >= max_chain {
                        break;
                    }
                    let dist = i - pos;
                    if dist > 32768 {
                        break;
                    }
                    checked += 1;
                    let max_len = (data.len() - i).min(258);
                    let mut mlen = 0usize;
                    while mlen < max_len && data[pos + mlen] == data[i + mlen] {
                        mlen += 1;
                    }
                    if mlen >= 3 && mlen > best_len {
                        best_len = mlen;
                        best_dist = dist;
                        if best_len == 258 {
                            break;
                        }
                    }
                }
            }
            let entry = head.entry(key).or_default();
            entry.push(i);
            if entry.len() > max_chain * 2 {
                entry.drain(0..entry.len() - max_chain);
            }
        }
        if best_len >= 3 {
            tokens.push(Token::Match {
                len: best_len as u16,
                dist: best_dist as u16,
            });
            for k in 1..best_len {
                let p = i + k;
                if p + 3 <= data.len() {
                    let key = (u32::from(data[p]) << 16)
                        | (u32::from(data[p + 1]) << 8)
                        | u32::from(data[p + 2]);
                    let entry = head.entry(key).or_default();
                    entry.push(p);
                    if entry.len() > max_chain * 2 {
                        entry.drain(0..entry.len() - max_chain);
                    }
                }
            }
            i += best_len;
        } else {
            tokens.push(Token::Lit(data[i]));
            i += 1;
        }
    }
    tokens
}

fn len_symbol(len: u16) -> (usize, u32, u8) {
    for i in (0..29).rev() {
        if len >= LEN_BASE[i] {
            return (257 + i, u32::from(len - LEN_BASE[i]), LEN_EXTRA[i]);
        }
    }
    unreachable!()
}

fn dist_symbol(dist: u16) -> (usize, u32, u8) {
    for i in (0..30).rev() {
        if dist >= DIST_BASE[i] {
            return (i, u32::from(dist - DIST_BASE[i]), DIST_EXTRA[i]);
        }
    }
    unreachable!()
}

pub fn deflate_raw_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    loop {
        let end = (i + 65535).min(data.len());
        let chunk = &data[i..end];
        let last = end == data.len();
        out.push(u8::from(last));
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
        i = end;
        if last {
            break;
        }
    }
    out
}

pub fn deflate_raw_fixed(data: &[u8]) -> Vec<u8> {
    let (lit_lens, dist_lens) = fixed_lengths();
    let lit_codes = canonical_codes(&lit_lens);
    let dist_codes = canonical_codes(&dist_lens);
    let tokens = lz77_tokens(data, 32);
    let mut w = BitWriter::new();
    w.write_bits(1, 1); // BFINAL
    w.write_bits(1, 2); // BTYPE = fixed
    for tok in tokens {
        match tok {
            Token::Lit(b) => {
                let (c, l) = lit_codes[usize::from(b)];
                w.write_bits(c, l);
            }
            Token::Match { len, dist } => {
                let (lsym, lextra, lbits) = len_symbol(len);
                let (lc, ll) = lit_codes[lsym];
                w.write_bits(lc, ll);
                w.write_bits(lextra, lbits);
                let (dsym, dextra, dbits) = dist_symbol(dist);
                let (dc, dl) = dist_codes[dsym];
                w.write_bits(dc, dl);
                w.write_bits(dextra, dbits);
            }
        }
    }
    let (eob_c, eob_l) = lit_codes[256];
    w.write_bits(eob_c, eob_l);
    w.finish()
}

pub fn deflate_raw_dynamic(data: &[u8], level: u32) -> Vec<u8> {
    let max_chain = if level <= 1 { 4 } else { 48 };
    let tokens = lz77_tokens(data, max_chain);
    let mut lit_freqs = [0u32; 286];
    let mut dist_freqs = [0u32; 30];
    lit_freqs[256] = 1; // EOB
    for tok in &tokens {
        match *tok {
            Token::Lit(b) => lit_freqs[usize::from(b)] += 1,
            Token::Match { len, dist } => {
                let (lsym, _, _) = len_symbol(len);
                let (dsym, _, _) = dist_symbol(dist);
                lit_freqs[lsym] += 1;
                dist_freqs[dsym] += 1;
            }
        }
    }
    // Ensure at least one distance code is present (RFC 1951 HDIST >= 1).
    if dist_freqs.iter().all(|&f| f == 0) {
        dist_freqs[0] = 1;
    }
    let lit_lens = build_code_lengths(&lit_freqs, 15);
    let dist_lens = build_code_lengths(&dist_freqs, 15);
    let hlit = lit_lens
        .iter()
        .rposition(|&l| l > 0)
        .map_or(257, |i| (i + 1).max(257));
    let hdist = dist_lens
        .iter()
        .rposition(|&l| l > 0)
        .map_or(1, |i| (i + 1).max(1));

    // RLE-encode combined code lengths using symbols 0..18.
    let mut combined = Vec::with_capacity(hlit + hdist);
    combined.extend_from_slice(&lit_lens[..hlit]);
    combined.extend_from_slice(&dist_lens[..hdist]);
    let mut rle: Vec<(u8, u32, u8)> = Vec::new();
    let mut cl_freqs = [0u32; 19];
    let mut idx = 0usize;
    while idx < combined.len() {
        let v = combined[idx];
        let mut run = 1usize;
        while idx + run < combined.len() && combined[idx + run] == v {
            run += 1;
        }
        if v == 0 {
            let mut rem = run;
            while rem >= 11 {
                let take = rem.min(138);
                rle.push((18, (take - 11) as u32, 7));
                cl_freqs[18] += 1;
                rem -= take;
            }
            while rem >= 3 {
                let take = rem.min(10);
                rle.push((17, (take - 3) as u32, 3));
                cl_freqs[17] += 1;
                rem -= take;
            }
            while rem > 0 {
                rle.push((0, 0, 0));
                cl_freqs[0] += 1;
                rem -= 1;
            }
        } else {
            rle.push((v, 0, 0));
            cl_freqs[usize::from(v)] += 1;
            let mut rem = run - 1;
            while rem >= 3 {
                let take = rem.min(6);
                rle.push((16, (take - 3) as u32, 2));
                cl_freqs[16] += 1;
                rem -= take;
            }
            while rem > 0 {
                rle.push((v, 0, 0));
                cl_freqs[usize::from(v)] += 1;
                rem -= 1;
            }
        }
        idx += run;
    }

    let cl_lens = build_code_lengths(&cl_freqs, 7);
    let cl_codes = canonical_codes(&cl_lens);
    let mut hclen = 19usize;
    while hclen > 4 && cl_lens[CL_ORDER[hclen - 1]] == 0 {
        hclen -= 1;
    }

    let lit_codes = canonical_codes(&lit_lens);
    let dist_codes = canonical_codes(&dist_lens);
    let mut w = BitWriter::new();
    w.write_bits(1, 1); // BFINAL
    w.write_bits(2, 2); // BTYPE = dynamic
    w.write_bits((hlit - 257) as u32, 5);
    w.write_bits((hdist - 1) as u32, 5);
    w.write_bits((hclen - 4) as u32, 4);
    for &sym in &CL_ORDER[..hclen] {
        w.write_bits(u32::from(cl_lens[sym]), 3);
    }
    for (sym, extra, ebits) in rle {
        let (c, l) = cl_codes[usize::from(sym)];
        w.write_bits(c, l);
        w.write_bits(extra, ebits);
    }
    for tok in tokens {
        match tok {
            Token::Lit(b) => {
                let (c, l) = lit_codes[usize::from(b)];
                w.write_bits(c, l);
            }
            Token::Match { len, dist } => {
                let (lsym, lextra, lbits) = len_symbol(len);
                let (lc, ll) = lit_codes[lsym];
                w.write_bits(lc, ll);
                w.write_bits(lextra, lbits);
                let (dsym, dextra, dbits) = dist_symbol(dist);
                let (dc, dl) = dist_codes[dsym];
                w.write_bits(dc, dl);
                w.write_bits(dextra, dbits);
            }
        }
    }
    let (eob_c, eob_l) = lit_codes[256];
    w.write_bits(eob_c, eob_l);
    w.finish()
}

// ---------------------------------------------------------------- RFC 1950 zlib

pub fn zlib_compress(data: &[u8], level: u32) -> Vec<u8> {
    let (header, body) = if level == 0 {
        ([0x78u8, 0x01u8], deflate_raw_stored(data))
    } else if data.len() <= 2 {
        ([0x78u8, 0xDAu8], deflate_raw_fixed(data))
    } else {
        let flg = if level <= 1 { 0x01 } else if level >= 9 { 0xDA } else { 0x9C };
        ([0x78u8, flg], deflate_raw_dynamic(data, level))
    };
    let mut out = Vec::with_capacity(header.len() + body.len() + 4);
    out.extend_from_slice(&header);
    out.extend_from_slice(&body);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

pub fn zlib_compress_fixed(data: &[u8]) -> Vec<u8> {
    let body = deflate_raw_fixed(data);
    let mut out = Vec::with_capacity(2 + body.len() + 4);
    out.extend_from_slice(&[0x78, 0xDA]);
    out.extend_from_slice(&body);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

pub fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 6 {
        return Err("zlib stream too short".into());
    }
    let cmf = data[0];
    let flg = data[1];
    if (cmf & 0x0F) != 8 || (cmf >> 4) > 7 {
        return Err("invalid zlib CMF".into());
    }
    if ((u16::from(cmf) << 8) | u16::from(flg)) % 31 != 0 {
        return Err("zlib FCHECK mismatch".into());
    }
    if (flg & 0x20) != 0 {
        return Err("zlib preset dictionary unsupported".into());
    }
    let (out, used) = inflate_raw(&data[2..])?;
    let trailer_at = 2 + used;
    if trailer_at + 4 != data.len() {
        return Err(format!(
            "zlib trailer length mismatch (at {trailer_at}, len {})",
            data.len()
        ));
    }
    let want = u32::from_be_bytes(data[trailer_at..trailer_at + 4].try_into().unwrap());
    let got = adler32(&out);
    if got != want {
        return Err(format!("zlib Adler-32 mismatch: got {got:#x}, want {want:#x}"));
    }
    Ok(out)
}

// ---------------------------------------------------------------- RFC 1952 gzip

pub fn gzip_compress(data: &[u8]) -> Vec<u8> {
    let body = if data.len() <= 2 {
        deflate_raw_fixed(data)
    } else {
        deflate_raw_dynamic(data, 6)
    };
    let mut out = Vec::with_capacity(10 + body.len() + 8);
    out.extend_from_slice(&[0x1F, 0x8B, 0x08, 0x00, 0, 0, 0, 0, 0, 0xFF]);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

pub fn gzip_decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut pos = 0usize;
    let mut total_out = Vec::new();
    while pos < data.len() {
        if pos + 18 > data.len() {
            return Err("gzip member too short".into());
        }
        if data[pos] != 0x1F || data[pos + 1] != 0x8B || data[pos + 2] != 8 {
            return Err("invalid gzip header".into());
        }
        let flg = data[pos + 3];
        if (flg & 0xE0) != 0 {
            return Err("reserved gzip header flags set".into());
        }
        let header_start = pos;
        pos += 10;
        if (flg & 0x04) != 0 {
            if pos + 2 > data.len() {
                return Err("truncated gzip FEXTRA".into());
            }
            let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
            pos += 2 + xlen;
        }
        if (flg & 0x08) != 0 {
            while pos < data.len() && data[pos] != 0 {
                pos += 1;
            }
            pos += 1;
        }
        if (flg & 0x10) != 0 {
            while pos < data.len() && data[pos] != 0 {
                pos += 1;
            }
            pos += 1;
        }
        if (flg & 0x02) != 0 {
            if pos + 2 > data.len() {
                return Err("truncated gzip FHCRC".into());
            }
            let want_hcrc = u16::from_le_bytes([data[pos], data[pos + 1]]);
            let got_hcrc = (crc32(&data[header_start..pos]) & 0xFFFF) as u16;
            if got_hcrc != want_hcrc {
                return Err("gzip FHCRC mismatch".into());
            }
            pos += 2;
        }
        if pos > data.len() {
            return Err("truncated gzip header".into());
        }
        let (member_out, used) = inflate_raw(&data[pos..])?;
        pos += used;
        if pos + 8 > data.len() {
            return Err("truncated gzip trailer".into());
        }
        let want_crc = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
        let want_isize = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap());
        pos += 8;
        if crc32(&member_out) != want_crc {
            return Err("gzip CRC-32 mismatch".into());
        }
        if (member_out.len() as u32) != want_isize {
            return Err("gzip ISIZE mismatch".into());
        }
        total_out.extend_from_slice(&member_out);
    }
    Ok(total_out)
}

// ---------------------------------------------------------------- PKZIP reader

pub struct ZipEntryInfo {
    pub name: String,
    pub compress_type: u16,
    pub crc32: u32,
    pub compress_size: u32,
    pub uncompress_size: u32,
    pub local_header_offset: u32,
}

pub struct ZipArchive<'a> {
    data: &'a [u8],
    pub comment: Vec<u8>,
    pub entries: Vec<ZipEntryInfo>,
}

impl<'a> ZipArchive<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, String> {
        if data.len() < 22 {
            return Err("zip too short for EOCD".into());
        }
        let min_pos = data.len().saturating_sub(22 + 65535);
        let mut eocd_pos = None;
        for pos in (min_pos..=data.len() - 22).rev() {
            if &data[pos..pos + 4] == b"PK\x05\x06" {
                let comment_len = u16::from_le_bytes([data[pos + 20], data[pos + 21]]) as usize;
                if pos + 22 + comment_len == data.len() {
                    eocd_pos = Some(pos);
                    break;
                }
            }
        }
        let eocd = eocd_pos.ok_or("zip EOCD not found")?;
        let count = u16::from_le_bytes([data[eocd + 10], data[eocd + 11]]) as usize;
        let cd_size = u32::from_le_bytes(data[eocd + 12..eocd + 16].try_into().unwrap()) as usize;
        let cd_off = u32::from_le_bytes(data[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
        let comment = data[eocd + 22..].to_vec();
        if cd_off + cd_size > eocd {
            return Err("zip central directory out of bounds".into());
        }
        let mut pos = cd_off;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            if pos + 46 > cd_off + cd_size || &data[pos..pos + 4] != b"PK\x01\x02" {
                return Err("invalid central directory entry".into());
            }
            let compress_type = u16::from_le_bytes([data[pos + 10], data[pos + 11]]);
            let crc = u32::from_le_bytes(data[pos + 16..pos + 20].try_into().unwrap());
            let csize = u32::from_le_bytes(data[pos + 20..pos + 24].try_into().unwrap());
            let usize_val = u32::from_le_bytes(data[pos + 24..pos + 28].try_into().unwrap());
            let name_len = u16::from_le_bytes([data[pos + 28], data[pos + 29]]) as usize;
            let extra_len = u16::from_le_bytes([data[pos + 30], data[pos + 31]]) as usize;
            let comment_len = u16::from_le_bytes([data[pos + 32], data[pos + 33]]) as usize;
            let local_off = u32::from_le_bytes(data[pos + 42..pos + 46].try_into().unwrap());
            let name_end = pos + 46 + name_len;
            let name = std::str::from_utf8(&data[pos + 46..name_end])
                .map_err(|_| "invalid UTF-8 zip entry name")?
                .to_owned();
            entries.push(ZipEntryInfo {
                name,
                compress_type,
                crc32: crc,
                compress_size: csize,
                uncompress_size: usize_val,
                local_header_offset: local_off,
            });
            pos = name_end + extra_len + comment_len;
        }
        Ok(Self {
            data,
            comment,
            entries,
        })
    }

    pub fn entry(&self, name: &str) -> Option<&ZipEntryInfo> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let info = self
            .entry(name)
            .ok_or_else(|| format!("missing zip entry {name}"))?;
        let off = info.local_header_offset as usize;
        if off + 30 > self.data.len() || &self.data[off..off + 4] != b"PK\x03\x04" {
            return Err(format!("invalid local file header for {name}"));
        }
        let name_len = u16::from_le_bytes([self.data[off + 26], self.data[off + 27]]) as usize;
        let extra_len = u16::from_le_bytes([self.data[off + 28], self.data[off + 29]]) as usize;
        let data_start = off + 30 + name_len + extra_len;
        let data_end = data_start + info.compress_size as usize;
        if data_end > self.data.len() {
            return Err(format!("truncated zip entry payload for {name}"));
        }
        let payload = &self.data[data_start..data_end];
        let out = match info.compress_type {
            0 => payload.to_vec(),
            8 => {
                let (decoded, used) = inflate_raw(payload)?;
                if used != payload.len() {
                    return Err(format!("trailing DEFLATE bytes in zip entry {name}"));
                }
                decoded
            }
            other => return Err(format!("unsupported zip compression method {other}")),
        };
        if out.len() != info.uncompress_size as usize {
            return Err(format!("zip uncompressed size mismatch for {name}"));
        }
        if crc32(&out) != info.crc32 {
            return Err(format!("zip CRC-32 mismatch for {name}"));
        }
        Ok(out)
    }

    pub fn verify_all(&self) -> Result<(), String> {
        for entry in &self.entries {
            self.read(&entry.name)?;
        }
        Ok(())
    }
}
