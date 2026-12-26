//! What a host says about a property or an event that it cannot carry.

use super::*;

pub(crate) fn access_actions_refusal(target: &str, span: Span) -> Option<CompileError> {
    (!matches!(target, "web" | "ios" | "macos" | "android")).then(|| contract_lower::LowerError {
        id: "lower-attr-tag",
        span,
        message: format!("`{target}` cannot offer another button's press on an element. Remove `aria-actions`. The buttons it names stay available on their own."),
    }.into())
}

pub(crate) fn text_language_refusal(target: &str, span: Span) -> Option<CompileError> {
    (!matches!(target, "web" | "linux" | "android")).then(|| contract_lower::LowerError {
        id: "lower-attr-tag",
        span,
        message: format!("`{target}` cannot choose glyphs and line breaks by `lang`. Remove `lang` to use the system's language. The web, Linux and Android typeset a text in the language of the nearest `lang`."),
    }.into())
}

pub(crate) fn scroll_clip_margin_refusal(target: &str, span: Span) -> Option<CompileError> {
    (!matches!(target, "web" | "android")).then(|| contract_lower::LowerError {
        id: "lower-attr-tag",
        span,
        message: format!("`{target}` cuts the content of a `scroll` at its edges. Remove `-exact-scroll-clip-margin` and leave room for a shadow inside the `scroll`, such as `padding-top=8 padding-bottom=8`, which makes it 16 taller. The web and Android draw past the edges."),
    }.into())
}

pub(crate) fn form_width_refusal(target: &str, span: Span) -> Option<CompileError> {
    (!matches!(target, "ios" | "macos" | "web")).then(|| name_error(
        "route-sizing",
        format!("`{target}` cannot set a form sheet’s preferred width. Omit `width` to use the platform size."),
        span,
    ))
}

pub(crate) fn list_action_refusal(target: &str, span: Span) -> Option<CompileError> {
    (!matches!(target, "ios" | "macos")).then(|| contract_lower::LowerError {
        id: "lower-handler-type", span,
        message: format!("`{target}` cannot complete a `ListActionEvent`. Pass the row key to an explicit button, for example `press=archive(card.id)` with `action archive(id: string)`, and send `archiveCards([id])`."),
    }.into())
}

pub(crate) fn can_select_rows(target: &str) -> bool {
    matches!(target, "ios" | "macos")
}

pub(crate) fn list_selection_refusal(target: &str, span: Span) -> CompileError {
    contract_lower::LowerError {
        id: "lower-attr-tag",
        message: format!("List `bind` is unavailable on `{target}`. Remove `bind`, keep selected IDs in app state and use a button to toggle each row."),
        span,
    }.into()
}

/// Only the Apple hosts hide a split's pane and hear the system hide it.
pub(crate) fn pane_choice_refusal(target: &str, name: &str, span: Span) -> Option<CompileError> {
    let read = if can_read_split(target) {
        " `splitCollapsed` tells whether the split shows one column."
    } else {
        ""
    };
    (!matches!(target, "ios" | "macos")).then(|| {
        let message =
            format!("`{target}` cannot hide a split's pane. Keep {name} for iOS and macOS.{read}");
        name_error("route-split-target", message, span)
    })
}
