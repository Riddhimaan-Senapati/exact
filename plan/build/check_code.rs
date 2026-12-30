//! Generates `Plan::check_code` for bytecode framing and index-operand validation.

use super::{parse_codec, Codec, Opcode};
use std::fmt::Write as _;

pub(super) fn write_check_code(w: &mut String, opcodes: &[Opcode]) {
    w.push_str(
        r#"
    /// Validate one body, including its operands and final return.
    pub fn check_code(&self, c: Code) -> Result<(), CodeError> {
        self.check_code_in(&mut self.code.reader(), c)
    }
    pub(crate) fn check_code_in(&self, code: &mut crate::code_pool::CodeReader<'_>, c: Code) -> Result<(), CodeError> {
        self.check_code_admitted_in::<{ table_id::ALL_MASK }>(code, c, &mut Default::default())
    }
    fn check_code_admitted_in<const ADMITTED: u128>(&self, code: &mut crate::code_pool::CodeReader<'_>, c: Code, scratch: &mut JumpChecks) -> Result<(), CodeError> {
        // Only page support affects operands. The two calls are not generic, so the
        // loader, the engine and the product's crate share one copy of this loop.
        if ADMITTED & table_id::PAGINATED_MASK == 0 {
            self.check_ordinary_code_in(code, c, scratch)
        } else {
            self.check_paged_code_in(code, c, scratch)
        }
    }
    fn check_ordinary_code_in(&self, code: &mut crate::code_pool::CodeReader<'_>, c: Code, scratch: &mut JumpChecks) -> Result<(), CodeError> {
        self.check_instructions_in::<false>(code, c, scratch)
    }
    fn check_paged_code_in(&self, code: &mut crate::code_pool::CodeReader<'_>, c: Code, scratch: &mut JumpChecks) -> Result<(), CodeError> {
        self.check_instructions_in::<true>(code, c, scratch)
    }
    fn check_instructions_in<const PAGES: bool>(&self, code: &mut crate::code_pool::CodeReader<'_>, c: Code, scratch: &mut JumpChecks) -> Result<(), CodeError> {
        // Check the whole range before fetching its pages. Zero marks an unused
        // entry and must still go through the empty body check.
        let key = (u64::from(c.offset) << 32) | u64::from(c.len);
        let slot = (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 55) as usize;
        if key != 0 && scratch.validated[slot] == key {
            return Ok(());
        }
        let bytes = code.get(c).ok_or(CodeError::Truncated { pc: 0 })?;
        let bytes = bytes.as_slice();
        if bytes.is_empty() { return Err(CodeError::Empty); }
        let mut at = 0usize;
        let mut last = 0;
        #[cfg(exact_send_keys)]
        let mut keyed = None;
        let JumpChecks { boundaries, jumps, bodies, validated } = scratch;
        jumps.clear();
        bodies.clear();
        boundaries.clear();
"#,
    );
    write_branch_operands(w, opcodes);
    w.push_str(
        r#"        while let Some(&b) = bytes.get(at) {
            last = b;
            let pc = at;
            at += 1;
            #[cfg(exact_count_scalars)]
            if b == Opcode::CountScalars as u8 && self.scalar_counts.is_empty() {
                return Err(CodeError::BadIndex { pc, table: "scalar_counts", index: 0 });
            }
            #[cfg(exact_send_keys)]
            if let Some(index) = keyed {
                if b != Opcode::Send as u8 {
                    Opcode::from_wire(b).ok_or(CodeError::UnknownOpcode { pc, byte: b })?;
                    return Err(CodeError::BadIndex { pc, table: "send_keys", index });
                }
            }
            // Read in wire order so an invalid index before a missing
            // operand still reports the index error first.
            macro_rules! read {
                ($kind:ident) => {{
                    let end = at + core::mem::size_of::<$kind>();
                    let value = bytes.get(at..end).ok_or(CodeError::Truncated { pc })?;
                    at = end;
                    $kind::from_le_bytes(value.try_into().unwrap())
                }};
            }
            match b {
"#,
    );
    // Emit only linked wire bytes. The schema gives each operand its
    // type and table, so the reader never dispatches on a table name.
    for op in opcodes {
        let _ = writeln!(w, "                {} => {{", op.wire_id);
        for operand in &op.operands {
            write_operand(w, op, parse_codec(operand));
        }
        w.push_str("                }\n");
    }
    w.push_str(
        r#"                _ => return Err(CodeError::UnknownOpcode { pc, byte: b }),
            }
            // A forward jump can only target instruction ends from here on.
            // A branch must not enter the send after skipping its key.
            #[cfg(exact_send_keys)]
            if keyed.is_some() {
                continue;
            }
            // After the first branch, record a run of common instructions here.
            // The ordinary reader handles the first exception or short tail.
            while let Some(word) = boundaries.get_mut(at / 64) {
                *word |= 1 << (at % 64);
                let Some(&[op, a, b, c, d]) = bytes[at..].first_chunk() else { break };
                let (width, check) = OPERANDS[usize::from(op)];
                let value = u32::from_le_bytes([a, b, c, d]);
                if u64::from(value) >= limits[usize::from(check)] { break; }
                if check == 2 {
                    jumps.push((at as u32, value));
                }
                last = op;
                at += usize::from(width);
            }
        }
        if last != Opcode::Return as u8 { return Err(CodeError::NoReturn); }
        for &(pc, target) in jumps.iter() {
            let t = target as usize;
            if target <= pc || t > bytes.len() || boundaries[t / 64] & (1 << (t % 64)) == 0 {
                return Err(CodeError::BadJump { pc: pc as usize, target });
            }
        }
        check_callbacks(jumps, bodies)?;
        validated[slot] = key;
        Ok(())
    }
"#,
    );
}

