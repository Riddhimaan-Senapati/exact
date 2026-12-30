//! A shared value contributes its full extent at each occurrence.
use super::{Trap, Value};
use alloc::collections::BTreeMap;
use exact_plan::bytecode::{MAX_STRING, MAX_VALUE_DEPTH, MAX_VALUE_NODES};
use exact_plan::Items;

#[derive(Clone, Copy)]
pub struct Size {
    nodes: u64,
    bytes: usize,
    depth: usize,
}
impl Size {
    pub fn container() -> Self {
        Self {
            nodes: 1,
            bytes: 0,
            depth: 0,
        }
    }
    pub fn remaining(&self) -> (u64, usize) {
        (MAX_VALUE_NODES - self.nodes, MAX_STRING - self.bytes)
    }
    pub fn add_value(&mut self, child: &Value, pc: usize) -> Result<(), Trap> {
        Sizes::default().charge(self, child, pc)
    }
    pub fn add(&mut self, child: Size, pc: usize) -> Result<(), Trap> {
        self.nodes += child.nodes;
        self.bytes = self.bytes.saturating_add(child.bytes);
        self.depth = self.depth.max(child.depth + 1);
        if self.depth > MAX_VALUE_DEPTH as usize {
            return Err(Trap::ValueTooDeep { pc });
        }
        if self.nodes > MAX_VALUE_NODES || self.bytes > MAX_STRING {
            return Err(Trap::ValueTooLarge { pc });
        }
        Ok(())
    }
}
fn scalar(v: &Value) -> Size {
    Size {
        nodes: 1,
        bytes: v.text_len(),
        depth: 0,
    }
}

const SHARE_AT: u64 = 64;

// Count a field and its scalar children by arity. Leave the caller's
// total unchanged when a field needs the recursive walk.
fn charge_shallow(mut size: Size, field: &Value) -> Option<Size> {
    size.depth = size.depth.max(1);
    size.nodes += 1;
    let children = match field {
        Value::List(xs) | Value::Record(xs) => {
            if xs.len() as u64 + 1 >= SHARE_AT {
                return None;
            }
            size.nodes += xs.len() as u64;
            xs.as_slice()
        }
        // Some adds depth, but only its payload contributes a node.
        Value::Option(Some(v)) => core::slice::from_ref(v.as_ref()),
        _ => {
            size.bytes = size.bytes.saturating_add(field.text_len());
            return Some(size);
        }
    };
    for child in children {
        size.depth = 2;
        match child {
            Value::Option(Some(_)) | Value::List(_) | Value::Record(_) => return None,
            _ => size.bytes = size.bytes.saturating_add(child.text_len()),
        }
    }
    Some(size)
}

/// Keep the largest shared container measured during one evaluation.
/// Holding the allocation prevents a later value from reusing its address.
#[derive(Default)]
pub(super) struct Sizes {
    largest: Option<(Items, Size)>,
}

impl Sizes {
    pub(super) fn check(&mut self, value: &Value, pc: usize) -> Result<(), Trap> {
        self.size(value, pc).map(|_| ())
    }
    pub(super) fn charge(
        &mut self,
        total: &mut Size,
        value: &Value,
        pc: usize,
    ) -> Result<(), Trap> {
        total.add(self.size(value, pc)?, pc)
    }
    fn size(&mut self, value: &Value, pc: usize) -> Result<Size, Trap> {
        match value {
            Value::Option(Some(_)) | Value::List(_) | Value::Record(_) => {
                let warm = self.largest.is_some();
                let result = self.measure(value, 0, false, &mut BTreeMap::new(), pc);
                // A hit can skip entries in the local map. If two limits
                // fail, the original walk determines which one to report.
                if warm && result.is_err() {
                    self.largest = None;
                    return self.measure(value, 0, false, &mut BTreeMap::new(), pc);
                }
                result
            }
            v => Ok(scalar(v)),
        }
    }
    fn measure(
        &mut self,
        v: &Value,
        level: usize,
        through_option: bool,
        seen: &mut BTreeMap<usize, Size>,
        pc: usize,
    ) -> Result<Size, Trap> {
        if level > MAX_VALUE_DEPTH as usize {
            return Err(Trap::ValueTooDeep { pc });
        }
        let mut out = Size::container();
        match v {
            Value::Option(Some(inner)) => {
                out.nodes = 0;
                out.add(self.measure(inner, level + 1, true, seen, pc)?, pc)?;
            }
            Value::List(xs) | Value::Record(xs) => {
                if let Some((held, size)) = &self.largest {
                    if Items::ptr_eq(held, xs) && level + size.depth <= MAX_VALUE_DEPTH as usize {
                        return Ok(*size);
                    }
                }
                if let Some(size) = seen.get(&xs.addr()) {
                    return Ok(*size);
                }
                if !xs.is_empty() && level == MAX_VALUE_DEPTH as usize {
                    return Err(Trap::ValueTooDeep { pc });
                }
                let mut fields = xs.as_slice();
                if fields.len() < SHARE_AT as usize && level + 2 <= MAX_VALUE_DEPTH as usize {
                    while let Some((first, rest)) = fields.split_first() {
                        let Some(more) = charge_shallow(out, first) else {
                            break;
                        };
                        out = more;
                        fields = rest;
                    }
                    // Report an oversized prefix before descending into a later field.
                    if out.nodes > MAX_VALUE_NODES || out.bytes > MAX_STRING {
                        return Err(Trap::ValueTooLarge { pc });
                    }
                }
                for item in fields {
                    let child = match item {
                        Value::Option(Some(_)) | Value::List(_) | Value::Record(_) => {
                            self.measure(item, level + 1, false, seen, pc)?
                        }
                        v => scalar(v),
                    };
                    out.add(child, pc)?;
                }
                // A repeated parent reuses its own size. An option can share
                // its contents without increasing the child's reference count.
                if out.nodes >= SHARE_AT && (through_option || Items::strong_count(xs) > 1) {
                    if self
                        .largest
                        .as_ref()
                        .is_none_or(|(_, old)| old.nodes < out.nodes)
                    {
                        self.largest = Some((xs.clone(), out));
                    }
                    if level != 0 {
                        seen.insert(xs.addr(), out);
                    }
                }
            }
            v => out.bytes = v.text_len(),
        }
        Ok(out)
    }
}
