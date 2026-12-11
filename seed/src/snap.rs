//! A compact binary encoding of in-memory compiler state, for the checked
//! base library cache (`crate::base_cache`).
//!
//! The format is the derive's field order with no field names and no
//! schema: a reader and a writer agree only because they are the same
//! compiler binary, which the cache key pins. Integers are LEB128 (signed
//! ones zig-zagged), strings and sequences are length-prefixed, and an
//! enum is its variant index followed by the variant's fields.
//!
//! Shared `Arc`/`Rc` values are written once and referenced by index after
//! that, so a decoded value keeps the sharing (and the `ptr_eq` identity)
//! the encoded one had. Interned names and source positions are written as
//! their spelling and `(line, column)` and re-interned on read: their
//! handles are process-local table indices.
//!
//! Decoding never panics on bad input. A wrong tag, an out-of-range length
//! or invalid UTF-8 is a [`SnapError`], and the cache treats any error as a
//! miss.

use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hash};
use std::rc::Rc;
use std::sync::Arc;

pub(crate) use cinch_seed_macros::Snap;

/// Why a snapshot did not decode.
#[derive(Debug)]
pub struct SnapError(pub String);

impl SnapError {
    pub fn tag(ty: &str, tag: u32) -> SnapError {
        SnapError(format!("unknown variant {tag} for `{ty}`"))
    }
}

impl std::fmt::Display for SnapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type SnapResult<T> = std::result::Result<T, SnapError>;

/// Encoding state: the output bytes, the shared allocations already
/// written (by address), and why the value cannot be carried, if a part of
/// it refused.
#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
    shared: HashMap<usize, u32>,
    refused: Option<&'static str>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer::default()
    }

    /// The encoded bytes, or the reason a part of the value cannot be
    /// encoded (a process-local resource such as a file mapping).
    pub fn finish(self) -> std::result::Result<Vec<u8>, &'static str> {
        match self.refused {
            Some(reason) => Err(reason),
            None => Ok(self.buf),
        }
    }

    /// Mark the value as not encodable; [`Writer::finish`] reports it.
    pub fn refuse(&mut self, reason: &'static str) {
        self.refused.get_or_insert(reason);
    }

    pub fn tag(&mut self, tag: u32) {
        self.uint(u64::from(tag));
    }

    pub fn uint(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.buf.push(byte);
                return;
            }
            self.buf.push(byte | 0x80);
        }
    }

    pub fn int(&mut self, v: i64) {
        self.uint(((v << 1) ^ (v >> 63)) as u64);
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.uint(bytes.len() as u64);
        self.buf.extend_from_slice(bytes);
    }

    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    /// Write a shared allocation once: a back reference when `addr` was
    /// written before, otherwise a marker and the value itself.
    fn shared(&mut self, addr: usize, write: impl FnOnce(&mut Writer)) {
        if let Some(&index) = self.shared.get(&addr) {
            self.uint(u64::from(index) + 1);
            return;
        }
        self.uint(0);
        write(self);
        // Indices are assigned after the value, so nested shared values
        // number first on both sides.
        let index = self.shared.len() as u32;
        self.shared.insert(addr, index);
    }
}

