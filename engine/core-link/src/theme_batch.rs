//! A dynamic parse pass borrows one immutable plan. Keep its table for the
//! pass, but bind it only during the row setter, just as for a single parse.
use exact_kernel_style::style::theme::{self, typeface};
use exact_kernel_style::style::wide::{self, Colors};
use exact_kernel_style::StyleProps;
use exact_plan::{BindingsRow, Plan, Value};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};

/// How the table has a colour that follows a dial.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Read {
    /// At the dial's default.
    #[default]
    Default,
    /// As a mark that tells which token it is, in one of two sets that share no colour.
    #[cfg(exact_dials)]
    Mark(bool),
}

struct Batch {
    plan: *const Plan,
    patches: Vec<Option<Patch>>,
    budget: u16,
    /// The tuple of modes the pass reads now, and the table of each it has read.
    now: (usize, Read),
    tables: Vec<((usize, Read), theme::Table)>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Batch>> = const { RefCell::new(None) };
}

pub(crate) struct Guard(Option<Batch>);

impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.replace(self.0.take());
    }
}

pub(crate) fn enter(plan: &Plan) -> Option<Guard> {
    // Admission can call back into another plan. The pointer is only compared
    // while this borrow is live, and is never dereferenced.
    let batch = || Batch {
        plan,
        now: Default::default(),
        tables: Vec::new(),
        patches: Vec::new(),
        budget: 512,
    };
    (!ACTIVE.with_borrow(|active| active.as_ref().is_some_and(|b| std::ptr::eq(b.plan, plan))))
        .then(|| Guard(ACTIVE.replace(Some(batch()))))
}

pub(crate) fn run(plan: &Plan, parse: &mut dyn FnMut()) {
    let _guard = enter(plan);
    parse();
}

struct Patch {
    id: u16,
    written: bool,
    value: Value,
    rows: StyleProps,
}

/// The setter sees the property, its authorship and the evaluated scalar.
/// Keep expression-specific checks at the caller. A themed parse must still
/// record every token it reads.
pub(super) fn patch(plan: &Plan, binding: &BindingsRow, value: &Value) -> Result<StyleProps, ()> {
    let read = || {
        let mut rows = StyleProps::default();
        super::set_binding_style(&mut rows, binding, value, plan)?;
        Ok(rows)
    };
    if !plan.theme.is_empty() || theme::bound() {
        return read();
    }
    fn key(v: &Value) -> (Option<u64>, Option<&str>) {
        (v.as_number().map(f64::to_bits), v.as_str())
    }
    ACTIVE.with_borrow_mut(|active| {
        let Some(batch) = active.as_mut().filter(|b| std::ptr::eq(b.plan, plan)) else {
            return read();
        };
        // A miss spends one lookup and a hit earns one. Allow two full
        // tables of misses before giving up on a pass with little reuse.
        if batch.budget == 0 {
            return read();
        }
        let scalar = key(value);
        if scalar.0.is_none() && scalar.1.is_none_or(|text| text.len() > 64) {
            return read();
        }
        // Keep short passes small and cap the number of retained rows.
        let slots = plan.bindings.len().clamp(1, 256);
        if batch.patches.is_empty() {
            batch.patches.resize_with(slots, || None);
        }
        let mut hash = DefaultHasher::new();
        (binding.id, scalar).hash(&mut hash);
        let slot = &mut batch.patches[hash.finish() as usize % slots];
        if let Some(hit) = slot {
            if hit.id == binding.id && hit.written == binding.written && key(&hit.value) == scalar {
                batch.budget = batch.budget.saturating_add(1);
                return Ok(hit.rows.clone());
            }
        }
        batch.budget -= 1;
        // An unthemed plan can still read a base length from the platform.
        let (result, names) = theme::recorded(read);
        if !names.is_empty() {
            for name in names {
                theme::note(&name);
            }
            return result;
        }
        let rows = result?;
        // Wide colour ids can be reclaimed. A cached row must hold none.
        if !rows.mask.intersect(wide::coloured()).is_empty() {
            let mut mark = wide::WideMark::default();
            rows.colors(&mut mark);
            if !mark.is_empty() {
                return Ok(rows);
            }
        }
        *slot = Some(Patch {
            id: binding.id,
            written: binding.written,
            value: value.clone(),
            rows: rows.clone(),
        });
        Ok(rows)
    })
}

