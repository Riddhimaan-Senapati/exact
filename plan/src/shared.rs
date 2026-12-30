//! The two shared heap forms a [`Value`] holds: text ([`Str`]) and a list's
//! or a record's items ([`Items`]).
//!
//! Both are one thin pointer, the length kept in the allocation beside the
//! count, so a `Value` is 16 bytes: an 8-byte payload and its tag. A fat
//! `Rc<str>` or `Rc<[Value]>` carries its length in the pointer and makes
//! every value, and so every record field and list item, 24 bytes.
//!
//! The unsafe code is the dependencies' (`triomphe` for items, `arcstr` for
//! text: triomphe has no thin `str`); this crate keeps its ban. Each list
//! or record holds one additional word for the expanded size of its
//! immutable contents. This keeps measurements local to the allocation
//! without keeping values alive beyond their last use.

use crate::bytecode::{MAX_STRING, MAX_VALUE_DEPTH, MAX_VALUE_NODES};
use crate::Value;
use alloc::collections::BTreeMap;
use alloc::{string::String, vec::Vec};
use core::borrow::Borrow;
use core::cell::Cell;
use core::fmt;
use core::ops::Deref;

/// Shared UTF-8 text: one thin pointer, cloned by count.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Str(arcstr::ArcStr);

impl Str {
    /// Whether two are one allocation (equal text, then, but not only).
    #[inline]
    pub fn ptr_eq(a: &Str, b: &Str) -> bool {
        arcstr::ArcStr::ptr_eq(&a.0, &b.0)
    }

    /// The text.
    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// How many hold this allocation.
    pub fn strong_count(this: &Str) -> usize {
        arcstr::ArcStr::strong_count(&this.0).unwrap_or(usize::MAX)
    }
}

impl exact_num::Piece for Str {
    fn push_to(&self, out: &mut String) {
        out.push_str(self);
    }
}

impl Deref for Str {
    type Target = str;
    #[inline]
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for Str {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for Str {
    #[inline]
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Display for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

impl From<&str> for Str {
    #[inline]
    fn from(s: &str) -> Str {
        Str(arcstr::ArcStr::from(s))
    }
}

impl From<String> for Str {
    fn from(s: String) -> Str {
        Str::from(s.as_str())
    }
}

impl PartialEq<str> for Str {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

/// Text longer than [`InlineStr::CAP`] bytes inside a [`Value`]: opaque
/// outside this crate, so text is read only through [`Value::as_str`]
/// (LLP 1017.003 §"The value's text").
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct HeapStr(pub(crate) Str);

impl fmt::Debug for HeapStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.0.as_str(), f)
    }
}

/// Text of up to [`InlineStr::CAP`] bytes held inside a [`Value`], no
/// allocation: the length and the bytes. Opaque outside this crate, as
/// [`HeapStr`] is. Safe code: the bytes are UTF-8 by construction, and
/// reading them checks it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct InlineStr {
    len: u8,
    bytes: [u8; InlineStr::CAP],
}

impl InlineStr {
    /// The most bytes held inline: a `Value`'s 16 less its tag and this length.
    pub const CAP: usize = 14;

    /// `s` held inline, when it fits.
    #[inline]
    pub(crate) fn new(s: &str) -> Option<InlineStr> {
        let b = s.as_bytes();
        if b.len() > Self::CAP {
            return None;
        }
        let mut bytes = [0u8; Self::CAP];
        bytes[..b.len()].copy_from_slice(b);
        Some(InlineStr {
            len: b.len() as u8,
            bytes,
        })
    }

    /// The text's length in bytes.
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.len as usize
    }

    /// The raw UTF-8 bytes without re-running UTF-8 validation.
    #[inline]
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    /// Branchless FxHash over the canonical zero-padded inline storage.
    #[inline]
    pub(crate) fn hash(&self) -> u64 {
        use crate::value::mix;
        let lo = u64::from_le_bytes(self.bytes[..8].try_into().unwrap());
        let hi = u64::from_le_bytes(self.bytes[Self::CAP - 8..].try_into().unwrap());
        mix(mix(u64::from(self.len), lo), hi)
    }

    /// The text.
    #[inline]
    pub(crate) fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).expect("inline text is UTF-8 by construction")
    }
}