/// Decoding state: the input, the read position, and the shared values
/// decoded so far, in the writer's numbering.
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    shared: Vec<Box<dyn Any>>,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader { buf, pos: 0, shared: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.pos == self.buf.len()
    }

    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn byte(&mut self) -> SnapResult<u8> {
        let b = *self
            .buf
            .get(self.pos)
            .ok_or_else(|| SnapError("truncated snapshot".into()))?;
        self.pos += 1;
        Ok(b)
    }

    pub fn tag(&mut self) -> SnapResult<u32> {
        u32::try_from(self.uint()?).map_err(|_| SnapError("variant tag out of range".into()))
    }

    pub fn uint(&mut self) -> SnapResult<u64> {
        let mut v: u64 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.byte()?;
            if shift >= 64 {
                return Err(SnapError("integer overflows 64 bits".into()));
            }
            v |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
        }
    }

    pub fn int(&mut self) -> SnapResult<i64> {
        let v = self.uint()?;
        Ok(((v >> 1) as i64) ^ -((v & 1) as i64))
    }

    /// A length prefix, refused when it claims more elements than there are
    /// bytes left (every element this format writes takes at least one
    /// byte, except a zero-sized one, which none of the encoded types use).
    pub fn len(&mut self) -> SnapResult<usize> {
        let n = self.uint()?;
        if n > self.remaining() as u64 {
            return Err(SnapError(format!("length {n} exceeds the remaining input")));
        }
        Ok(n as usize)
    }

    pub fn bytes(&mut self) -> SnapResult<&'a [u8]> {
        let n = self.len()?;
        let out = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }

    pub fn str(&mut self) -> SnapResult<&'a str> {
        std::str::from_utf8(self.bytes()?).map_err(|_| SnapError("invalid UTF-8".into()))
    }

    /// Read a shared allocation: a back reference to one decoded earlier,
    /// or a fresh value that later references may name.
    fn shared<T: Clone + 'static>(
        &mut self,
        read: impl FnOnce(&mut Reader<'a>) -> SnapResult<T>,
    ) -> SnapResult<T> {
        let marker = self.uint()?;
        if marker == 0 {
            let value = read(self)?;
            self.shared.push(Box::new(value.clone()));
            return Ok(value);
        }
        let index = (marker - 1) as usize;
        self.shared
            .get(index)
            .and_then(|b| b.downcast_ref::<T>())
            .cloned()
            .ok_or_else(|| SnapError(format!("bad shared reference {index}")))
    }
}

/// A value the snapshot can write and read back.
pub trait Snap: Sized {
    fn put(&self, w: &mut Writer);
    fn get(r: &mut Reader<'_>) -> SnapResult<Self>;
}

/// Encode one value, or say why it cannot be encoded.
pub fn encode<T: Snap>(value: &T) -> std::result::Result<Vec<u8>, &'static str> {
    let mut w = Writer::new();
    value.put(&mut w);
    w.finish()
}

/// Decode one value, refusing trailing bytes.
pub fn decode<T: Snap>(bytes: &[u8]) -> SnapResult<T> {
    let mut r = Reader::new(bytes);
    let value = T::get(&mut r)?;
    if !r.is_empty() {
        return Err(SnapError("trailing bytes after the snapshot".into()));
    }
    Ok(value)
}

macro_rules! snap_uint {
    ($($t:ty),*) => {$(
        impl Snap for $t {
            fn put(&self, w: &mut Writer) { w.uint(*self as u64); }
            fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
                <$t>::try_from(r.uint()?).map_err(|_| SnapError(concat!(stringify!($t), " out of range").into()))
            }
        }
    )*};
}
snap_uint!(u16, u32, u64, usize);

macro_rules! snap_int {
    ($($t:ty),*) => {$(
        impl Snap for $t {
            fn put(&self, w: &mut Writer) { w.int(*self as i64); }
            fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
                <$t>::try_from(r.int()?).map_err(|_| SnapError(concat!(stringify!($t), " out of range").into()))
            }
        }
    )*};
}
snap_int!(i8, i16, i32, i64, isize);

