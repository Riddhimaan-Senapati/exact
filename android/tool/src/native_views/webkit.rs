//! AndroidX WebKit for an app whose `iframe` has a `partition` or `messageOrigins`
//! (LLP 1020.002 D1 and D4).

use super::{libraries::Libraries, Result};
use exact_module_schema::{ModuleKind, ModuleSchema};
use std::path::Path;

/// The release record names the library by the package of the web view.
pub(super) const ID: &str = "@exact/webview";

macro_rules! project {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../../../hybrid/webkit/", $name)))),*]
    };
}
const PROJECT: [(&str, &str); 4] = project![
    "build.gradle",
    "settings.gradle",
    "gradle.lockfile",
    "gradle/verification-metadata.xml"
];

pub(super) fn used(plan: &exact_plan::Plan) -> bool {
    exact_core_link::reader::tabs(plan)
}

/// The library serves an element, so it adds no call or view to the record.
pub(super) fn record() -> super::Pinned {
    let schema = ModuleSchema {
        package_id: ID.into(),
        kind: ModuleKind::FirstParty,
        version: String::new(),
        doc: String::new(),
        allowed_profiles: vec![],
        coordinators: vec![],
        shapes: vec![],
        enums: vec![],
        slices: vec![],
        providers: vec![],
        operations: vec![],
        published_values: vec![],
        streams: vec![],
        views: vec![],
        activation_roots: vec![],
    };
    super::pin(ID, schema, PROJECT.map(|file| file.1))
}

pub(super) fn link(libraries: &mut Libraries, dir: &Path, min_sdk: u32) -> Result<()> {
    libraries
        .link_package(ID, &PROJECT, "<manifest/>", None, dir, min_sdk)
        .map_err(|e| {
            format!("An iframe with `partition` or `messageOrigins` links AndroidX WebKit with Gradle. {e}")
        })
}
