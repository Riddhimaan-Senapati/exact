//! The values that an operation body holds while it prints, across the arms of its branches.

use super::*;

/// The operand stack or the local bindings. Both arms of a branch share the
/// prefix that neither has popped or overwritten, so a branch copies only the
/// slots that an arm changes.
#[derive(Default)]
pub(super) struct Slots {
    pub(super) values: Vec<Entry>,
    /// Each open branch, outermost first: the length of its shared prefix and
    /// the slots after it, last slot first. Those slots are the branch's input
    /// during the first arm and the first arm's result during the second.
    pub(super) branches: Vec<(usize, Vec<Entry>)>,
}

impl std::ops::Deref for Slots {
    type Target = [Entry];

    fn deref(&self) -> &[Entry] {
        &self.values
    }
}

impl Slots {
    pub(super) fn branch(&mut self) {
        self.branches.push((self.values.len(), Vec::new()));
    }

    /// Ends the first arm: keeps its result and restores the branch's input.
    /// Returns true when no changed slot survives the arm.
    pub(super) fn switch(&mut self) -> Checked<bool> {
        let (shared, saved) = self.branches.last_mut().ok_or("missing resource branch")?;
        let mut yes = self.values.split_off(*shared);
        yes.reverse();
        self.values.extend(saved.drain(..).rev());
        *saved = yes;
        Ok(saved.is_empty())
    }

    /// Ends the second arm: the shared length and the first arm's slots after it.
    pub(super) fn join(&mut self) -> Checked<(usize, Vec<Entry>)> {
        let (shared, mut yes) = self.branches.pop().ok_or("missing resource join")?;
        yes.reverse();
        Ok((shared, yes))
    }

    /// Saves the slots from `start` for every open branch that still shares
    /// them. In a second arm this extends the first arm's result, which left
    /// those slots unchanged.
    pub(super) fn write_from(&mut self, start: usize) -> &mut Vec<Entry> {
        for (shared, saved) in self.branches.iter_mut().rev() {
            // No outer branch shares more slots than an inner one.
            if *shared <= start {
                break;
            }
            saved.extend(self.values[start..*shared].iter().rev().cloned());
            *shared = start;
        }
        &mut self.values
    }

    /// The slots, with the last `count` free to change.
    pub(super) fn arguments(&mut self, count: usize) -> &mut Vec<Entry> {
        self.write_from(self.len().saturating_sub(count))
    }

    pub(super) fn push(&mut self, value: Entry) {
        self.values.push(value);
    }

    pub(super) fn pop(&mut self) -> Option<Entry> {
        self.arguments(1).pop()
    }

    pub(super) fn last_mut(&mut self) -> Option<&mut Entry> {
        self.arguments(1).last_mut()
    }

    pub(super) fn split_off(&mut self, at: usize) -> Vec<Entry> {
        self.write_from(at).split_off(at)
    }

    pub(super) fn truncate(&mut self, at: usize) {
        self.write_from(at).truncate(at);
    }
}

/// A check at the end of an arm can initialize the result directly. When the
/// arm uses the check in a calculation, declare its name outside the choice
/// and keep both the assignment and the calculation on the selected path.
pub(super) fn checked_arm(
    statements: &mut String,
    result: &mut String,
    prefix: usize,
    check: std::ops::Range<usize>,
    names: &mut String,
) {
    if prefix + statements.len() != check.end || check.start < prefix || check.is_empty() {
        return;
    }
    let start = check.start - prefix;
    let declaration = &statements[start..];
    let Some((name, value)) = declaration
        .strip_prefix("var ")
        .and_then(|s| s.strip_suffix(';'))
        .and_then(|s| s.split_once('='))
    else {
        return;
    };
    if name == result {
        *result = value.to_owned();
    } else if start == 0 {
        names.push_str(name);
        names.push(',');
        *result = format!("({name}={value},{result})");
    } else {
        return;
    }
    statements.truncate(start);
}

/// A choice of paths can select its prefix first, then encode the same
/// segments once. Return the number of operations after each prefix and
/// the point where the last arm starts that common suffix.
pub(super) fn path_choice(ops: &[exact_plan::bytecode::Instruction]) -> Option<(usize, usize)> {
    use Opcode::{Call, Concat, Eq, Field, Jump, JumpIfFalse, LoadLocal, LoadParam, LoadSlot, Str};
    let [test, first, read, encode, ..] = ops else {
        return None;
    };
    if test.op != JumpIfFalse
        || first.op != Str
        || !matches!(read.op, LoadLocal | LoadParam | LoadSlot)
        || encode.op != Call
        || encode.args[0] != Stdlib::EncodeRouteSegment as u64
    {
        return None;
    }
    let split = ops.partition_point(|i| i.pc < test.args[0] as usize);
    let [_, _, tail @ .., jump] = &ops[..split] else {
        return None;
    };
    if jump.op != Jump
        || !tail.iter().all(|i| match i.op {
            LoadLocal | LoadParam | LoadSlot | Str | Concat => true,
            Call => i.args == encode.args,
            _ => false,
        })
    {
        return None;
    }
    let mut more = &ops[split..];
    let mut branch = test;
    loop {
        if more.first()?.pc != branch.args[0] as usize {
            return None;
        }
        let last = more[0].op == Str;
        if !last {
            let at = more.iter().position(|i| {
                !matches!(i.op, LoadLocal | LoadParam | LoadSlot | Field | Eq | Str)
            })?;
            branch = &more[at];
            if branch.op != JumpIfFalse {
                return None;
            }
            more = &more[at + 1..];
        }
        let n = tail.len();
        if more.first()?.op != Str
            || !more
                .get(1..=n)?
                .iter()
                .zip(tail)
                .all(|(a, b)| a.op == b.op && a.args == b.args)
        {
            return None;
        }
        let end = more.get(n + 1)?;
        if last {
            return (end.pc == jump.args[0] as usize).then_some((n, more[1].pc));
        }
        if end.op != Jump || end.args != jump.args {
            return None;
        }
        more = &more[n + 2..];
    }
}