impl Snap for u8 {
    fn put(&self, w: &mut Writer) {
        w.buf.push(*self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        r.byte()
    }
}

impl Snap for u128 {
    fn put(&self, w: &mut Writer) {
        w.buf.extend_from_slice(&self.to_le_bytes());
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let mut b = [0u8; 16];
        for slot in &mut b {
            *slot = r.byte()?;
        }
        Ok(u128::from_le_bytes(b))
    }
}

impl Snap for i128 {
    fn put(&self, w: &mut Writer) {
        (*self as u128).put(w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(u128::get(r)? as i128)
    }
}

impl Snap for bool {
    fn put(&self, w: &mut Writer) {
        w.buf.push(u8::from(*self));
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        match r.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            b => Err(SnapError(format!("bad bool byte {b}"))),
        }
    }
}

impl Snap for char {
    fn put(&self, w: &mut Writer) {
        w.uint(u64::from(*self as u32));
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let v = u32::get(r)?;
        char::from_u32(v).ok_or_else(|| SnapError(format!("bad char {v}")))
    }
}

impl Snap for f32 {
    fn put(&self, w: &mut Writer) {
        w.uint(u64::from(self.to_bits()));
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(f32::from_bits(u32::get(r)?))
    }
}

impl Snap for f64 {
    fn put(&self, w: &mut Writer) {
        w.uint(self.to_bits());
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(f64::from_bits(r.uint()?))
    }
}

impl Snap for () {
    fn put(&self, _: &mut Writer) {}
    fn get(_: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(())
    }
}

impl Snap for String {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(r.str()?.to_owned())
    }
}

impl Snap for Box<str> {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(r.str()?.into())
    }
}

impl Snap for Arc<str> {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(r.str()?.into())
    }
}

impl Snap for Rc<str> {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(r.str()?.into())
    }
}

/// A `&'static str` in checker state names a compiler literal. It reads
/// back as the name table's canonical copy, which is write-once and shared
/// by every handle with that spelling.
impl Snap for &'static str {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(crate::intern::intern(r.str()?).as_str())
    }
}

impl Snap for std::path::PathBuf {
    fn put(&self, w: &mut Writer) {
        w.bytes(self.as_os_str().as_encoded_bytes());
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(std::path::PathBuf::from(r.str()?))
    }
}