fn write_operand(w: &mut String, op: &Opcode, codec: Codec) {
    let name = op.name.as_str();
    match codec {
        Codec::U8 => w.push_str("                    let _ = read!(u8);\n"),
        Codec::U16 => w.push_str("                    let _ = read!(u16);\n"),
        Codec::U32 if matches!(name, "Jump" | "JumpIfFalse" | "JumpIfNone" | "Map" | "Filter") => {
            w.push_str(r#"                    let target = read!(u32);
                    if boundaries.is_empty() { boundaries.resize(bytes.len() / 64 + 1, 0); }
                    jumps.push((pc as u32, target));
"#);
            if matches!(name, "Map" | "Filter") {
                w.push_str("                    bodies.push(jumps.len());\n");
            }
        }
        Codec::U32 => w.push_str("                    let _ = read!(u32);\n"),
        Codec::F64 => w.push_str("                    if !read!(f64).is_finite() { return Err(CodeError::NonFinite { pc }); }\n"),
        Codec::Enum(kind) => {
            let _ = writeln!(w, r#"                    let value = read!(u8);
                    if {kind}::from_wire(value).is_none() {{
                        return Err(CodeError::BadEnum {{ pc, name: "{kind}", value }});
                    }}"#);
        }
        Codec::Str => write_index(w, "strings"),
        Codec::Idx(table) => {
            write_index(w, &table);
            match name {
                "CallActionProp" => w.push_str(r#"                    if self.component_use_actions.is_empty() || self.component_action_prop(ActionsId(index)).is_none() {
                        return Err(CodeError::BadIndex { pc, table: "component_use_actions", index });
                    }
"#),
                "SendKey" | "PendingKey" | "Send" => {
                    let _ = writeln!(w, r#"                    #[cfg(exact_send_keys)]
                    {{
                        let op = Opcode::{name};
                        let needed = self.send_key_type(MutationsId(index)).map(|_| index);
                        if op == Opcode::Send {{
                            if keyed.take() != needed {{
                                return Err(CodeError::BadIndex {{ pc, table: "send_keys", index }});
                            }}
                        }} else if needed.is_none() {{
                            return Err(CodeError::BadIndex {{ pc, table: "send_keys", index }});
                        }} else if op == Opcode::SendKey {{
                            keyed = needed;
                        }}
                    }}"#);
                }
                _ if op.format_extension.as_deref() == Some("resource_pages") => {
                    w.push_str(r#"                    if !PAGES || self.pagination(ResourcesId(index)).is_none() {
                        return Err(CodeError::BadIndex { pc, table: "resource_pages", index });
                    }
"#);
                }
                _ => {}
            }
        }
        _ => unreachable!("unsupported opcode operand"),
    }
}

fn write_index(w: &mut String, table: &str) {
    let _ = writeln!(
        w,
        r#"                    let index = read!(u32);
                    if index as usize >= self.{table}.len() {{
                        return Err(CodeError::BadIndex {{ pc, table: "{table}", index }});
                    }}"#
    );
}

// Each entry gives the instruction width and a bound on the next four
// bytes. Zero always returns to the ordinary reader, including for errors.
fn write_branch_operands(w: &mut String, opcodes: &[Opcode]) {
    let mut shapes = [(0u8, 0u8); 256];
    let mut limits = vec!["0".to_owned(), "u64::MAX".into(), "u64::MAX".into()];
    for op in opcodes {
        if op.format_extension.is_some() || op.name == "CountScalars" {
            continue;
        }
        let operands = op
            .operands
            .iter()
            .map(|s| parse_codec(s))
            .collect::<Vec<_>>();
        let table = match operands.as_slice() {
            [] | [Codec::U8 | Codec::U16] => None,
            [Codec::U32] if matches!(op.name.as_str(), "Jump" | "JumpIfFalse" | "JumpIfNone") => {
                shapes[op.wire_id] = (5, 2);
                continue;
            }
            [Codec::Str] => Some("strings"),
            [Codec::Idx(t)] if !matches!(op.name.as_str(), "SendKey" | "PendingKey") => {
                Some(t.as_str())
            }
            _ => continue,
        };
        let width = 1 + operands.iter().map(super::codec_width).sum::<usize>();
        let check = table.map_or(1, |t| {
            let limit = format!("self.{t}.len() as u64");
            limits.iter().position(|x| x == &limit).unwrap_or_else(|| {
                limits.push(limit);
                limits.len() - 1
            })
        });
        shapes[op.wire_id] = (width as u8, u8::try_from(check).unwrap());
    }
    let _ = writeln!(w, "        const OPERANDS: [(u8,u8);256] = {shapes:?};");
    let _ = writeln!(w, "        let limits = [{}];", limits.join(","));
}
