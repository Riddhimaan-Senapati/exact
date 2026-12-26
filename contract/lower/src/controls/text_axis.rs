//! `-exact-text-axis` (LLP 1245.001 D4).

use crate::{err, LowerError};
use contract_syntax::{Attr, Expr};

/// Wrapping needs the height of the lines and an `input` whose native control is a plain editor.
pub(super) fn vertical(tag: &str, attrs: &[Attr]) -> Result<(), LowerError> {
    let last = |name: &str| attrs.iter().rev().find(|a| a.name == name);
    let Some(axis) = last("-exact-text-axis") else {
        return Ok(());
    };
    let says = |a: &Attr, words: &[&str]| matches!(&a.value, Expr::Str(v, _) if words.iter().any(|w| v.eq_ignore_ascii_case(w)));
    let (id, message) = if tag != "input" {
        (
            "lower-attr-tag",
            "`-exact-text-axis` belongs to an `input`. A `textarea` wraps its lines without it",
        )
    } else if !says(axis, &["vertical"]) {
        (
            "lower-attr-value",
            "`-exact-text-axis` takes the literal \"vertical\"",
        )
    } else if last("type").is_some_and(|a| !says(a, &["text", "url", "email"])) {
        (
            "lower-attr-tag",
            "`-exact-text-axis` belongs to an `input` with the literal `type` \"text\", \"url\" or \"email\", or none",
        )
    } else if !last("field-sizing").is_some_and(|a| says(a, &["content"])) {
        (
            "lower-attr-value",
            "`-exact-text-axis=\"vertical\"` needs the literal `field-sizing=\"content\"`, which gives the field the height of its lines. Limit it with `max-height`",
        )
    } else {
        return Ok(());
    };
    err(id, message, axis.span)
}
