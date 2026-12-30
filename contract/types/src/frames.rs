//! The frames a `for`, a `match`, an `if` and a `let` push, and a record's
//! field as a member reads it: one code path for lowering (`contract-lower`'s
//! `Node::Each`, `Node::Match`, `Node::When`, `expr::compile`) and the design
//! server's write check (`theme::scan`, `theme::rows::typed`), so the two
//! type a row alike.

use crate::{Ref, Scope, Shapes, Ty};

impl Scope {
    /// A `for`'s frame over a list typed `list`: its item the `t` of `[t]`,
    /// not known for any other type, and its position when named. Lowering
    /// and the design server's write check push it alike.
    pub fn push_each_of(&mut self, item: &str, index: Option<&str>, list: Ty) {
        let ty = match list {
            Ty::List(t) | Ty::BoundedList(t, _) => *t,
            _ => Ty::Unknown,
        };
        self.push_each(item, index, ty);
    }

    /// A `match`'s `some` arm's frame over a subject typed `subject`: its
    /// binding the `t` of `t?`, not known for any other type.
    pub fn push_some_of(&mut self, name: &str, subject: Ty) {
        let ty = match subject {
            Ty::Option(t) => *t,
            _ => Ty::Unknown,
        };
        self.push_region(Some((name.to_string(), Ref::Bound(0), ty)));
    }

    /// A region's frame that binds nothing: an `if`'s arms, a `match`'s
    /// `none` arm.
    pub fn push_none(&mut self) {
        self.push_region(None);
    }

    /// A `let`'s frame: its name, the local `index`, typed `ty`.
    pub fn push_let(&mut self, name: &str, index: u32, ty: Ty) {
        self.push(vec![(name.to_string(), Ref::Local(index), ty)]);
    }

    /// Add a local to a cloned action block. The block drops its whole scope
    /// on exit, so adjacent declarations can share a frame and its name index.
    pub fn bind_action_let(&mut self, name: &str, index: u32, ty: Ty) {
        let binding = (name.to_owned(), Ref::Local(index), ty);
        if let Some(frame) = self.frames.last_mut().and_then(std::sync::Arc::get_mut) {
            // Regions affect depth. A duplicate still shadows its earlier
            // declaration while the checker recovers from the error.
            if !frame.region && frame.find(name).is_none() {
                frame.push_name(binding);
                return;
            }
        }
        self.push(vec![binding]);
    }
}

impl Shapes {
    /// `obj.name`'s position and type, `obj` a value typed `obj`: a field of
    /// its record, as `expr::compile` reads `Expr::Member` and the design
    /// server's write check types it; `None` for a non-record or a missing
    /// field.
    pub fn member(&self, obj: &Ty, name: &str) -> Option<(usize, &Ty)> {
        match obj {
            Ty::Record(shape) => self.field(shape, name),
            _ => None,
        }
    }
}

#[test]
fn block_locals_preserve_regions_captures_and_shadowing() {
    let mut scope = Scope::default();
    scope.push_each("item", None, Ty::Number);
    for i in 0..32 {
        scope.bind_action_let(&format!("n{i}"), i, Ty::Number);
    }
    assert_eq!(scope.frames.len(), 2);
    let captured = scope.clone();
    scope.bind_action_let("next", 32, Ty::Number);
    scope.bind_action_let("next", 33, Ty::Bool);
    scope.push_none();
    assert_eq!(scope.lookup("item").unwrap().0, Ref::Item(1));
    assert_eq!(scope.lookup("n21").unwrap().0, Ref::Local(21));
    assert_eq!(scope.lookup("next"), Some((Ref::Local(33), &Ty::Bool)));
    assert_eq!(captured.lookup("next"), None);
}
