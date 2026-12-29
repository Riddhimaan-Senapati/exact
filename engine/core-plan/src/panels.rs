//! A navigation tab's panel. The current engine makes a panel's contents when its tab is
//! first selected; the core mounts every node at boot, so admission refuses a plan with
//! such a panel by `navigation.tab-panel`. Beside it, the navigation choices a product's
//! links hold: whether the plan declares a tab, and whether it sets a native bar.
use crate::{
    sites::{enclosing, node_bindings, BindingKey},
    vocab::PropId,
};
use exact_plan::{BindingKind, BindingsId, NodesId, Opcode, Plan, StrId};

/// Panels under a navigation root, in declaration order. The admission census
/// counts only direct literals. Tab selection also recognises a constant derive.
pub(super) fn sites<const DERIVED: bool>(p: &Plan) -> impl Iterator<Item = (NodesId, bool)> + '_ {
    let bound =
        |n: NodesId, prop: PropId| node_bindings(p, &p.node(n)).filter(move |b| b.is_prop(prop));
    p.nodes.iter().enumerate().filter_map(move |(i, node)| {
        let bindings = node.bindings;
        let binding = (bindings.start..bindings.start + bindings.len)
            .rev()
            .find_map(|id| {
                let b = p.binding(BindingsId(id));
                b.is_prop(PropId::AccessibilityRole).then_some(b)
            })?;
        let code = p.code_at(binding.expr);
        let direct = crate::direct(&code, Opcode::Str);
        let role = direct.or_else(|| {
            if !DERIVED {
                return None;
            }
            let id = crate::direct(&code, Opcode::LoadDerive)?;
            let derive = p.derives.get(id as usize)?;
            crate::direct(&p.code_at(derive.body), Opcode::Str)
        })?;
        if p.str(StrId(role)) != "tabpanel" {
            return None;
        }
        let n = NodesId(i as u32);
        let mut at = enclosing(p, n);
        while let Some(a) = at {
            if bound(a, PropId::NavigationKey).next().is_some() {
                return bound(a, PropId::NavigationBack)
                    .next()
                    .map(|_| (n, direct.is_some()));
            }
            at = enclosing(p, a);
        }
        None
    })
}

/// [`crate::NATIVE_BAR`] where the plan sets a property a native host draws a bar from.
pub fn native_bar(p: &Plan) -> u32 {
    use crate::vocab::PropId::{NavigationBar, NavigationKey, NavigationScroll};
    let bar = [NavigationKey, NavigationBar, NavigationScroll].map(|id| id as u16);
    let sets = |b: exact_plan::BindingsRow| b.kind == BindingKind::Prop && bar.contains(&b.id);
    if p.bindings.iter().any(sets) {
        crate::NATIVE_BAR
    } else {
        0
    }
}

/// [`crate::TABS`] where a route of the plan is a tab.
pub fn tabs(p: &Plan) -> u32 {
    if p.routes.iter().any(|r| r.tab) {
        crate::TABS
    } else {
        0
    }
}
