//! A navigation tab's panel. The current engine makes a panel's contents when its tab is
//! first selected; the core mounts every node at boot, so admission refuses a plan with
//! such a panel by `navigation.tab-panel`. Beside it, the navigation choices a product's
//! links hold: whether the plan declares a tab, and whether it sets a native bar.
use crate::{
    sites::{enclosing, node_bindings, BindingKey},
    vocab::PropId,
};
use exact_plan::{BindingKind, NodesId, Opcode, Plan, StrId};

/// Panel declarations in node order. The ordinary column link counts only direct
/// literals. The panel link also renders roles that read a literal derive.
#[inline]
pub(super) fn sites<const DERIVED: bool>(p: &Plan) -> impl Iterator<Item = (u32, bool)> + '_ {
    let binds = move |n: NodesId, prop| node_bindings(p, &p.node(n)).any(|b| b.is_prop(prop));
    (0..p.nodes.len() as u32).filter_map(move |i| {
        let n = NodesId(i);
        let role = node_bindings(p, &p.node(n)).rfind(|b| b.is_prop(PropId::AccessibilityRole))?;
        let code = p.code_at(role.expr);
        let literal = crate::direct(&code, Opcode::Str);
        let id = match literal {
            Some(id) => id,
            None if DERIVED => {
                let id = crate::direct(&code, Opcode::LoadDerive)?;
                let derive = p.derives.get(id as usize)?;
                crate::direct(&p.code_at(derive.body), Opcode::Str)?
            }
            None => return None,
        };
        if p.str(StrId(id)) != "tabpanel" {
            return None;
        }
        let mut at = enclosing(p, n);
        while let Some(a) = at {
            if binds(a, PropId::NavigationKey) {
                return binds(a, PropId::NavigationBack).then_some((i, literal.is_some()));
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