impl fmt::Debug for InlineStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

/// A list's or a record's items, shared: one thin pointer, cloned by count.
#[derive(Clone)]
pub struct Items(triomphe::ThinArc<Cell<u64>, Value>);

/// The counts used to bound a value built by an expression. Each
/// reference to a shared subtree contributes the subtree in full.
#[derive(Clone, Copy)]
pub struct Extent {
    nodes: u64,
    bytes: usize,
    depth: usize,
    nan: bool,
}

/// The first bound exceeded when measuring an expression value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Limit {
    /// Too many levels of nesting.
    Depth,
    /// Too many nodes or bytes of text.
    Size,
}

impl Extent {
    /// A list or record with no children.
    pub fn container() -> Self {
        Self {
            nodes: 1,
            bytes: 0,
            depth: 0,
            nan: false,
        }
    }

    /// Remaining node and text budgets for a valid container.
    pub fn remaining(&self) -> (u64, usize) {
        (MAX_VALUE_NODES - self.nodes, MAX_STRING - self.bytes)
    }

    /// Charge one occurrence of a child, including its level of nesting.
    pub fn add(&mut self, child: Self) -> Result<(), Limit> {
        self.nodes += child.nodes;
        self.bytes = self.bytes.saturating_add(child.bytes);
        self.depth = self.depth.max(child.depth + 1);
        self.nan |= child.nan;
        if self.depth > MAX_VALUE_DEPTH as usize {
            return Err(Limit::Depth);
        }
        if self.nodes > MAX_VALUE_NODES || self.bytes > MAX_STRING {
            return Err(Limit::Size);
        }
        Ok(())
    }

    // Zero means unmeasured. A container counts itself, and all three
    // limits are inclusive.
    fn pack(self) -> u64 {
        const {
            assert!(MAX_VALUE_NODES < 1 << 25);
            assert!(MAX_STRING < 1 << 27);
            assert!(MAX_VALUE_DEPTH < 1 << 7);
        }
        self.nodes
            | ((self.bytes as u64) << 25)
            | ((self.depth as u64) << 52)
            | ((self.nan as u64) << 59)
    }

    fn unpack(bits: u64) -> Self {
        Self {
            nodes: bits & ((1 << 25) - 1),
            bytes: ((bits >> 25) & ((1 << 27) - 1)) as usize,
            depth: ((bits >> 52) & 127) as usize,
            nan: bits >> 59 != 0,
        }
    }
}

impl Items {
    /// A measured container with no NaNs needs no normalization.
    pub fn known_without_nan(&self) -> bool {
        let bits = self.0.header.header.get();
        bits != 0 && !Extent::unpack(bits).nan
    }
}

impl Value {
    /// The expanded size of this value, counting every shared occurrence.
    pub fn extent(&self) -> Result<Extent, Limit> {
        // Cached subtrees can change which of two limits is encountered
        // first. Repeat a failed walk with only its own shared subtrees.
        self.measure(0, false, &mut None)
            .or_else(|_| self.measure(0, false, &mut Some(BTreeMap::new())))
    }

