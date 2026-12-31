//! Lists that leave out the items that do not match (LLP 1016.005).
use crate::plan::Plan;

/// Whether a reply leaves out what does not match its marked lists (LLP 1016.005 D4).
#[derive(Clone, Copy)]
pub(crate) enum Marks<'a> {
    Strict,
    /// The answer of this source.
    Of(&'a str),
}

impl<'a> Marks<'a> {
    /// The answers of a package's operation are strict.
    pub(crate) fn of(plan: &Plan, source: &'a str) -> Self {
        match plan.has_skipped_lists() && plan.module_named(source).is_none() {
            true => Self::Of(source),
            false => Self::Strict,
        }
    }

    /// The replies to the sends of a mutation.
    pub(crate) fn sent(plan: &'a Plan, mutation: usize) -> Self {
        if !plan.has_skipped_lists() {
            return Self::Strict;
        }
        let code = plan.code_bytes();
        let mut names = exact_plan::bytecode::instructions(&code)
            .flatten()
            .filter(|op| op.op == exact_plan::Opcode::Send && op.args[0] as usize == mutation)
            .map(|op| plan.str(exact_plan::StrId(op.args[1] as u32)));
        let Some(first) = names.next() else {
            return Self::Strict;
        };
        match names.any(|name| matches!(Self::of(plan, name), Self::Strict)) {
            true => Self::Strict,
            false => Self::of(plan, first),
        }
    }

    /// The name that a warning gives the answer, when it is a marked list itself.
    pub(super) fn answer(self, plan: &Plan) -> Option<String> {
        let Self::Of(name) = self else { return None };
        let source = plan.sources.iter().find(|row| plan.str(row.name) == name)?;
        plan.skips_answer(source).then(|| name.to_owned())
    }
}

/// Leave out the items that do not match, unless they passed a limit. An answer can hold a list
/// many times, so the warning waits for the end of the turn.
pub(super) const HELPER: &str = "const $left=new Map();function $skip(list,decode,name){if(!$left.size)queueMicrotask($told);const kept=[],n=list.length,seen=$left.get(name)||[0,0,''];for(let i=0;i<n;i++)try{kept.push(decode(list[i]))}catch(e){if(/ValueTooLarge$|exceeds the declared maximum \\d+$/.test(e.message))throw e;if(!seen[1]++)seen[2]='item '+i+': '+e.message}seen[0]+=n;$left.set(name,seen);return kept}function $told(){for(const[name,[n,out,first]]of $left)if(out)console.warn(name+' left out '+out+' of '+n+' items. The first was '+first+'.'+(out===n?' The declared type is probably wrong.':''));$left.clear()}";

#[cfg(test)]
#[path = "sources_skipped_tests.rs"]
mod tests;
