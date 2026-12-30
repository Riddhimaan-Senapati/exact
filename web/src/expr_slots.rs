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

// A marked branch returns one temporary and leaves all other live slots alone.
// Keep small actions inline. Quoted JS strings escape the control character
// delimiting a choice, and a marker inside the branch rules out overlap.
#[derive(Default)]
pub(super) struct Choices(Vec<(usize, String)>);

impl Choices {
    pub(super) fn record(&mut self, branch: &mut String, start: usize, result: &str) {
        if branch.len() >= 4096 && branch.contains("urlEncode(") && !branch.contains('\x01') {
            self.0.push((start, result.to_owned()));
            branch.insert(0, '\x01');
            branch.push('\x01');
        }
    }

    pub(super) fn finish(self, statements: &mut String) {
        if self.0.is_empty() {
            return;
        }
        if self.0.len() < 3 {
            statements.retain(|c| c != '\x01');
            return;
        }
        let mut parts = statements.split('\x01');
        let first = parts.next().unwrap();
        let branches: Vec<_> = self
            .0
            .iter()
            .map(|(start, result)| {
                let body = parts.next().unwrap();
                let tail = parts.next().unwrap();
                (body, tail, result, signature(body, *start, result))
            })
            .collect();
        let keys = branches
            .iter()
            .filter_map(|b| b.3.as_ref().map(|s| s.0.as_str()));
        let (defs, names) = crate::shapes::shared_constants(keys, "$choice", 0);
        let mut out = defs.concat();
        out.push_str(first);
        for (body, tail, result, signature) in branches {
            if let Some((name, args)) = signature
                .as_ref()
                .and_then(|(s, args)| names.get(s).map(|n| (n, args)))
            {
                out.push_str(&format!("var {result}={name}({args});"));
            } else {
                out.push_str(body);
            }
            out.push_str(tail);
        }
        *statements = out;
    }
}

// A local below start belongs to the caller. Pass only those inputs and leave
// all the checks and field reads on their original paths. Read JS tokens so a
// string or regular expression cannot name a local.
fn signature(branch: &str, start: usize, result: &str) -> Option<(String, String)> {
    use oxc_parser::{config::TokensParserConfig, Kind, Parser};
    let allocator = oxc_allocator::Allocator::default();
    let parsed = Parser::new(&allocator, branch, oxc_span::SourceType::mjs())
        .with_config(TokensParserConfig)
        .parse();
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let mut ids = std::collections::HashMap::new();
    let (mut params, mut args) = (Vec::new(), Vec::new());
    let mut body = String::new();
    let mut offset = 0;
    for token in &parsed.tokens {
        if token.kind() != Kind::Ident {
            continue;
        }
        let name = &branch[token.start() as usize..token.end() as usize];
        if name
            .strip_prefix('s')
            .is_some_and(|x| x.parse::<u32>().is_ok())
            || matches!(
                name,
                "equal" | "$checkedText" | "$concat" | "urlEncode" | "v" | "Error" | "test"
            )
        {
            continue;
        }
        if branch[..token.start() as usize].ends_with('.') {
            return None;
        }
        let local = name.strip_prefix('l')?.parse::<usize>().ok()?;
        let next = ids.len();
        let replacement = ids.entry(name).or_insert_with(|| {
            let new = format!("l{next}");
            if local < start {
                args.push(name);
                params.push(new.clone());
            }
            new
        });
        body.push_str(&branch[offset..token.start() as usize]);
        body.push_str(replacement);
        offset = token.end() as usize;
    }
    body.push_str(&branch[offset..]);
    let out = ids.get(result)?;
    if params.len() > 16 {
        return None;
    }
    Some((
        format!("({})=>{{{body}return {out};}}", params.join(",")),
        args.join(","),
    ))
}
