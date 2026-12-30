//! A shared value contributes its full extent at each occurrence.
use super::{Trap, Value};
use exact_plan::shared::{Extent, Limit};

#[derive(Clone, Copy)]
pub struct Size(Extent);

fn trap(limit: Limit, pc: usize) -> Trap {
    match limit {
        Limit::Depth => Trap::ValueTooDeep { pc },
        Limit::Size => Trap::ValueTooLarge { pc },
    }
}

pub(super) fn check(value: &Value, pc: usize) -> Result<(), Trap> {
    value.extent().map(|_| ()).map_err(|limit| trap(limit, pc))
}

impl Size {
    pub fn container() -> Self {
        Self(Extent::container())
    }
    pub fn remaining(&self) -> (u64, usize) {
        self.0.remaining()
    }
    pub fn add_value(&mut self, child: &Value, pc: usize) -> Result<(), Trap> {
        self.add(Self(child.extent().map_err(|limit| trap(limit, pc))?), pc)
    }
    pub fn add(&mut self, child: Self, pc: usize) -> Result<(), Trap> {
        self.0.add(child.0).map_err(|limit| trap(limit, pc))
    }
}
