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

/// Keep the most recent of the largest measured shared containers.
/// Holding the allocation prevents a later value from reusing its address.
#[derive(Default)]
pub(super) struct Sizes {
    largest: Option<(Items, Size)>,
    saw_nan: bool,
}

impl Sizes {
    // Only clean measurements cross evaluations. A NaN in this evaluation
    // still makes us fall back, even if the result discards that number.
    pub(super) fn clean(&self) -> Option<&Items> {
        self.largest
            .as_ref()
            .filter(|_| !self.saw_nan)
            .map(|(items, _)| items)
    }

    fn scalar(&mut self, v: &Value) -> Size {
        if let Value::Number(n) = v {
            self.saw_nan |= n.is_nan();
        }
        Size {
            nodes: 1,
            bytes: v.text_len(),
            depth: 0,
        }
    }

    pub(super) fn check(&mut self, value: &Value, pc: usize) -> Result<(), Trap> {
        self.size(value, pc).map(|_| ())
    }
    // Reuse only a clean, immutable descendant. Every occurrence still pays
    // its full size, and a refusal repeats the walk without the shortcut.
    #[cfg(exact_shared_derives)]
    pub(super) fn check_list(
        &mut self,
        value: &Value,
        pc: usize,
        shared: &super::Shareable,
    ) -> Result<(), Trap> {
        let mut memo = shared.measurement.borrow_mut();
        if self.largest.is_none() {
            self.largest = memo.as_deref().cloned();
        }
        self.check(value, pc)?;
        if !self.saw_nan {
            if let Some((items, size)) = &self.largest {
                if size.nodes >= 1024
                    && memo
                        .as_deref()
                        .is_none_or(|(old, _)| !Items::ptr_eq(items, old))
                {
                    *memo = Some(alloc::boxed::Box::new((items.clone(), *size)));
                }
            }
        }
        Ok(())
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
            v => Ok(self.scalar(v)),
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
                // Scalar children all have depth zero. Check the byte limit only
                // where bytes can increase, and keep the original refusal order.
                out.depth = usize::from(!xs.is_empty());
                for item in xs.iter() {
                    match item {
                        Value::Option(Some(_)) | Value::List(_) | Value::Record(_) => {
                            out.add(self.measure(item, level + 1, false, seen, pc)?, pc)?;
                            continue;
                        }
                        Value::Number(n) => self.saw_nan |= n.is_nan(),
                        _ => {
                            out.bytes = out.bytes.saturating_add(item.text_len());
                            if out.bytes > MAX_STRING {
                                return Err(Trap::ValueTooLarge { pc });
                            }
                        }
                    }
                    out.nodes += 1;
                    if out.nodes > MAX_VALUE_NODES {
                        return Err(Trap::ValueTooLarge { pc });
                    }
                }
                // A repeated parent reuses its own size. An option can share
                // its contents without increasing the child's reference count.
                if out.nodes >= 64 && (through_option || Items::strong_count(xs) > 1) {
                    if self
                        .largest
                        .as_ref()
                        .is_none_or(|(_, old)| old.nodes <= out.nodes)
                    {
                        self.largest = Some((xs.clone(), out));
                    }
                    if level != 0 {
                        seen.insert(xs.addr(), out);
                    }
                }
            }
            v => return Ok(self.scalar(v)),
        }
        Ok(out)
    }
}

#[cfg(all(test, exact_shared_derives))]
#[test]
fn a_shared_measurement_counts_each_use_and_never_hides_a_nan() {
    let mut shared = super::Shareable::default();
    let row = Value::record(vec![Value::Unit; 1024]);
    let slice = Value::list(vec![row.clone()]);
    let check = |value: &Value, shared: &super::Shareable| {
        let mut sizes = Sizes::default();
        sizes.check_list(value, 17, shared)?;
        Ok::<_, Trap>(sizes.clean().cloned())
    };
    let Value::Record(items) = &row else {
        unreachable!()
    };
    check(&slice, &shared).unwrap();
    assert_eq!(Items::strong_count(items), 3);
    let dirty = Value::record(vec![Value::Number(f64::NAN); 1024]);
    let other = Value::list(vec![dirty.clone()]);
    for _ in 0..2 {
        assert!(check(&other, &shared).unwrap().is_none());
    }
    let repeated = Value::list(vec![row.clone(); 16_385]);
    assert_eq!(
        check(&repeated, &shared),
        Err(Trap::ValueTooLarge { pc: 17 })
    );
    drop(repeated);
    shared.clear_measurement();
    assert_eq!(Items::strong_count(items), 2);
}
