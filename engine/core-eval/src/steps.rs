//! The steps of a body: its wire instructions decoded, each with the handler that runs it.
use super::*;

/// Decode one validated wire instruction using the format's operand table.
pub fn instruction(r: &mut Reader<'_>) -> Result<(Opcode, [u64; 3]), Trap> {
    let pc = r.position();
    Opcode::read_raw(r).ok_or_else(|| Trap::Malformed { pc })
}

// A product can link one loop for every callback that reads a field path.
fn list_link(op: Opcode, counts: bool, bytes: &[u8], r: &Reader<'_>, end: usize) -> Option<Stdlib> {
    if counts
        && op == Opcode::Filter
        && exact_plan::bytecode::membership_count(r.clone(), end).is_some()
    {
        return Some(Stdlib::Includes);
    }
    let mut body = exact_plan::bytecode::instructions(bytes.get(r.position()..end)?);
    (body.next()?.ok()?.op == Opcode::LoadLocal
        && body.next()?.ok()?.op == Opcode::Field
        && body.all(|step| step.is_ok_and(|s| s.op == Opcode::Field)))
    .then_some(if op == Opcode::Map {
        Stdlib::Map
    } else {
        Stdlib::Filter
    })
}

// The sizing pass records instruction boundaries in groups of 64 bytes.
// The first group fits on the stack. Later groups also store the number of
// steps before them, so a forward branch needs no search or fixup list.
#[derive(Default)]
struct Targets {
    first: u64,
    rest: Vec<(usize, u64)>,
}

impl Targets {
    fn scan(bytes: &[u8]) -> (Self, usize) {
        let mut targets = Self::default();
        let mut pc = 0;
        let mut count = 0;
        while let Some(&wire) = bytes.get(pc) {
            let width = Opcode::WIRE_LENGTHS[wire as usize] as usize;
            if width == 0 {
                break;
            }
            let bit = 1u64 << (pc % 64);
            if pc < 64 {
                targets.first |= bit;
            } else {
                let group = pc / 64;
                if group > targets.rest.len() {
                    if group == 1 {
                        targets.rest.reserve_exact((bytes.len() - 1) / 64);
                    }
                    targets.rest.push((count, 0));
                }
                targets.rest[group - 1].1 |= bit;
            }
            count += 1;
            pc += width;
        }
        (targets, count)
    }

    fn step(&self, target: usize) -> Option<usize> {
        let (base, starts) = if target < 64 {
            (0, self.first)
        } else {
            *self.rest.get(target / 64 - 1)?
        };
        let bit = 1u64 << (target % 64);
        (starts & bit != 0).then(|| base + (starts & (bit - 1)).count_ones() as usize)
    }
}

fn resolve(
    bytes: &[u8],
    counts: bool,
    mut handler: impl FnMut(Opcode, Option<Stdlib>) -> Result<Handler, String>,
) -> Result<Vec<Step>, String> {
    let mut r = Reader::new(bytes);
    let (targets, count) = Targets::scan(bytes);
    let mut steps = Vec::with_capacity(count);
    let mut invalid = None;
    while !r.is_empty() {
        let pc = r.position();
        let (op, args) = instruction(&mut r).map_err(|e| format!("{e:?}"))?;
        let call = if op == Opcode::Call {
            Some(Stdlib::from_wire(args[0] as u8).ok_or("invalid roster operand")?)
        } else {
            None
        };
        // The pair is a distinct link key in products that share a handler
        // table. Leave the callback and length steps available to other paths.
        let link = if matches!(op, Opcode::Map | Opcode::Filter) {
            list_link(op, counts, bytes, &r, args[0] as usize)
        } else {
            call
        };
        let run = handler(op, link)?;
        let operand = match op {
            Opcode::Jump
            | Opcode::JumpIfFalse
            | Opcode::JumpIfNone
            | Opcode::Map
            | Opcode::Filter => {
                let target = args[0] as usize;
                // Decode and link failures take precedence over bad branch targets.
                if target == bytes.len() {
                    count as u64
                } else if let Some(next) = targets.step(target).filter(|_| target > pc) {
                    next as u64
                } else {
                    invalid.get_or_insert((pc, target));
                    0
                }
            }
            // Preserve the field step and its trap. The high word tells a reader
            // which field follows, plus one so a plain load still carries zero.
            Opcode::LoadResource => match bytes.get(r.position()..r.position() + 3) {
                Some([op, a, b]) if *op == Opcode::Field as u8 => {
                    args[0] | ((u64::from(u16::from_le_bytes([*a, *b])) + 1) << 32)
                }
                _ => args[0],
            },
            Opcode::Ne => 1,
            Opcode::Send if args[0] < 1 << 24 && args[1] < 1 << 24 => {
                (args[0] << 40) | (args[1] << 16) | args[2]
            }
            Opcode::Send => return Err("send.operand-range".into()),
            Opcode::Command | Opcode::CallActionProp => (args[0] << 16) | (args[1] & 0xffff),
            _ => call.map_or(args[0], |f| f.arity() as u64),
        };
        steps.push(Step { run, pc, operand });
    }
    if let Some((pc, target)) = invalid {
        if target <= pc {
            return Err(format!("backward jump at {pc}"));
        }
        return Err(format!("invalid jump target {target}"));
    }
    Ok(steps)
}