    fn measure(
        &self,
        level: usize,
        through_option: bool,
        retry: &mut Option<BTreeMap<usize, Extent>>,
    ) -> Result<Extent, Limit> {
        if level > MAX_VALUE_DEPTH as usize {
            return Err(Limit::Depth);
        }
        let mut out = Extent::container();
        match self {
            Value::Option(Some(inner)) => {
                out.nodes = 0;
                out.add(inner.measure(level + 1, true, retry)?)?;
            }
            Value::List(xs) | Value::Record(xs) => {
                let memo = &xs.0.header.header;
                if let Some(seen) = retry {
                    if let Some(size) = seen.get(&xs.addr()) {
                        return Ok(*size);
                    }
                } else if memo.get() != 0 {
                    return Ok(Extent::unpack(memo.get()));
                }
                if !xs.is_empty() && level == MAX_VALUE_DEPTH as usize {
                    return Err(Limit::Depth);
                }
                out.depth = usize::from(!xs.is_empty());
                for item in xs.iter() {
                    match item {
                        Value::Option(Some(_)) | Value::List(_) | Value::Record(_) => {
                            out.add(item.measure(level + 1, false, retry)?)?;
                            continue;
                        }
                        Value::Number(n) => out.nan |= n.is_nan(),
                        _ => {
                            out.bytes = out.bytes.saturating_add(item.text_len());
                            if out.bytes > MAX_STRING {
                                return Err(Limit::Size);
                            }
                        }
                    }
                    out.nodes += 1;
                    if out.nodes > MAX_VALUE_NODES {
                        return Err(Limit::Size);
                    }
                }
                if let Some(seen) = retry {
                    if level != 0
                        && out.nodes >= 64
                        && (through_option || Items::strong_count(xs) > 1)
                    {
                        seen.insert(xs.addr(), out);
                    }
                } else {
                    memo.set(out.pack());
                }
            }
            v => {
                out.bytes = v.text_len();
                out.nan = matches!(v, Value::Number(n) if n.is_nan());
            }
        }
        Ok(out)
    }
}

impl Items {
    /// Whether two are one allocation.
    #[inline]
    pub fn ptr_eq(a: &Items, b: &Items) -> bool {
        a.0.ptr() == b.0.ptr()
    }

    /// The allocation's address: an identity, for hashing what `ptr_eq`
    /// compares.
    #[inline]
    pub fn addr(&self) -> usize {
        self.0.ptr() as usize
    }

    /// How many hold this allocation.
    pub fn strong_count(this: &Items) -> usize {
        triomphe::ThinArc::strong_count(&this.0)
    }

    /// The items.
    #[inline]
    pub fn as_slice(&self) -> &[Value] {
        &self.0.slice
    }
}

impl Str {
    /// The allocation's address: an identity, for hashing what `ptr_eq`
    /// compares.
    #[inline]
    pub fn addr(&self) -> usize {
        self.0.as_ptr() as usize
    }
}

impl Deref for Items {
    type Target = [Value];
    #[inline]
    fn deref(&self) -> &[Value] {
        &self.0.slice
    }
}

impl AsRef<[Value]> for Items {
    #[inline]
    fn as_ref(&self) -> &[Value] {
        self
    }
}

impl Borrow<[Value]> for Items {
    #[inline]
    fn borrow(&self) -> &[Value] {
        self
    }
}

impl Default for Items {
    #[inline]
    fn default() -> Items {
        #[cfg(not(exact_core_no_std))]
        {
            std::thread_local! {
                static EMPTY: Items = Items::from(Vec::new());
            }
            EMPTY
                .try_with(Items::clone)
                .unwrap_or_else(|_| Items::from(Vec::new()))
        }
        #[cfg(exact_core_no_std)]
        {
            Items::from(Vec::new())
        }
    }
}

impl PartialEq for Items {
    #[inline]
    fn eq(&self, other: &Items) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl fmt::Debug for Items {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_slice(), f)
    }
}

impl From<Vec<Value>> for Items {
    #[inline]
    fn from(items: Vec<Value>) -> Items {
        Items(triomphe::ThinArc::from_header_and_iter(
            Cell::new(0),
            items.into_iter(),
        ))
    }
}

impl<const N: usize> From<[Value; N]> for Items {
    /// Fixed fields move straight into shared storage, without a heap vector.
    #[inline]
    fn from(items: [Value; N]) -> Items {
        Items(triomphe::ThinArc::from_header_and_iter(
            Cell::new(0),
            items.into_iter(),
        ))
    }
}

impl<'a> From<alloc::vec::Drain<'a, Value>> for Items {
    /// The drained values, moved in: no vector of their own.
    #[inline]
    fn from(items: alloc::vec::Drain<'a, Value>) -> Items {
        Items(triomphe::ThinArc::from_header_and_iter(Cell::new(0), items))
    }
}

impl From<&[Value]> for Items {
    fn from(items: &[Value]) -> Items {
        Items(triomphe::ThinArc::from_header_and_iter(
            Cell::new(0),
            items.iter().cloned(),
        ))
    }
}

