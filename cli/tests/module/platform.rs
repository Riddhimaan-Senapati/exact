//! A local package that only some hosts use (LLP 1258.003 D4).

use super::run;
use exact_module_schema::local::Release;
use exact_op::Verdict;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const PACKAGE: &str = "local/item-entry";
const SOURCE: &str = r#"use item-entry from "local/item-entry"
type Page = { platform: string }
component App:
  resource page = exactPage() as shape Page
  state code = ""
  action enter(value: string):
    code = value
  view:
    column:
      if page.platform != "android":
        item-entry(prompt="Enter item code", entered=enter, width="100%", height=44)
      text code
"#;
const USE: &str = "item-entry(";

/// The search field of Shop, which needs a grant here and has no provider for Android.
fn shop() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/shop/modules/item-entry");
    let module = dir.path().join("modules/item-entry");
    for file in [
        "ios/ItemEntry.swift",
        "macos/ItemEntry.swift",
        "web/index.mjs",
    ] {
        fs::create_dir_all(module.join(file).parent().unwrap()).unwrap();
        fs::copy(shop.join(file), module.join(file)).unwrap();
    }
    let declared = fs::read_to_string(shop.join("module.contract")).unwrap();
    let declared = declared.replace("module:\n", "module:\n  requires media.camera\n");
    fs::write(module.join("module.contract"), declared).unwrap();
    fs::write(dir.path().join("app.contract"), SOURCE).unwrap();
    manifest(dir.path(), json!({"grants": ["media.camera"]}));
    dir
}

fn manifest(app: &Path, more: Value) {
    let mut all = json!({"app": {"id": "org.example.shop", "name": "Shop"},
        "packages": [PACKAGE],
        "apple": {"permissions": {"NSCameraUsageDescription": "Reads item codes"}}});
    let more = more.as_object().unwrap().clone();
    all.as_object_mut().unwrap().extend(more);
    fs::write(app.join("app.json"), all.to_string()).unwrap();
}

fn omit_view_on(app: &Path, host: &str) -> String {
    let source = SOURCE.replace("\"android\"", &format!("{host:?}"));
    fs::write(app.join("app.contract"), &source).unwrap();
    source
}

/// What `host` selects, as its receipt has it.
fn release(app: &Path, host: &str) -> Release {
    let out = run(app, &format!("module inspect {host}"));
    assert_eq!(out.verdict, Verdict::Pass, "{host}: {:?}", out.findings);
    serde_json::from_value(out.result["surface"].clone()).unwrap()
}

fn selects(release: &Release) -> bool {
    let named = release.implementations.contains_key(PACKAGE);
    assert_eq!(named, !release.surface.entries.is_empty(), "{release:?}");
    assert_eq!(named, !release.grants.is_empty(), "{release:?}");
    named
}

#[test]
fn a_host_that_never_shows_a_view_selects_nothing_of_its_package() {
    let dir = shop();
    let app = dir.path();
    for host in ["ios", "macos", "web", "android"] {
        assert_eq!(selects(&release(app, host)), host != "android", "{host}");
    }
    assert_eq!(run(app, "check android").verdict, Verdict::Pass);
    // Only a host that shows the view needs the grant.
    manifest(app, json!({}));
    assert_eq!(run(app, "check android").verdict, Verdict::Pass);
    assert_ne!(run(app, "check ios").verdict, Verdict::Pass);

    omit_view_on(app, "web");
    assert!(!selects(&release(app, "web")));
}

#[test]
fn a_reachable_view_without_a_provider_is_refused_where_it_is_used() {
    let dir = shop();
    let app = dir.path();
    let source = omit_view_on(app, "web");
    let out = run(app, "check android");
    let [finding] = &out.findings[..] else {
        panic!("{:?}", out.findings);
    };
    let range = finding.range.as_ref().unwrap();
    assert_eq!(range.file, "app.contract", "{finding:?}");
    assert_eq!(range.start, source.find(USE).unwrap(), "{finding:?}");
    let message = &finding.message;
    assert!(message.contains("modules/item-entry/android/"), "{message}");
}

#[test]
fn link_keeps_a_package_that_no_arm_of_the_host_uses() {
    let dir = shop();
    let app = dir.path();
    let omitted = release(app, "android");
    manifest(app, json!({"grants": ["media.camera"], "link": [PACKAGE]}));
    // Nothing on Android uses it, so app.json is the place to change.
    let out = run(app, "check android");
    assert_eq!(out.text.lines().next(), Some("app.json:0: check.finding"));

    let provider = app.join("modules/item-entry/android/ItemEntry.kt");
    fs::create_dir_all(provider.parent().unwrap()).unwrap();
    let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/shop/modules/item-entry");
    fs::copy(shop.join("android/ItemEntry.kt"), &provider).unwrap();
    let retained = release(app, "android");
    assert!(selects(&retained));

    // An update shows the view on Android. Only the binary that holds the package takes it.
    manifest(app, json!({"grants": ["media.camera"]}));
    assert!(!selects(&release(app, "android")));
    omit_view_on(app, "web");
    let update = release(app, "android");
    retained.check(&update).unwrap();
    let refused = omitted.check(&update).unwrap_err();
    assert!(
        refused.contains("is not linked in this artifact"),
        "{refused}"
    );
}

#[test]
fn partitioning_an_android_frame_adds_webkit_to_its_receipt() {
    let dir = shop();
    let app = dir.path();
    let frame = r#"iframe src="https://example.com/" height=200"#;
    for (partition, linked) in [("", false), (r#" partition="persist:work""#, true)] {
        let source = format!("{SOURCE}      {frame}{partition}\n");
        fs::write(app.join("app.contract"), source).unwrap();
        let android = release(app, "android");
        let webkit = android.implementations.contains_key("@exact/webview");
        assert_eq!(webkit, linked, "{partition}");
    }
}
