//! Per-occurrence call-chain site filter and prop-forwarding propagation helpers
//! for compiled-once component admission.

use crate::components::ContextKey;
use contract_syntax::{Attr, Component, Expr, Node, Span};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type UseEntry = (Span, u32, Option<ContextKey>, Option<&'static str>);
pub(crate) type UseContexts<'a> = BTreeMap<&'a str, Vec<UseEntry>>;

/// Exact per-occurrence selective retention filter.
/// Chains are interned as `(parent_id, call_span)` in `chains`, so every occurrence key is
/// `(component, span, popover_child, chain_id)` with zero `Vec<Span>` cloning.
/// `PartialEq` compares by exact `(parent, span)` ancestry even if two passes interned
/// chains in different orders.
#[derive(Debug, Clone)]
pub(crate) struct SiteFilter {
    chains: contract_syntax::inline::CallChainInterner,
    sites: BTreeMap<(String, Span, bool, u32), ContextKey>,
}

impl SiteFilter {
    pub(crate) fn new(chains: contract_syntax::inline::CallChainInterner) -> Self {
        Self {
            chains,
            sites: BTreeMap::new(),
        }
    }

    pub(crate) fn insert(
        &mut self,
        name: String,
        span: Span,
        popover: bool,
        chain: u32,
        ctx: ContextKey,
    ) {
        self.sites.insert((name, span, popover, chain), ctx);
    }

    pub(crate) fn get(&self, name: &str, span: Span, popover: bool, chain: u32) -> Option<ContextKey> {
        self.sites
            .get(&(name.to_owned(), span, popover, chain))
            .copied()
    }

    pub(crate) fn contains_instance(
        &self,
        name: &str,
        span: Span,
        popover: bool,
        instances: &[contract_syntax::Instance],
        parent: u32,
    ) -> bool {
        let Some(chain) = self.chains.lookup_instance(instances, parent) else {
            return false;
        };
        self.sites
            .contains_key(&(name.to_owned(), span, popover, chain))
    }
}

impl PartialEq for SiteFilter {
    fn eq(&self, other: &Self) -> bool {
        if self.sites.len() != other.sites.len() {
            return false;
        }
        self.sites.iter().all(|((name, span, pop, cid), ctx)| {
            if other.sites.get(&(name.clone(), *span, *pop, *cid)) == Some(ctx)
                && self.chains.same_chain(*cid, &other.chains, *cid)
            {
                return true;
            }
            let lo = (name.clone(), *span, *pop, 0u32);
            let hi = (name.clone(), *span, *pop, u32::MAX);
            other.sites.range(lo..=hi).any(|((_, _, _, ocid), octx)| {
                octx == ctx && self.chains.same_chain(*cid, &other.chains, *ocid)
            })
        })
    }
}

impl Eq for SiteFilter {}

/// Components that satisfy `direct`, or forward their own `children` into the `children` of a
/// component in the set.
pub(crate) fn holding_slot_wrappers<'a>(
    components: &'a [Component],
    direct: impl Fn(&Component) -> bool,
) -> BTreeSet<&'a str> {
    let mut held: BTreeSet<&str> = components
        .iter()
        .filter(|c| direct(c))
        .map(|c| c.name.as_str())
        .collect();
    loop {
        let before = held.len();
        for c in components {
            if held.contains(c.name.as_str()) {
                continue;
            }
            let forwards = Node::walk(&c.view).any(|n| {
                matches!(n, Node::Use { name, children, .. }
                    if held.contains(name.as_str())
                        && Node::walk(children).any(|k| matches!(k, Node::Children { .. })))
            });
            if forwards {
                held.insert(c.name.as_str());
            }
        }
        if held.len() == before {
            break;
        }
    }
    held
}