impl<T: Snap> Snap for Option<T> {
    fn put(&self, w: &mut Writer) {
        match self {
            None => w.buf.push(0),
            Some(v) => {
                w.buf.push(1);
                v.put(w);
            }
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        match r.byte()? {
            0 => Ok(None),
            1 => Ok(Some(T::get(r)?)),
            b => Err(SnapError(format!("bad option byte {b}"))),
        }
    }
}

impl<T: Snap, E: Snap> Snap for Result<T, E> {
    fn put(&self, w: &mut Writer) {
        match self {
            Ok(v) => {
                w.buf.push(0);
                v.put(w);
            }
            Err(e) => {
                w.buf.push(1);
                e.put(w);
            }
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        match r.byte()? {
            0 => Ok(Ok(T::get(r)?)),
            1 => Ok(Err(E::get(r)?)),
            b => Err(SnapError(format!("bad result byte {b}"))),
        }
    }
}

impl<T: Snap> Snap for Box<T> {
    fn put(&self, w: &mut Writer) {
        (**self).put(w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(Box::new(T::get(r)?))
    }
}

impl<T: Snap + 'static> Snap for Arc<T> {
    fn put(&self, w: &mut Writer) {
        w.shared(Arc::as_ptr(self) as *const () as usize, |w| (**self).put(w));
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        r.shared(|r| Ok(Arc::new(T::get(r)?)))
    }
}

impl<T: Snap + 'static> Snap for Rc<T> {
    fn put(&self, w: &mut Writer) {
        w.shared(Rc::as_ptr(self) as *const () as usize, |w| (**self).put(w));
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        r.shared(|r| Ok(Rc::new(T::get(r)?)))
    }
}

impl<T: Snap> Snap for Arc<[T]> {
    fn put(&self, w: &mut Writer) {
        put_seq(self.iter(), self.len(), w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(Vec::<T>::get(r)?.into())
    }
}

impl<T: Snap> Snap for Box<[T]> {
    fn put(&self, w: &mut Writer) {
        put_seq(self.iter(), self.len(), w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(Vec::<T>::get(r)?.into_boxed_slice())
    }
}

impl<T: Snap + Copy> Snap for Cell<T> {
    fn put(&self, w: &mut Writer) {
        self.get().put(w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(Cell::new(T::get(r)?))
    }
}

impl<T: Snap> Snap for RefCell<T> {
    fn put(&self, w: &mut Writer) {
        self.borrow().put(w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(RefCell::new(T::get(r)?))
    }
}

impl<T: Snap> Snap for OnceCell<T> {
    fn put(&self, w: &mut Writer) {
        match self.get() {
            None => w.buf.push(0),
            Some(v) => {
                w.buf.push(1);
                v.put(w);
            }
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let cell = OnceCell::new();
        if let Some(v) = Option::<T>::get(r)? {
            let _ = cell.set(v);
        }
        Ok(cell)
    }
}

impl<T: Snap> Snap for std::sync::OnceLock<T> {
    fn put(&self, w: &mut Writer) {
        match self.get() {
            None => w.buf.push(0),
            Some(v) => {
                w.buf.push(1);
                v.put(w);
            }
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let cell = std::sync::OnceLock::new();
        if let Some(v) = Option::<T>::get(r)? {
            let _ = cell.set(v);
        }
        Ok(cell)
    }
}

impl<T: Snap> Snap for std::sync::Mutex<T> {
    fn put(&self, w: &mut Writer) {
        self.lock().unwrap_or_else(|e| e.into_inner()).put(w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(std::sync::Mutex::new(T::get(r)?))
    }
}

impl<T: Snap> Snap for std::ops::Range<T> {
    fn put(&self, w: &mut Writer) {
        self.start.put(w);
        self.end.put(w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(T::get(r)?..T::get(r)?)
    }
}

impl<T> Snap for std::marker::PhantomData<T> {
    fn put(&self, _: &mut Writer) {}
    fn get(_: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(std::marker::PhantomData)
    }
}

fn put_seq<'a, T: Snap + 'a>(items: impl Iterator<Item = &'a T>, len: usize, w: &mut Writer) {
    w.uint(len as u64);
    for item in items {
        item.put(w);
    }
}

impl<T: Snap> Snap for Vec<T> {
    fn put(&self, w: &mut Writer) {
        put_seq(self.iter(), self.len(), w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let n = r.len()?;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(T::get(r)?);
        }
        Ok(out)
    }
}

impl<T: Snap> Snap for VecDeque<T> {
    fn put(&self, w: &mut Writer) {
        put_seq(self.iter(), self.len(), w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(Vec::<T>::get(r)?.into())
    }
}

impl<T: Snap, const N: usize> Snap for [T; N] {
    fn put(&self, w: &mut Writer) {
        for item in self {
            item.put(w);
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let mut out = Vec::with_capacity(N);
        for _ in 0..N {
            out.push(T::get(r)?);
        }
        out.try_into().map_err(|_| SnapError("array length".into()))
    }
}

/// The order a hash container is written in: by each key's own encoding,
/// so the bytes do not depend on this process's hash seed. Keys are
/// encoded apart from the stream (shared values in a key are written in
/// full there), which only decides the order.
fn sorted_by_key<'a, K: Snap, T>(items: impl Iterator<Item = (&'a K, T)>) -> Vec<T>
where
    K: 'a,
{
    let mut keyed: Vec<(Vec<u8>, T)> = items
        .map(|(k, t)| {
            let mut scratch = Writer::new();
            k.put(&mut scratch);
            (scratch.buf, t)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, t)| t).collect()
}

impl<K: Snap + Eq + Hash, V: Snap, S: BuildHasher + Default> Snap for HashMap<K, V, S> {
    fn put(&self, w: &mut Writer) {
        w.uint(self.len() as u64);
        for (k, v) in sorted_by_key(self.iter().map(|(k, v)| (k, (k, v)))) {
            k.put(w);
            v.put(w);
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let n = r.len()?;
        let mut out = HashMap::with_capacity_and_hasher(n, S::default());
        for _ in 0..n {
            let k = K::get(r)?;
            let v = V::get(r)?;
            out.insert(k, v);
        }
        Ok(out)
    }
}

impl<K: Snap + Eq + Hash, S: BuildHasher + Default> Snap for HashSet<K, S> {
    fn put(&self, w: &mut Writer) {
        w.uint(self.len() as u64);
        for k in sorted_by_key(self.iter().map(|k| (k, k))) {
            k.put(w);
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let n = r.len()?;
        let mut out = HashSet::with_capacity_and_hasher(n, S::default());
        for _ in 0..n {
            out.insert(K::get(r)?);
        }
        Ok(out)
    }
}

impl<K: Snap + Ord, V: Snap> Snap for BTreeMap<K, V> {
    fn put(&self, w: &mut Writer) {
        w.uint(self.len() as u64);
        for (k, v) in self {
            k.put(w);
            v.put(w);
        }
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let n = r.len()?;
        let mut out = BTreeMap::new();
        for _ in 0..n {
            let k = K::get(r)?;
            let v = V::get(r)?;
            out.insert(k, v);
        }
        Ok(out)
    }
}

impl<K: Snap + Ord> Snap for BTreeSet<K> {
    fn put(&self, w: &mut Writer) {
        put_seq(self.iter(), self.len(), w);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let n = r.len()?;
        let mut out = BTreeSet::new();
        for _ in 0..n {
            out.insert(K::get(r)?);
        }
        Ok(out)
    }
}

macro_rules! snap_tuple {
    ($($n:ident),+) => {
        impl<$($n: Snap),+> Snap for ($($n,)+) {
            #[allow(non_snake_case)]
            fn put(&self, w: &mut Writer) {
                let ($($n,)+) = self;
                $($n.put(w);)+
            }
            fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
                Ok(($($n::get(r)?,)+))
            }
        }
    };
}
snap_tuple!(A);
snap_tuple!(A, B);
snap_tuple!(A, B, C);
snap_tuple!(A, B, C, D);
snap_tuple!(A, B, C, D, E);
snap_tuple!(A, B, C, D, E, F);
snap_tuple!(A, B, C, D, E, F, G);
snap_tuple!(A, B, C, D, E, F, G, H);

impl Snap for crate::lexer::Span {
    /// A position is written as its `(line, column)`: the handle is an
    /// index into this process's span table.
    fn put(&self, w: &mut Writer) {
        w.uint(u64::from(self.line()));
        w.uint(u64::from(self.col()));
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        let line = u32::get(r)?;
        let col = u32::get(r)?;
        Ok(crate::lexer::Span::new(line, col))
    }
}

impl Snap for crate::intern::Interned {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(crate::intern::intern(r.str()?))
    }
}

impl Snap for crate::core::InternedStr {
    fn put(&self, w: &mut Writer) {
        w.str(self);
    }
    fn get(r: &mut Reader<'_>) -> SnapResult<Self> {
        Ok(crate::core::InternedStr::intern(r.str()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Snap, Debug, PartialEq, Clone)]
    enum Tree {
        Leaf(i64),
        Node { left: Box<Tree>, right: Box<Tree>, label: String },
    }

    #[test]
    fn values_round_trip_and_bad_input_is_an_error() {
        let tree = Tree::Node {
            left: Box::new(Tree::Leaf(-7)),
            right: Box::new(Tree::Leaf(i64::MAX)),
            label: "n".into(),
        };
        let shared = Arc::new(tree.clone());
        let value = (vec![Arc::clone(&shared), Arc::clone(&shared)], Some(3u32), 'x');
        let bytes = encode(&value).unwrap();
        let back: (Vec<Arc<Tree>>, Option<u32>, char) = decode(&bytes).unwrap();
        assert_eq!(*back.0[0], tree);
        assert!(Arc::ptr_eq(&back.0[0], &back.0[1]));
        assert_eq!((back.1, back.2), (Some(3), 'x'));
        for cut in 0..bytes.len() {
            assert!(decode::<(Vec<Arc<Tree>>, Option<u32>, char)>(&bytes[..cut]).is_err());
        }
    }
}
