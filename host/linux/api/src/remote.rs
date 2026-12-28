//! The addresses a Linux app may open or read, and the requests its plan may declare.
use super::{
    clock,
    streams::{declared_url, sends_headers, socket_message},
    App, Provider,
};
use exact_plan::Plan;

pub const LOOPBACK_CLIENT_HEADER: &str = "X-Exact-Loopback-Client";

/// A public client identifier for a numeric loopback service.
pub fn loopback_client(url: &str, value: &str) -> bool {
    url.starts_with("http://")
        && read_url(url)
        && (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// The compiler expands path arguments. An argument must never select an authority.
pub fn read_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    if host.contains(['@', '{', '}']) || url.contains(['#', '\\']) {
        return false;
    }
    let Ok(authority) = host.parse::<http::uri::Authority>() else {
        return false;
    };
    let name = authority.host();
    if name.is_empty() || (name.len() != host.len() && authority.port_u16().is_none()) {
        return false;
    }
    match scheme {
        "https" => true,
        "http" => matches!(name, "127.0.0.1" | "[::1]"),
        _ => false,
    }
}

/// Whether `url` is what [`read_url`] accepts, with the scheme of a WebSocket.
pub fn socket_url(url: &str) -> bool {
    let rest = url.strip_prefix("ws");
    rest.is_some_and(|rest| read_url(&format!("http{rest}")))
}

/// The address rule for WebSocket sources on both desktop hosts.
pub fn invalid_socket_url(url: &str) -> Option<&'static str> {
    (url.starts_with("ws") && !socket_url(url)).then_some(
        "Use wss:// for a WebSocket, or ws:// on a numeric loopback address (127.0.0.1 or [::1]) in a development build.",
    )
}

pub fn web_link(value: &str) -> bool {
    let base = value.split('#').next().unwrap_or_default();
    value.starts_with("https://") && read_url(base) && value.chars().all(|c| !c.is_control())
}

// Reserve host facts before matching operations. A URL cannot claim the
// same slot and a second slot cannot masquerade as the same source.
pub(crate) fn window_sources(
    app: &App,
    plan: &Plan,
    provider: Provider,
) -> Result<std::collections::BTreeSet<usize>, String> {
    let mut ids = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for (id, source) in plan.sources.iter().enumerate() {
        let name = plan.str(source.name);
        if !names.insert(name) {
            return Err("duplicate Linux data source".into());
        }
        if matches!(name, "exactPage" | "exactViewport") {
            if !provider.data_commands() && !plan.split_source(source.name) {
                return Err("Linux window facts require a window presenter".into());
            }
            ids.insert(id);
        }
        if name == "exactTime" && clock(app, plan) {
            ids.insert(id);
        }
        if name == "exactSurface" && app.surfaces.is_some() {
            ids.insert(id);
        }
    }
    Ok(ids)
}

pub(crate) fn network(app: &App, plan: &Plan) -> Result<(), String> {
    if app.provider(plan).submits() && plan.app_id != app.id {
        return Err("use the declared app id for Linux submissions".into());
    }
    let mut sources = window_sources(app, plan, app.provider(plan))?;
    for call in plan.modules.iter() {
        if call.source.0 as usize >= plan.sources.len() || !sources.insert(call.source.0 as usize) {
            return Err("each Linux module operation needs its own source".into());
        }
    }
    for read in plan.fetches.iter() {
        let method = plan.str(read.method);
        let body = plan.str(read.body);
        let source = plan
            .sources
            .get(read.source.0 as usize)
            .ok_or("missing Linux source")?
            .name;
        if method != "GET" && plan.resources.iter().any(|r| r.source == source) {
            let query = match body {
                "graphql" => {
                    exact_plan::launch_set::is_readonly_graphql_document(plan.str(read.document))
                }
                "json" => plan
                    .fetch_parts(read.params)
                    .any(|(name, _)| name == "query"),
                _ => false,
            };
            if method != "POST" || !query {
                return Err("a Linux resource needs GET or a read-only GraphQL POST".into());
            }
        }
        // The connection carries the message, so it has no address of its own.
        let message = socket_message(&app.streams, plan, &read);
        let url = plan.str(read.url);
        let mut client = false;
        let mut content = false;
        let ordinary_headers = plan.fetch_parts(read.headers).all(|(name, value)| {
            if name.eq_ignore_ascii_case(LOOPBACK_CLIENT_HEADER)
                && !client
                && loopback_client(url, value)
            {
                client = true;
                true
            } else if name.eq_ignore_ascii_case("content-type") && !content && !body.is_empty() {
                content = true;
                value == "application/json"
            } else {
                false
            }
        });
        let valid = match method {
            _ if message => true,
            "GET" => {
                body.is_empty() && (ordinary_headers || sends_headers(&app.streams, plan, &read))
            }
            "POST" | "PATCH" => matches!(body, "" | "json" | "graphql") && ordinary_headers,
            _ => false,
        };
        if !valid
            || !sources.insert(read.source.0 as usize)
            || plan.str(read.origin) == Plan::SERVING_ORIGIN
            || !(message || declared_url(&app.streams, plan, &read))
        {
            if let Some(why) = invalid_socket_url(plan.str(read.url)) {
                return Err(format!("Linux cannot open `{}`. {why}", plan.str(read.url)));
            }
            return Err("Linux needs GET or a JSON POST or PATCH over HTTPS or numeric loopback HTTP. Only numeric loopback HTTP accepts the X-Exact-Loopback-Client header with a fixed client name.".into());
        }
    }
    if sources.len() != plan.sources.len() {
        return Err("Linux needs a declared URL for every remote source".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_identifier_admission_is_limited_to_numeric_loopback() {
        let app: App =
            serde_json::from_str(r#"{"id":"dev.example.client","name":"Client","dev":true}"#)
                .unwrap();
        let check = |url, name, value| {
            let plan = contract::compile(&format!(
                r#"source mailbox() -> string:
  url "{url}"
  header "{name}" "{value}"

component Inbox:
  resource subject = mailbox() as shape string
  view:
    text subject
"#
            ))
            .unwrap();
            network(&app, &plan).is_ok()
        };
        assert!(check(
            "http://127.0.0.1:1/mailbox",
            LOOPBACK_CLIENT_HEADER,
            "mail-reader"
        ));
        assert!(check(
            "http://[::1]:1/mailbox",
            LOOPBACK_CLIENT_HEADER,
            "mail-reader"
        ));
        assert!(!check(
            "https://example.test/mailbox",
            LOOPBACK_CLIENT_HEADER,
            "mail-reader"
        ));
        assert!(!check(
            "http://127.0.0.1:1/mailbox",
            "Authorization",
            "mail-reader"
        ));
        assert!(!check(
            "http://127.0.0.1:1/mailbox",
            LOOPBACK_CLIENT_HEADER,
            "two words"
        ));
    }
}