/// Resolve with the compiler's full tables, reporting the symbol for each step.
pub fn resolve_symbols(
    bytes: &[u8],
    plan: Option<&Plan>,
    mut symbol: impl FnMut(Opcode, Option<Stdlib>, &'static str),
) -> Result<Vec<Step>, String> {
    let counts = plan.is_none_or(|p| exact_plan::bytecode::stack::uses_membership_count(p, bytes));
    resolve(bytes, counts, |op, call| {
        let (run, name): (Handler, _) = match (op, call) {
            (Opcode::Filter, Some(Stdlib::Includes)) => {
                (op::membership_count, "op::membership_count")
            }
            (Opcode::Map, Some(Stdlib::Map)) => {
                (native::project::<false>, "native::project::<false>")
            }
            (Opcode::Filter, Some(Stdlib::Filter)) => {
                (native::project::<true>, "native::project::<true>")
            }
            (_, Some(f)) => calls::resolve_call(f).ok_or_else(|| format!("stdlib.{}", f.name()))?,
            (_, None) => select(op).ok_or_else(|| format!("opcode.{op:?}"))?,
        };
        symbol(op, call, name);
        Ok(run)
    })
}

/// The step that a product links for `op`. The dynamic step is `name`, which shares.
pub fn linked_name(op: Opcode, name: &'static str, shares: bool) -> &'static str {
    if op == Opcode::LoadDerive && !shares {
        "op::load_derive"
    } else {
        name
    }
}

/// Dynamic loading for the hostless plan adapter.
pub fn lower(bytes: &[u8]) -> Result<Vec<Step>, String> {
    resolve_symbols(bytes, None, |_, _, _| {})
}

/// Lower a matched product body with only its plan's opcode and standard call handlers.
pub fn lower_linked(
    bytes: &[u8],
    lookup: impl Fn(Opcode, Option<Stdlib>) -> Option<Handler>,
) -> Result<Vec<Step>, String> {
    let counts = lookup(Opcode::Filter, Some(Stdlib::Includes)).is_some();
    resolve(bytes, counts, |op, call| {
        lookup(op, call)
            .or_else(|| match (op, call) {
                (Opcode::Map, Some(Stdlib::Map)) | (Opcode::Filter, Some(Stdlib::Filter)) => {
                    lookup(op, None)
                }
                _ => None,
            })
            .ok_or_else(|| "unlinked instruction; regenerate the evaluator links".into())
    })
}

/// Append the selected steps to the product source without linking the resolver. A list
/// callback that `natives` can write is a call of its function.
pub fn write_linked_body(
    bytes: &[u8],
    plan: Option<&Plan>,
    shares: bool,
    natives: &mut native::link::Functions,
    source: &mut String,
) -> Result<(), String> {
    use core::fmt::Write;
    let mut names = Vec::new();
    let steps = resolve_symbols(bytes, plan, |op, call, name| {
        names.push((op, call, linked_name(op, name, shares)))
    })?;
    let linked = names.iter().zip(&steps);
    let linked: Vec<_> = linked
        .map(|((op, call, _), step)| native::link::Linked::new(*op, *call, step))
        .collect();
    source.push_str("&[\n");
    for (at, (step, (op, call, name))) in steps.iter().zip(names).enumerate() {
        let native = match (plan, op, call) {
            (Some(plan), Opcode::Map | Opcode::Filter, None) => natives.callback(plan, &linked, at),
            _ => None,
        };
        let run = native.unwrap_or_else(|| format!("exact_core_eval::{name}"));
        writeln!(
            source,
            "    exact_core_eval::Step {{ run: {run}, pc: {}, operand: {} }},",
            step.pc, step.operand
        )
        .unwrap();
    }
    source.push(']');
    Ok(())
}