/// Propagate proved dimension/color string props upward through direct prop forwarding
/// (e.g. `Image(maxHeight)` -> `ImagePicture(maxHeight=maxHeight)`), so callers of
/// wrapper components also validate those props at their call sites.
pub(crate) fn propagate_dimension_props(
    file: &contract_syntax::File,
    keep: &BTreeSet<String>,
    dimension_props: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if dimension_props.is_empty() {
        return;
    }
    loop {
        let mut changed = false;
        for c in file.components.iter().skip(1) {
            if !keep.contains(&c.name) {
                continue;
            }
            let own_props: BTreeSet<&str> = c.props.iter().map(|p| p.name.as_str()).collect();
            let mut forwarded: Vec<String> = Vec::new();
            for node in Node::walk(&c.view) {
                let Node::Use { name, args, .. } = node else {
                    continue;
                };
                let Some(child_dims) = dimension_props.get(name) else {
                    continue;
                };
                for arg in args {
                    if !child_dims.contains(&arg.name) {
                        continue;
                    }
                    for leaf in crate::components_frames::style_results(&arg.value) {
                        if let Expr::Ident(prop, _) = leaf {
                            if own_props.contains(prop.as_str()) {
                                forwarded.push(prop.clone());
                            }
                        }
                    }
                }
            }
            if !forwarded.is_empty() {
                let entry = dimension_props.entry(c.name.clone()).or_default();
                for prop in forwarded {
                    changed |= entry.insert(prop);
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Propagate empty-string guard requirements upward through direct prop forwarding
/// (e.g. `AvatarFace(zoomId)` -> `Image(zoomId=zoomId)`), so callers of wrapper
/// components passing non-empty or dynamic `zoomId` stay selectively inline.
pub(crate) fn propagate_empty_guards(
    file: &contract_syntax::File,
    keep: &BTreeSet<String>,
    empty_guard_props: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if empty_guard_props.is_empty() {
        return;
    }
    loop {
        let mut changed = false;
        for c in file.components.iter().skip(1) {
            if !keep.contains(&c.name) {
                continue;
            }
            let own_empty_props: BTreeSet<&str> = c
                .props
                .iter()
                .filter(|p| {
                    matches!(p.ty.as_ref(), Some(contract_syntax::TypeExpr::Named(t, _)) if t == "string")
                })
                .map(|p| p.name.as_str())
                .collect();
            let mut forwarded: Vec<String> = Vec::new();
            let mut work: Vec<(&Node, Vec<&str>)> =
                c.view.iter().map(|n| (n, Vec::new())).collect();
            while let Some((node, shadowed)) = work.pop() {
                if let Node::Use { name, args, .. } = node {
                    if let Some(child_guards) = empty_guard_props.get(name) {
                        for arg in args {
                            if !child_guards.contains(&arg.name) {
                                continue;
                            }
                            let mut cur = &arg.value;
                            while let Expr::Typed(inner, ..) = cur {
                                cur = inner;
                            }
                            if let Expr::Ident(prop, _) = cur {
                                if !shadowed.contains(&prop.as_str())
                                    && own_empty_props.contains(prop.as_str())
                                {
                                    forwarded.push(prop.clone());
                                }
                            }
                        }
                    }
                }
                for (kids, binds) in node.scoped_child_lists() {
                    let mut next = shadowed.clone();
                    next.extend(binds.iter());
                    for kid in kids {
                        work.push((kid, next.clone()));
                    }
                }
            }
            if !forwarded.is_empty() {
                let entry = empty_guard_props.entry(c.name.clone()).or_default();
                for prop in forwarded {
                    changed |= entry.insert(prop);
                }
            }
        }
        if !changed {
            break;
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum SiteStep<'a> {
    Ready,
    Filter,
    Inline {
        names: BTreeSet<&'a str>,
        nested: bool,
    },
}

pub(crate) fn site_step<'a>(
    contexts: &UseContexts<'a>,
    body_sites: Vec<(&str, Span, u32, Option<ContextKey>, &'a str)>,
    allowed: Option<&SiteFilter>,
    sites: &SiteFilter,
) -> SiteStep<'a> {
    let covered = |name: &str, span, chain: u32, ctx: Option<ContextKey>| {
        ctx.is_some_and(|c| sites.get(name, span, c.popover_child, chain) == Some(c))
    };
    // A nested call needs its caller's context. Reconsider the child after
    // expanding the parent, which may expose other shareable calls.
    let mut uncovered = BTreeSet::new();
    for (name, span, chain, ctx, owner) in body_sites {
        if !covered(name, span, chain, ctx) {
            uncovered.insert(owner);
        }
    }
    if !uncovered.is_empty() {
        return SiteStep::Inline {
            names: uncovered,
            nested: true,
        };
    }
    for (&name, list) in contexts {
        if list
            .iter()
            .any(|&(span, chain, ctx, _)| !covered(name, span, chain, ctx))
        {
            if uncovered.is_empty() && allowed != Some(sites) {
                return SiteStep::Filter;
            }
            uncovered.insert(name);
        }
    }
    if uncovered.is_empty() {
        SiteStep::Ready
    } else {
        SiteStep::Inline {
            names: uncovered,
            nested: false,
        }
    }
}

#[test]
fn a_stalled_site_filter_inlines_only_the_uncovered_component() {
    let ctx = ContextKey::default();
    let span = Span::point(1, 1);
    let other = Span::point(2, 1);
    let mut contexts = UseContexts::from([
        ("Card", vec![(span, 0, Some(ctx), None)]),
        ("Label", vec![(other, 0, Some(ctx), None)]),
    ]);
    let mut retained = SiteFilter::new(contract_syntax::inline::CallChainInterner::new());
    retained.insert("Card".into(), span, false, 0, ctx);
    retained.insert("Label".into(), other, false, 0, ctx);
    assert_eq!(
        site_step(&contexts, vec![], None, &retained),
        SiteStep::Ready
    );
    // Model an expansion that left a tainted call in the tree even after filtering.
    contexts
        .get_mut("Card")
        .unwrap()
        .push((Span::point(3, 1), 0, None, Some("tainted")));
    assert_eq!(
        site_step(&contexts, vec![], None, &retained),
        SiteStep::Filter
    );
    assert_eq!(
        site_step(&contexts, vec![], Some(&retained), &retained),
        SiteStep::Inline {
            names: ["Card"].into(),
            nested: false
        }
    );
}

pub(crate) type Selection = (contract_syntax::Expanded, Vec<Component>);

/// A removed element tree adds no calls, declarations or region tags. Keep the
/// expanded calls and their argument substitutions, then check their contexts again.
pub(crate) fn prune_elements(
    file: &contract_syntax::File,
    keep: &BTreeSet<String>,
    (mut ex, called): Selection,
) -> Option<Selection> {
    use contract_syntax::inline::settled;
    if ex.folded_arms || ex.too_large {
        return None;
    }
    // Shared bodies can fold conditions independently of the expanded root.
    for c in called.iter().skip(1).filter(|c| keep.contains(&c.name)) {
        if Node::walk(&c.view)
            .any(|n| matches!(n, Node::When {cond, ..} if settled(cond).is_some()))
        {
            return None;
        }
    }
    let mut written = BTreeMap::new();
    for node in file.components.iter().flat_map(|c| Node::walk(&c.view)) {
        if let Node::When {
            span,
            cond,
            then,
            otherwise,
            ..
        } = node
        {
            if written.insert(*span, (cond, then, otherwise)).is_some() {
                return None;
            }
        }
    }
    let elements = |nodes: &[Node]| Node::walk(nodes).all(|n| matches!(n, Node::Element { .. }));
    let mut pending: Vec<_> = ex.root.view.iter_mut().collect();
    while let Some(node) = pending.pop() {
        if let Node::When {
            cond,
            then,
            otherwise,
            span,
            ..
        } = node
        {
            if let Some(on) = settled(cond) {
                let dead = if on { &mut *otherwise } else { &mut *then };
                if let Some((original, yes, no)) = written.get(span) {
                    if settled(original).is_none() {
                        if !elements(if on { no } else { yes }) || !elements(dead) {
                            return None;
                        }
                        dead.clear();
                    }
                } else if !dead.is_empty() {
                    return None;
                }
            }
        }
        pending.extend(node.child_lists_mut().flatten());
    }
    ex.decided_arms = false;
    ex.owning_arms = false;
    Some((ex, called))
}

#[test]
fn reusing_a_route_bar_matches_fresh_expansion() {
    use contract_syntax::inline::{expand, expand_selective_sites};
    let source = r#"component App:
  view:
    main:
      Screen(back=true)
      Screen(back=false)
component Screen(back: bool):
  view:
    column navigationKey="home":
      header:
        if !back:
          text "Next"
        else:
          text "Back"
        if true:
          text "Always"
        else:
          text "Still checked"
component Title:
  view:
    text "Next"
"#;
    for (body, reusable) in [("text \"Next\"", true), ("Title()", false)] {
        let file = contract_syntax::parse(&source.replacen("text \"Next\"", body, 1)).unwrap();
        let mut checked = expand(&file).unwrap();
        assert!(checked.decided_arms);
        let keep = BTreeSet::new();
        let select = |ex: &contract_syntax::Expanded| {
            let (root, called, errors) = expand_selective_sites(&file, &keep, None, true, ex);
            assert!(errors.is_empty());
            (root, called)
        };
        let cached = prune_elements(&file, &keep, select(&checked));
        assert_eq!(cached.is_some(), reusable);
        if let Some(reused) = cached {
            checked.owning_arms = false;
            assert_eq!(reused, select(&checked));
        }
    }
}

/// Attributes that name another element by its `id`.
pub(crate) const ID_REFS: &[&str] = &[
    "aria-activedescendant",
    "aria-controls",
    "aria-describedby",
    "aria-details",
    "aria-labelledby",
    "commandfor",
    "popovertarget",
];

pub(crate) fn attrs_of(n: &Node) -> impl Iterator<Item = &Attr> {
    let attrs = match n {
        Node::Element { attrs, .. } => &attrs[..],
        _ => &[],
    };
    attrs.iter()
}

/// Whether `c` names an `id` that it does not write itself in the same arm or in one around it.
pub(crate) fn names_elsewhere(c: &Component) -> bool {
    let mut arms = vec![(c.view.iter().collect::<Vec<_>>(), Vec::new())];
    while let Some((mut nodes, mut ids)) = arms.pop() {
        let (mut refs, mut inner) = (Vec::new(), Vec::new());
        while let Some(n) = nodes.pop() {
            for a in attrs_of(n) {
                if a.name == "id" {
                    ids.push(&a.value);
                } else if ID_REFS.contains(&a.name.as_str()) {
                    refs.push(&a.value);
                }
            }
            match n {
                Node::When { .. }
                | Node::Match { .. }
                | Node::MatchArms { .. }
                | Node::Each { .. } => inner.extend(n.child_lists()),
                _ => nodes.extend(n.child_lists().flatten()),
            }
        }
        let known = |id: &Expr| ids.iter().any(|at| contract_syntax::same::same(at, id));
        if !refs.into_iter().all(known) {
            return true;
        }
        arms.extend((inner.into_iter()).map(|arm| (arm.iter().collect(), ids.clone())));
    }
    false
}

/// The components that `holds` accepts, and those that call one.
pub(crate) fn holding(components: &[Component], holds: impl Fn(&Component) -> bool) -> BTreeSet<&str> {
    let names = components.iter().filter(|c| holds(c));
    let mut found: BTreeSet<_> = names.map(|c| c.name.as_str()).collect();
    loop {
        let before = found.len();
        for c in components {
            let calls =
                |n: &Node| matches!(n, Node::Use { name, .. } if found.contains(name.as_str()));
            if Node::walk(&c.view).any(calls) {
                found.insert(c.name.as_str());
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// Whether a scroller inside `n` lowers by what `n` says: it covers the sides of a window, is the
/// scroller of its route, or decides with a grouped list the ground of its route.
pub(crate) fn places_scroller(n: &Node, styles: &BTreeMap<&str, &[Attr]>) -> bool {
    let Node::Element {
        attrs, children, ..
    } = n
    else {
        return false;
    };
    let places = |a: &Attr| {
        a.name.starts_with("-exact-safe-area")
            || matches!(a.name.as_str(), "navigationScroll" | "viewport-fit")
    };
    let grouped = |n: &Node| {
        matches!(n, Node::Element { tag, attrs, .. }
            if tag == "list" && !attr_is_literal(attrs, styles, "listStyle", "none")
                && attrs.iter().any(|a| matches!(a.name.as_str(), "listStyle" | "class")))
    };
    attrs.iter().any(|a| {
        places(a)
            || a.name == "navigationKey" && Node::walk(children).any(grouped)
            || a.name == "class"
                && (a.value.walk()).any(|e| {
                    matches!(e, Expr::Ident(style, _)
                        if styles.get(style.as_str()).is_some_and(|rows| rows.iter().any(places)))
                })
    })
}

pub(crate) fn attr_is_literal(
    attrs: &[Attr],
    styles: &BTreeMap<&str, &[Attr]>,
    name: &str,
    expected: &str,
) -> bool {
    if let Some(a) = attrs.iter().rev().find(|a| a.name == name) {
        return matches!(&a.value, Expr::Str(s, _) if s == expected);
    }
    let Some(Expr::Ident(class_name, _)) =
        attrs.iter().find(|a| a.name == "class").map(|a| &a.value)
    else {
        return false;
    };
    styles
        .get(class_name.as_str())
        .and_then(|rows| rows.iter().rev().find(|a| a.name == name))
        .is_some_and(|a| matches!(&a.value, Expr::Str(s, _) if s == expected))
}

/// Whether a `list` lowers by the element at the root of its rows, which a call hides: a
/// virtualized list reads its size and margins, and `reorderdrop` the size of a tile.