pub(crate) fn bind(plan: &Plan) -> theme::ThemeScope {
    ACTIVE.with_borrow_mut(|active| {
        let Some(batch) = active.as_mut().filter(|b| std::ptr::eq(b.plan, plan)) else {
            return theme::bind(&plan_theme_table(plan, 0, Read::Default));
        };
        let now = batch.now;
        let known = batch.tables.iter().position(|(read, _)| *read == now);
        let at = known.unwrap_or_else(|| {
            let table = plan_theme_table(plan, now.0, now.1);
            batch.tables.push((now, table));
            batch.tables.len() - 1
        });
        theme::bind(&batch.tables[at].1)
    })
}

/// The tuple of modes that the pass over `plan` reads now, and how it reads a dial.
#[cfg(exact_dials)]
pub(super) fn now(plan: &Plan) -> (usize, Read) {
    ACTIVE.with_borrow(|active| {
        let batch = active.as_ref().filter(|b| std::ptr::eq(b.plan, plan));
        batch.map_or_else(Default::default, |batch| batch.now)
    })
}

/// Parse with each colour as `tuple` has it.
#[cfg(exact_theme_modes)]
pub(super) fn at<R>(plan: &Plan, tuple: usize, read: Read, parse: impl FnOnce() -> R) -> R {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.with_borrow_mut(|active| {
                if let Some(batch) = active {
                    batch.now = Default::default();
                }
            });
        }
    }
    let _guard = enter(plan);
    ACTIVE.with_borrow_mut(|active| active.as_mut().expect("the pass above").now = (tuple, read));
    let _restore = Restore;
    parse()
}

pub(super) fn stack_keys(plan: &Plan) -> impl Iterator<Item = (String, u16)> + '_ {
    plan.stacks.iter().enumerate().map(|(id, stack)| {
        let names = stack.members.iter().map(|m| {
            let member = plan.stack_member(m);
            match member.family {
                Some(f) => (true, plan.str(plan.familie(f).name)),
                None => (false, member.kind.name()),
            }
        });
        (typeface::family_key(names), id as u16)
    })
}

/// The theme as `tuple` of the design's modes has it. The first is the default.
fn plan_theme_table(
    plan: &Plan,
    tuple: usize,
    #[cfg_attr(not(exact_dials), allow(unused_variables))] read: Read,
) -> exact_kernel_style::style::theme::Table {
    #[cfg(test)]
    super::THEME_BUILDS.set(super::THEME_BUILDS.get() + 1);
    use exact_kernel_style::style::theme::{self, Kind};
    use std::borrow::Cow;
    let stacks: Vec<_> = stack_keys(plan).collect();
    let stack = |family: &str| {
        let key = typeface::family_key_of(family);
        stacks.iter().find(|(k, _)| *k == key).map(|(_, id)| *id)
    };
    let mut entries = Vec::new();
    #[cfg_attr(not(exact_dials), allow(unused_variables))]
    for (index, row) in plan.theme.iter().enumerate() {
        let Some(kind) = Kind::of(row.kind) else {
            continue;
        };
        let role = plan.str(row.role);
        if super::roles::role(role).is_some_and(super::roles::tint) {
            continue;
        }
        let varies = row.slices.len > 0;
        let raw = if varies {
            plan.str(plan.theme_slices[row.slices.start as usize + tuple].value)
        } else {
            plan.str(row.value)
        };
        let value = match kind {
            Kind::Type | Kind::Family => {
                typeface::entry(kind, raw, stack).map_or(Cow::Borrowed(raw), Cow::Owned)
            }
            #[cfg(exact_dials)]
            Kind::Color => {
                super::dials::read(plan, index, raw, read).map_or(Cow::Borrowed(raw), Cow::Owned)
            }
            _ => Cow::Borrowed(raw),
        };
        entries.push((plan.str(row.name), value, false, kind, varies));
        if kind == Kind::Color && !role.is_empty() {
            entries.push((role, Cow::Borrowed(raw), true, kind, varies));
        }
    }
    theme::kinded(
        entries
            .iter()
            .map(|(n, v, r, k, va)| (*n, v.as_ref(), *r, *k, *va)),
    )
}
