//! Share unchanged parts of a list across two app replies.

use super::{Items, PlanError, Pool, Reader, Value};
use alloc::{boxed::Box, string::String, vec::Vec};

const GROUP: usize = 64;
const MAX_BYTES: usize = 1024 * 1024;

/// Decode successive unpaged app replies. Keep at most one list from
/// the preceding reply. Page decoding always charges its own budgets.
#[derive(Default)]
pub struct ReplyDecoder(Option<Box<List>>);

struct List {
    bytes: Vec<u8>,
    groups: Vec<Group>,
    depth: u32,
    items: Items,
    // Keep the text only after the same list appears in two replies.
    json: Option<String>,
}

struct Group {
    start: usize,
    end: usize,
    children: u64,
}

impl ReplyDecoder {
    /// Decode exactly one value. A malformed reply also releases the last list.
    pub fn decode(&mut self, bytes: &[u8]) -> Result<Value, PlanError> {
        let result = Value::decode_one::<true, _>(bytes, Value::unbounded, Some(self));
        if result.is_err() {
            self.0 = None;
        }
        result
    }

    /// Write the whole reply, including fields around a list that stayed the same.
    pub fn write_json(&mut self, value: &Value, out: &mut String) {
        let Some((held, json)) = self
            .0
            .as_mut()
            .and_then(|list| Some((&list.items, list.json.as_mut()?)))
        else {
            return super::untyped_json(value, out);
        };
        super::write_json(value, out, &mut |items, out| {
            if !Items::ptr_eq(items, held) {
                return false;
            }
            if json.is_empty() {
                let start = out.len();
                super::untyped_json(&Value::List(items.clone()), out);
                if out.len() - start <= MAX_BYTES {
                    json.push_str(&out[start..]);
                }
            } else {
                out.push_str(json);
            }
            true
        });
    }

    /// Discard all data at a session boundary.
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// Release a list when the caller no longer holds its answer.
    /// Return whether a list remains for the next reply.
    pub fn release_unused(&mut self) -> bool {
        self.0.take_if(|old| Items::strong_count(&old.items) == 1);
        self.0.is_some()
    }

    pub(super) fn list<const REUSE: bool, E: From<PlanError>>(
        &mut self,
        r: &mut Reader<'_>,
        n: usize,
        depth: u32,
        pool: &mut Pool<'_, REUSE>,
        charge: &mut impl FnMut(u64, usize) -> Result<(), E>,
    ) -> Result<Value, E> {
        // The count is already checked. Reusing the children deeper
        // could exceed the nesting limit.
        let mut old = self
            .0
            .as_mut()
            .filter(|old| depth <= old.depth && n == old.items.len());
        let mut start = r.clone();
        if let Some(old) = old.as_deref_mut() {
            if consume(r, &old.bytes) {
                old.json.get_or_insert_default();
                pool.unique = true;
                return Ok(Value::List(old.items.clone()));
            }
        }
        let mut groups = Vec::with_capacity(n.div_ceil(GROUP));
        let mut items = Vec::with_capacity(n.min(crate::bytes::RESERVE));
        let mut children = n as u64;
        for first in (0..n).step_by(GROUP) {
            let end = (first + GROUP).min(n);
            let pos = r.position() - start.position();
            let matched = old.as_deref().and_then(|old| {
                let group = &old.groups[first / GROUP];
                consume(r, &old.bytes[group.start..group.end])
                    .then(|| (&old.items[first..end], group.children))
            });
            let count = if let Some((part, count)) = matched {
                items.extend_from_slice(part);
                count
            } else {
                let before = pool.children;
                for _ in first..end {
                    items.push(Value::decode_depth(r, depth + 1, pool, charge)?);
                }
                pool.children - before
            };
            children += count;
            groups.push(Group {
                start: pos,
                end: r.position() - start.position(),
                children: count,
            });
        }
        let len = r.position() - start.position();
        let items = Items::from(items);
        self.0 = (len <= MAX_BYTES && children <= 128 * 1024).then(|| {
            Box::new(List {
                bytes: start.bytes(len).expect("decoded list").to_vec(),
                groups,
                depth,
                items: items.clone(),
                json: None,
            })
        });
        pool.unique = true;
        Ok(Value::List(items))
    }
}

// Advance only on an exact match. Each group starts and ends on an
// item boundary established by a successful decode at the same count.
fn consume(r: &mut Reader<'_>, bytes: &[u8]) -> bool {
    let mut probe = r.clone();
    if probe.bytes(bytes.len()).ok() != Some(bytes) {
        return false;
    }
    *r = probe;
    true
}
