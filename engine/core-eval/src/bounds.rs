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
        self.check(pc)
    }
    fn check(&self, pc: usize) -> Result<(), Trap> {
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
                let child = match inner.as_ref() {
                    Value::Option(Some(_)) | Value::List(_) | Value::Record(_) => {
                        self.measure(inner, level + 1, true, seen, pc)?
                    }
                    _ if level == MAX_VALUE_DEPTH as usize => {
                        return Err(Trap::ValueTooDeep { pc })
                    }
                    v => scalar(v),
                };
                out.add(child, pc)?;
            }
            Value::List(xs) | Value::Record(xs) => {
                if xs.is_empty() {
                    return Ok(out);
                }
                if let Some((held, size)) = &self.largest {
                    if Items::ptr_eq(held, xs) && level + size.depth <= MAX_VALUE_DEPTH as usize {
                        return Ok(*size);
                    }
                }
                if let Some(size) = seen.get(&xs.addr()) {
                    return Ok(*size);
                }
                if level == MAX_VALUE_DEPTH as usize {
                    return Err(Trap::ValueTooDeep { pc });
                }
                out.depth = 1;
                // Scalars can only exceed the node or text budget. Check each short
                // run before descending so the first failing limit stays the same.
                for group in xs.chunks(64) {
                    for item in group {
                        match item {
                            Value::Option(Some(_)) | Value::List(_) | Value::Record(_) => {
                                out.check(pc)?;
                                out.add(self.measure(item, level + 1, false, seen, pc)?, pc)?;
                            }
                            v => {
                                out.nodes += 1;
                                out.bytes = out.bytes.saturating_add(v.text_len());
                            }
                        }
                    }
                    out.check(pc)?;
                }
                // A repeated parent reuses its own size. An option can share
                // its contents without increasing the child's reference count.
                if out.nodes >= 64 && (through_option || Items::strong_count(xs) > 1) {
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
