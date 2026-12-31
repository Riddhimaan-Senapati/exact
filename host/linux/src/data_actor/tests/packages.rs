//! The client beside a package that both parts of app.ts call.
use super::*;
use crate::providers::{Context, Fields, Json, Package, Service, Services, SessionGrants, Target};
use exact_module_schema::local;

/// It says what it runs. "held" waits for the test.
struct Meter(mpsc::Sender<String>, mpsc::Receiver<()>);

impl Service for Meter {
    fn invoke(&mut self, call: &Context, name: &str, args: &Fields) -> Result<Json, String> {
        let word = args["word"].as_str().unwrap();
        self.0.send(format!("{name} {word}")).unwrap();
        if word == "held" {
            self.1.recv_timeout(WAIT).unwrap();
            self.0.send(format!("over {}", call.cancelled())).unwrap();
        }
        Ok(format!("{word} read").into())
    }
}

const IMPORT: &str = r#"import { read } from "local/meter";
export const live = () => "";
export const reply = () => "";
export const more = () => read({ word: "more" });
export const hold = () => read({ word: "held" });
export const plain = () => read({ word: "plain" });
"#;

/// What the build makes of the calls in `IMPORT`.
const CALLS: &str = r#"
const asked = new Map();
const meter = word => new Promise((resolve, reject) => {
  asked.set(__exact_turn_host("local/meter#read", JSON.stringify({ word })), [resolve, reject]);
});
function __exactLocalPump() {
  const text = __exact_turn_host("poll", "");
  if (!text) return false;
  const [, id, kind, body] = /^(\d+):(.)(.*)$/.exec(text);
  const [resolve, reject] = asked.get(id);
  kind === "+" ? resolve(JSON.parse(body)) : reject(new Error(body));
  return true;
}
it.more = () => meter("more"); it.hold = () => meter("held"); it.plain = () => meter("plain");"#;

#[test]
fn the_client_ends_once_while_a_package_is_still_at_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("modules/meter/linux")).unwrap();
    for (file, text) in [
        ("modules/meter/linux/lib.rs", "// boundary double"),
        (
            "modules/meter/module.contract",
            "module:\n  async read(word: string) -> string\n",
        ),
        (
            "app.json",
            r#"{"app":{"id":"test.meter","name":"Meter"},"packages":["local/meter"]}"#,
        ),
        ("app.contract", APP),
        ("app.ts", IMPORT),
    ] {
        std::fs::write(root.join(file), text).unwrap();
    }
    let (server, address) = listen();
    let grants = [format!("net.websocket ws://{address}")];
    let script = TALK.replace("ADDRESS", &address) + CALLS;
    let module = module(&script, &grants, &[]);
    let plan = contract::compile_path(&root.join("app.contract")).unwrap();
    let open = || {
        let (entered, events) = mpsc::channel();
        let (release, held) = mpsc::channel();
        let package = Package {
            schema: local::load(root, "local/meter", Target::Linux).unwrap(),
            open: Box::new(move || Box::new(Meter(entered, held))),
            library: None,
        };
        let packages = vec![package];
        let grants = SessionGrants::default();
        let mut calls = Services::start(&plan, packages, grants, None, Target::Linux).unwrap();
        let (files, network) = (Default::default(), Network::new(true));
        let keep = keeping(None);
        let actor = calls.run_client(&plan, module.clone(), sources(), files, keep, network);
        calls.keep(actor.unwrap());
        (Page::with(plan.clone(), calls), events, release)
    };
    let talk = |page: &mut Page<_>| {
        page.asks("ask", "asked");
        let mut peer = accept(&server);
        peer.accept(TOOK_V1);
        // Only an open connection sends a close frame.
        peer.send(0x81, b"hi");
        assert_eq!(peer.receive(), (1, b"hi".into()));
        peer
    };
    let (mut page, events, release) = open();
    let next = || events.recv_timeout(WAIT).unwrap();
    page.asks("again", "more read");
    page.press("plain");
    page.until("other", "plain read");
    assert_eq!([next(), next()], ["read more", "read plain"]);

    let mut old = talk(&mut page);
    page.press("hold");
    assert_eq!(next(), "read held");
    page.press("reset");
    assert_eq!(page.host.text("held").unwrap(), RETIRED);
    assert_eq!(old.receive(), (8, b"\x03\xe8".into()));
    old.ends();
    release.send(()).unwrap();
    assert_eq!(next(), "over true");

    // The new client has the package too.
    page.asks("again", "more read");
    assert_eq!(next(), "read more");
    let mut new = talk(&mut page);
    page.press("hold");
    assert_eq!(next(), "read held");
    drop(page);
    assert_eq!(new.receive(), (8, b"\x03\xe8".into()));
    new.ends();
    release.send(()).unwrap();
    assert_eq!(next(), "over true");
}