impl FromIterator<Value> for Items {
    fn from_iter<I: IntoIterator<Item = Value>>(iter: I) -> Items {
        Items::from(iter.into_iter().collect::<Vec<Value>>())
    }
}

impl<'a> IntoIterator for &'a Items {
    type Item = &'a Value;
    type IntoIter = core::slice::Iter<'a, Value>;
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

#[cfg(test)]
mod tests {
    use super::{Items, Value};

    #[test]
    fn a_shared_child_is_measured_once_and_charged_at_every_use() {
        use crate::shared::Limit;
        let page = Value::list(vec![Value::str(&"x".repeat(4096)); 64]);
        let row = Value::record(vec![page.clone(), Value::some(page.clone())]);
        let full = Value::list(vec![row.clone(); 128]);
        let Value::List(items) = &page else {
            unreachable!()
        };
        assert!(!items.known_without_nan());
        assert_eq!(full.extent().unwrap().remaining().1, 0);
        assert!(items.known_without_nan());
        assert_eq!(
            Value::list(vec![row; 129]).extent().err(),
            Some(Limit::Size)
        );

        let mut nested = Value::record(vec![full, Value::Number(f64::NAN)]);
        let Value::Record(fields) = &nested else {
            unreachable!()
        };
        assert_eq!(nested.extent().unwrap().remaining().1, 0);
        assert!(!fields.known_without_nan());
        for _ in 0..59 {
            nested = Value::some(nested);
        }
        assert!(nested.extent().is_ok());
        assert_eq!(Value::some(nested).extent().err(), Some(Limit::Depth));
    }

    #[test]
    fn fixed_fields_preserve_order_encoding_and_shared_ownership() {
        fn check<const N: usize>() {
            let shared = Value::str("long enough to require shared storage");
            let fields: [Value; N] = std::array::from_fn(|i| match i % 8 {
                0 => Value::Number(-(i as f64)),
                1 => Value::Bool(i % 2 == 0),
                2 => Value::str("界é"),
                3 => shared.clone(),
                4 => Value::Unit,
                5 => Value::NONE,
                6 => Value::some(shared.clone()),
                _ => Value::list(vec![Value::Number(i as f64), shared.clone()]),
            });
            let expected = Value::record(fields.to_vec());
            let holders = shared.str_strong_count();
            let actual = Value::Record(Items::from(fields));
            assert_eq!(
                shared.str_strong_count(),
                holders,
                "moves fields without cloning"
            );
            assert_eq!(actual, expected);
            assert_eq!(actual.to_bytes(), expected.to_bytes());
            assert_eq!(Value::from_bytes(&actual.to_bytes()).unwrap(), expected);
            let clone = actual.clone();
            let (Value::Record(a), Value::Record(b)) = (&actual, &clone) else {
                unreachable!()
            };
            assert!(Items::ptr_eq(a, b));
            drop((clone, actual, expected));
            assert_eq!(shared.str_strong_count(), Some(1));
        }
        check::<0>();
        check::<1>();
        check::<9>();
        check::<64>();
        check::<1024>();
    }

    #[test]
    fn default_items_share_empty_storage_and_inline_hash_distinguishes_lengths() {
        let a = Items::default();
        let b = Items::default();
        assert!(a.is_empty() && b.is_empty());
        assert_eq!(a, b);
        #[cfg(not(exact_core_no_std))]
        assert!(Items::ptr_eq(&a, &b));

        // Trailing NULs occupy the same bytes as inline padding.
        let samples = [
            "",
            "\0",
            "\0\0",
            "a",
            "a\0",
            "12345678901234",
            "12345678901235",
        ];
        for (i, s) in samples.iter().enumerate() {
            let v1 = Value::str(s);
            let v2 = Value::str(s);
            assert_eq!(v1.str_identity(), v2.str_identity());
            assert_eq!(v1.str_identity().unwrap() & 1, 1);
            for (j, t) in samples.iter().enumerate() {
                if i != j {
                    assert_ne!(
                        v1.str_identity(),
                        Value::str(t).str_identity(),
                        "{s:?} vs {t:?}"
                    );
                }
            }
        }
    }
}
