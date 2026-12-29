//! End-to-end session isolation and persistence test for the opt-in `local/kv-storage`
//! provider running in `IbexAppCarrier` with frozen intrinsics (`EngineConfig::default()`).
use exact_engine_api::Reply;
use exact_js_api::EngineConfig;
use exact_js_ibex::{IbexAppCarrier, LocalCall, LocalRequest};
use exact_js_ibex_compile::compile_module;
use exact_plan::builder::PlanBuilder;
use exact_plan::{TypeKind, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const APP_TS: &str = r#"
const pending = new Map();
function invoke(op: string, args: unknown) {
    return new Promise((resolve, reject) => {
        const id = __exact_turn_host(op, JSON.stringify(args));
        pending.set(id, [resolve, reject]);
    });
}
export function __exactLocalPump(): boolean {
    const result = __exact_turn_host("poll", "");
    if (!result) return false;
    const split = result.indexOf(":");
    const id = result.slice(0, split);
    const pair = pending.get(id);
    pending.delete(id);
    const payload = result.slice(split + 2);
    if (result.charAt(split + 1) === "+") pair[0](JSON.parse(payload));
    else pair[1](new Error(payload));
    return true;
}
export function intrinsicsFrozen(): boolean {
    return Object.isFrozen(Object.prototype) && Object.isFrozen(Array.prototype);
}
export function saveDraft(key: string, value: string) {
    return invoke("local/kv-storage#setItem", { key, value, persistent: false });
}
export function loadDraft(key: string) {
    return invoke("local/kv-storage#getItem", { key, persistent: false }).then((v: any) => v === null ? "" : v);
}
export function savePreference(key: string, value: string) {
    return invoke("local/kv-storage#setItem", { key, value, persistent: true });
}
export function loadPreference(key: string) {
    return invoke("local/kv-storage#getItem", { key, persistent: true }).then((v: any) => v === null ? "" : v);
}
"#;

struct SessionProvider {
    session_values: BTreeMap<String, String>,
    persistent_dir: PathBuf,
}

impl SessionProvider {
    fn new(persistent_dir: &Path) -> Self {
        Self {
            session_values: BTreeMap::new(),
            persistent_dir: persistent_dir.to_path_buf(),
        }
    }

    fn handle(&mut self, req: &LocalRequest) -> Result<Vec<u8>, String> {
        assert_eq!(req.package, "local/kv-storage");
        let Value::List(args) = Value::from_bytes(&req.args).map_err(|e| e.to_string())? else {
            return Err("expected list".into());
        };
        let [Value::Record(fields)] = args.as_slice() else {
            return Err("expected options record".into());
        };
        match req.operation.as_str() {
            // Record fields are sorted lexicographically: (key, persistent)
            "getItem" => {
                let [key, Value::Bool(persistent)] = fields.as_slice() else {
                    return Err("bad getItem args".into());
                };
                let key = key.as_str().ok_or("key must be string")?;
                let found = if *persistent {
                    std::fs::read_to_string(self.persistent_dir.join(key)).ok()
                } else {
                    self.session_values.get(key).cloned()
                };
                let value = match found {
                    Some(v) => Value::some(Value::str(&v)),
                    None => Value::Option(None),
                };
                Ok(value.to_bytes())
            }
            // Record fields are sorted lexicographically: (key, persistent, value)
            "setItem" => {
                let [key, Value::Bool(persistent), val] = fields.as_slice() else {
                    return Err("bad setItem args".into());
                };
                let key = key.as_str().ok_or("key must be string")?;
                let val = val.as_str().ok_or("value must be string")?;
                if *persistent {
                    std::fs::create_dir_all(&self.persistent_dir).map_err(|e| e.to_string())?;
                    std::fs::write(self.persistent_dir.join(key), val)
                        .map_err(|e| e.to_string())?;
                } else {
                    self.session_values.insert(key.to_owned(), val.to_owned());
                }
                Ok(Value::Bool(true).to_bytes())
            }
            other => Err(format!("unexpected op {other}")),
        }
    }
}

fn open_carrier() -> IbexAppCarrier {
    let mut b = PlanBuilder::new(0, 0);
    let str_t = b.primitive(TypeKind::String);
    let bool_t = b.primitive(TypeKind::Bool);
    let opt_str_t = b.option(str_t);
    let get_opts = b.record("GetItemArgs", &[("key", str_t), ("persistent", bool_t)]);
    let set_opts = b.record(
        "SetItemArgs",
        &[("key", str_t), ("persistent", bool_t), ("value", str_t)],
    );
    b.source("intrinsicsFrozen", &[], bool_t);
    b.source("saveDraft", &[str_t, str_t], bool_t);
    b.source("loadDraft", &[str_t], str_t);
    b.source("savePreference", &[str_t, str_t], bool_t);
    b.source("loadPreference", &[str_t], str_t);
    let get_src = b.source("getItem", &[get_opts], opt_str_t);
    b.module(
        get_src,
        ("kv-storage", "local/kv-storage"),
        "getItem",
        true,
        false,
        "",
        "",
        "",
    );
    let set_src = b.source("setItem", &[set_opts], bool_t);
    b.module(
        set_src,
        ("kv-storage", "local/kv-storage"),
        "setItem",
        true,
        false,
        "",
        "",
        "",
    );
    let ibc = compile_module("app.ts", APP_TS).unwrap().bytes;
    let config = EngineConfig::default();
    assert!(config.freeze_intrinsics);
    IbexAppCarrier::from_plan(b.finish().unwrap(), ibc, config).unwrap()
}

fn run_call(
    carrier: &IbexAppCarrier,
    provider: &mut SessionProvider,
    name: &str,
    args: Vec<Value>,
) -> Value {
    let mut call: LocalCall = carrier.start_local_call(name, &Value::list(args).to_bytes());
    loop {
        if let Some(Reply::Called(result)) = call.take_reply() {
            let bytes = result.expect("call succeeded");
            return Value::from_bytes(&bytes).unwrap();
        }
        let requests = call.take_requests();
        assert!(!requests.is_empty(), "call stalled with no requests");
        for req in requests {
            let reply = provider.handle(&req);
            call.complete(req.id, reply).unwrap();
        }
    }
}

#[test]
fn kv_storage_keeps_intrinsics_frozen_isolates_sessions_and_persists_across_relaunch() {
    let dir_path = std::env::temp_dir().join(format!("exact-kv-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir_path);
    std::fs::create_dir_all(&dir_path).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir_path.clone());
    let carrier_a = open_carrier();
    let carrier_b = open_carrier();
    let mut session_a = SessionProvider::new(&dir_path);
    let mut session_b = SessionProvider::new(&dir_path);

    // Intrinsics stay frozen in every session.
    assert_eq!(
        run_call(&carrier_a, &mut session_a, "intrinsicsFrozen", vec![]),
        Value::Bool(true)
    );

    // Two sessions have separate session values.
    assert_eq!(
        run_call(
            &carrier_a,
            &mut session_a,
            "saveDraft",
            vec![Value::str("note"), Value::str("alpha")]
        ),
        Value::Bool(true)
    );
    assert_eq!(
        run_call(
            &carrier_a,
            &mut session_a,
            "loadDraft",
            vec![Value::str("note")]
        ),
        Value::str("alpha")
    );
    assert_eq!(
        run_call(
            &carrier_b,
            &mut session_b,
            "loadDraft",
            vec![Value::str("note")]
        ),
        Value::str("")
    );

    // Persistent values survive relaunch; session values do not.
    assert_eq!(
        run_call(
            &carrier_a,
            &mut session_a,
            "savePreference",
            vec![Value::str("theme"), Value::str("dark")]
        ),
        Value::Bool(true)
    );
    drop(carrier_a);
    drop(session_a);

    let relaunched_carrier = open_carrier();
    let mut relaunched_session = SessionProvider::new(&dir_path);
    assert_eq!(
        run_call(
            &relaunched_carrier,
            &mut relaunched_session,
            "loadDraft",
            vec![Value::str("note")]
        ),
        Value::str("")
    );
    assert_eq!(
        run_call(
            &relaunched_carrier,
            &mut relaunched_session,
            "loadPreference",
            vec![Value::str("theme")]
        ),
        Value::str("dark")
    );
}
