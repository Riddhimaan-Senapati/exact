//! A stable sort whose code is compiled once. The standard library's sorts are
//! compiled again for every element type and comparison, at 2 to 12 KB each. These share one
//! body and add two short functions for a type, at the cost of an indirect call for each
//! comparison. Use the standard sort on a path whose measured cost needs it (LLP 1277 D5).
use alloc::collections::{BTreeMap, BTreeSet};
use core::cmp::Ordering;

/// Collects a map by insertion. `collect` sorts the entries first, and that sort is compiled
/// again for every entry type, about 4 KB each.
pub fn small_map<K: Ord, V>(entries: impl IntoIterator<Item = (K, V)>) -> BTreeMap<K, V> {
    let mut map = BTreeMap::new();
    for (key, value) in entries {
        map.insert(key, value);
    }
    map
}

/// Collects a set by insertion, as [`small_map`] does a map.
pub fn small_set<K: Ord>(entries: impl IntoIterator<Item = K>) -> BTreeSet<K> {
    let mut set = BTreeSet::new();
    for key in entries {
        set.insert(key);
    }
    set
}

pub trait SmallSort<T> {
    /// Sorts in ascending order. Equal elements keep their order.
    fn small_sort(&mut self)
    where
        T: Ord;
    fn small_sort_by(&mut self, compare: impl FnMut(&T, &T) -> Ordering);
    fn small_sort_by_key<K: Ord>(&mut self, key: impl FnMut(&T) -> K);
}

impl<T> SmallSort<T> for [T] {
    fn small_sort(&mut self)
    where
        T: Ord,
    {
        order(&mut Slice(self, |a: &T, b: &T| a < b));
    }

    fn small_sort_by(&mut self, mut compare: impl FnMut(&T, &T) -> Ordering) {
        order(&mut Slice(self, |a: &T, b: &T| compare(a, b).is_lt()));
    }

    fn small_sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&T) -> K) {
        order(&mut Slice(self, |a: &T, b: &T| key(a) < key(b)));
    }
}

/// The part of a sort that depends on its element type.
trait Elements {
    fn len(&self) -> usize;
    fn less(&mut self, a: usize, b: usize) -> bool;
    fn swap(&mut self, a: usize, b: usize);
}

struct Slice<'a, T, F>(&'a mut [T], F);

impl<T, F: FnMut(&T, &T) -> bool> Elements for Slice<'_, T, F> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn less(&mut self, a: usize, b: usize) -> bool {
        (self.1)(&self.0[a], &self.0[b])
    }
    fn swap(&mut self, a: usize, b: usize) {
        self.0.swap(a, b);
    }
}

#[inline(never)]
fn order(v: &mut dyn Elements) {
    let len = v.len();
    let Some(first) = (1..len).find(|&i| v.less(i, i - 1)) else {
        return;
    };
    if len <= 16 {
        // The search has compared `first` with the element before it.
        let mut known = true;
        for i in first..len {
            let mut at = i;
            while at > 0 && (core::mem::take(&mut known) || v.less(at, at - 1)) {
                v.swap(at, at - 1);
                at -= 1;
            }
        }
        return;
    }
    // The merges move places, not elements. They begin with the runs already in order, so a
    // few elements out of place cost a few passes. One allocation holds the places, the
    // places of the next pass and the end of each run.
    let mut buffers = alloc::vec![0; len * 2 + len.div_ceil(2)];
    let (mut from, rest) = buffers.split_at_mut(len);
    let (mut into, ends) = rest.split_at_mut(len);
    for (at, place) in from.iter_mut().enumerate() {
        *place = at;
    }
    // Each run except the last holds at least two places. Reverse only
    // strict descents so equal elements keep their original order.
    let (mut runs, mut start, mut end) = (0, 0, first);
    loop {
        if end < len && end == start + 1 {
            end += 1;
            while end < len && v.less(end, end - 1) {
                end += 1;
            }
            from[start..end].reverse();
        }
        ends[runs] = end;
        runs += 1;
        if end == len {
            break;
        }
        start = end;
        end += 1;
        while end < len && !v.less(end, end - 1) {
            end += 1;
        }
    }
    while runs > 1 {
        let (mut start, mut merged) = (0, 0);
        for pair in (0..runs).step_by(2) {
            let (middle, end) = (ends[pair], ends[(pair + 1).min(runs - 1)]);
            merge(
                v,
                &from[start..middle],
                &from[middle..end],
                &mut into[start..end],
            );
            ends[merged] = end;
            merged += 1;
            start = end;
        }
        core::mem::swap(&mut from, &mut into);
        runs = merged;
    }
    // Each cycle of the permutation is followed once, and `from` marks what is in place.
    for start in 0..len {
        let mut at = start;
        loop {
            let next = core::mem::replace(&mut from[at], at);
            if next == start {
                break;
            }
            v.swap(at, next);
            at = next;
        }
    }
}

fn merge<'a>(
    v: &mut dyn Elements,
    mut left: &'a [usize],
    mut right: &'a [usize],
    mut dest: &mut [usize],
) {
    while let (Some(&a), Some(&b)) = (left.first(), right.first()) {
        let right_first = v.less(b, a);
        let next = if right_first { &mut right } else { &mut left };
        // Probe once per eight places, then double the span while its last
        // place still precedes the other run. The left run wins ties.
        let mut n = 1;
        if next.len().is_multiple_of(8) {
            let mut span = 8;
            while span <= next.len() {
                let last = next[span - 1];
                let ahead = if right_first {
                    v.less(last, a)
                } else {
                    !v.less(b, last)
                };
                if !ahead {
                    break;
                }
                n = span;
                span *= 2;
            }
        }
        if n == 1 {
            dest[0] = next[0];
        } else {
            dest[..n].copy_from_slice(&next[..n]);
        }
        dest = &mut dest[n..];
        *next = &next[n..];
    }
    dest.copy_from_slice(if left.is_empty() { right } else { left });
}
