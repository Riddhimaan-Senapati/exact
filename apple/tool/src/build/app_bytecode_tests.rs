use super::*;
use exact_plan::Value;

#[test]
fn packages_the_authored_import_and_never_rescues_a_failed_edit() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let source = dir.join("app.contract");
    fs::write(&source, "type Status = { label: string }\ncomponent App:\n  resource reading = readStatus() as shape Status else empty()\n  view:\n    text reading.label\n").unwrap();
    let (plan, map) = contract::compile_path_mapped(&source).unwrap();
    let resolve_here = || resolve(dir, &plan, &map, false, false);
    assert!(resolve_here().is_err());
    fs::write(dir.join("app.ibc"), b"legacy").unwrap();
    assert_eq!(resolve_here().unwrap().unwrap(), b"legacy");
    fs::remove_file(dir.join("app.ibc")).unwrap();
    fs::write(
        dir.join("app.ts"),
        "import { label } from './status'; export function readStatus() { return { label }; }",
    )
    .unwrap();
    let product = tempfile::tempdir().unwrap();
    for value in ["first", "second"] {
        fs::write(
            dir.join("status.ts"),
            format!("export const label = '{value}';"),
        )
        .unwrap();
        if exact_js_ts_build::Tools::resolve().is_err() {
            assert!(resolve_here().unwrap_err().contains("EXACT_TS_TOOLS_DIR"));
            return;
        }
        let bytecode = resolve_here().unwrap().unwrap();
        super::super::delivery::stage_bundle_assets(
            product.path(),
            Some(b"{}"),
            None,
            &plan.encode(),
            Some(&bytecode),
        )
        .unwrap();
        let installed = fs::read(product.path().join("app.ibc")).unwrap();
        let assets: std::collections::BTreeMap<String, exact_delivery::Blob> =
            serde_json::from_slice(&fs::read(product.path().join("delivery-assets.json")).unwrap())
                .unwrap();
        use sha2::{Digest, Sha256};
        assert_eq!(
            assets["app.ibc"].sha256,
            <[u8; 32]>::from(Sha256::digest(&installed))
        );
        let mut carrier = exact_js_ibex::IbexAppCarrier::from_bytes(
            &plan.encode(),
            installed,
            Default::default(),
        )
        .unwrap();
        let reply = carrier
            .invoke_bytes("readStatus", &Value::list(vec![]).to_bytes())
            .unwrap()
            .0;
        assert_eq!(
            Value::from_bytes(&reply).unwrap(),
            Value::record(vec![value.into()])
        );
        if value == "first" {
            assert!(!dir.join("app.ibc").exists());
            fs::write(dir.join("app.ibc"), bytecode).unwrap();
        }
    }
    fs::write(dir.join("status.ts"), "export const label = ;").unwrap();
    assert!(resolve_here().is_err());
    fs::write(&source, "component App:\n  view:\n    text \"Ready\"\n").unwrap();
    let (plain, map) = contract::compile_path_mapped(&source).unwrap();
    assert!(resolve(dir, &plain, &map, false, false).unwrap().is_none());
    super::super::delivery::stage_bundle_assets(
        product.path(),
        Some(b"{}"),
        None,
        &plain.encode(),
        None,
    )
    .unwrap();
    assert!(!product.path().join("app.ibc").exists());
}

#[test]
fn public_settings_share_contract_values_and_reach_bytecode() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.settings","name":"Settings"},"env":["EXACT_TEST_PUBLIC_API_BASE","EXACT_TEST_PUBLIC_LABEL","EXACT_TEST_PUBLIC_MISSING"]}"#,
    );
    write(
        "app.contract",
        r#"api demo:
  url "{env:EXACT_TEST_PUBLIC_API_BASE}"
  source ping() -> string:
    get "/ping"
component App:
  resource title = readTitle() as shape string
  view:
    text title
"#,
    );
    write(
        ".env",
        "EXACT_TEST_PUBLIC_API_BASE=https://api.example\nEXACT_TEST_PUBLIC_LABEL=old",
    );
    write("app.ts", "export { readTitle } from './title';");
    write(
        "title.ts",
        r#"export function readTitle() {
  return [
    import.meta.env.EXACT_TEST_PUBLIC_API_BASE,
    import.meta.env.EXACT_TEST_PUBLIC_LABEL,
    import.meta.env.EXACT_TEST_PUBLIC_MISSING ?? "unset",
  ].join(" ");
}"#,
    );
    let (plan, map) = contract::compile_path_mapped(&dir.join("app.contract")).unwrap();
    write(
        ".env",
        "EXACT_TEST_PUBLIC_API_BASE=https://changed.example\nEXACT_TEST_PUBLIC_LABEL=old",
    );
    for (dev, label) in [(false, "first"), (true, "second")] {
        write(".env.local", &format!("EXACT_TEST_PUBLIC_LABEL={label}"));
        let bytes = resolve(dir, &plan, &map, dev, false).unwrap().unwrap();
        let mut carrier =
            exact_js_ibex::IbexAppCarrier::from_bytes(&plan.encode(), bytes, Default::default())
                .unwrap();
        let reply = carrier
            .invoke_bytes("readTitle", &Value::list(vec![]).to_bytes())
            .unwrap()
            .0;
        assert_eq!(
            Value::from_bytes(&reply).unwrap(),
            Value::from(format!("https://api.example {label} unset"))
        );
    }
}

#[test]
fn the_bytecode_keeps_secrets_that_no_header_reserves() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    write(
        "app.contract",
        r#"source profile() -> string:
  url "https://api.example.test/me"
  header "Authorization" "Bearer {secret:api.token}"
component App:
  resource me = profile() as shape string
  mutation reply as shape string
  action add:
    send reply = keep()
  view:
    column:
      text me
      button("Add", press=add)
"#,
    );
    let (plan, map) = contract::compile_path_mapped(&dir.join("app.contract")).unwrap();
    let app = |name: &str| {
        format!(
            r#"import {{ read }} from "exact:secrets"
export const grants = "secret.keep {name}"
export async function keep(): Promise<string> {{
  return (await read("{name}")) ?? ""
}}"#
        )
    };
    write("app.ts", &app("totp.entries"));
    let bytes = resolve(dir, &plan, &map, false, false).unwrap().unwrap();
    assert!(super::super::app_secrets(Some(&bytes)));
    assert_eq!(
        exact_js_ibex::secret_grants(&bytes).unwrap(),
        ["secret.keep totp.entries"]
    );
    let mut unkept =
        exact_js_ibex::IbexAppCarrier::from_bytes(&plan.encode(), bytes, Default::default())
            .unwrap();
    let call = unkept.invoke_bytes("keep", &Value::list(vec![]).to_bytes());
    let refused = format!("{:?}", call.map(drop));
    assert!(refused.contains("cannot load `exact:secrets`"), "{refused}");
    write("app.ts", &app("api.token"));
    let refused = resolve(dir, &plan, &map, false, false).unwrap_err();
    assert!(
        refused.contains("reserved by a request header"),
        "{refused}"
    );
    write(
        "app.ts",
        "export async function keep(): Promise<string> { return \"\" }",
    );
    let plain = resolve(dir, &plan, &map, false, false).unwrap().unwrap();
    assert!(!super::super::app_secrets(Some(&plain)));
}
