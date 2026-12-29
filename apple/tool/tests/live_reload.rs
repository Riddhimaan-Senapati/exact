use exact_apple_tool::root;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

struct ServerState {
    current_revision: String,
}

fn start_mock_dev_server() -> (u16, Arc<Mutex<ServerState>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = Arc::new(Mutex::new(ServerState {
        current_revision: "rev-1".into(),
    }));
    let shared = Arc::clone(&state);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() || line.is_empty() {
                continue;
            }
            loop {
                let mut hdr = String::new();
                if reader.read_line(&mut hdr).is_err() || hdr.trim().is_empty() {
                    break;
                }
            }
            let target = line.split_whitespace().nth(1).unwrap_or("/");
            let path = target.split('?').next().unwrap_or("/");
            let rev = shared.lock().unwrap().current_revision.clone();
            let (status, content_type, body): (u16, &str, Vec<u8>) = match path {
                "/__exact_dev/ios/version" => (200, "text/plain", rev.into_bytes()),
                "/__exact_dev/ios/rev-1/manifest.json" => (
                    200,
                    "application/json",
                    br#"{"revision":"rev-1","plan":"/__exact_dev/ios/rev-1/ios.plan","sites":"/__exact_dev/ios/rev-1/ios.sites","ibc":"/__exact_dev/ios/rev-1/ios.ibc"}"#.to_vec(),
                ),
                "/__exact_dev/ios/rev-1/ios.sites" => (200, "application/octet-stream", b"XST\x01-sites-1".to_vec()),
                "/__exact_dev/ios/rev-1/ios.plan" => (200, "application/octet-stream", b"EXPL-plan-1".to_vec()),
                "/__exact_dev/ios/rev-1/ios.ibc" => (200, "application/octet-stream", b"IBC0-code-1".to_vec()),
                // Revision 2 serves manifest + plan 200 but drops bytecode with 404.
                "/__exact_dev/ios/rev-2/manifest.json" => (
                    200,
                    "application/json",
                    br#"{"revision":"rev-2","plan":"/__exact_dev/ios/rev-2/ios.plan","sites":"/__exact_dev/ios/rev-2/ios.sites","ibc":"/__exact_dev/ios/rev-2/ios.ibc"}"#.to_vec(),
                ),
                "/__exact_dev/ios/rev-2/ios.sites" => (200, "application/octet-stream", b"XST\x01-sites-2".to_vec()),
                "/__exact_dev/ios/rev-2/ios.plan" => (200, "application/octet-stream", b"EXPL-plan-2".to_vec()),
                "/__exact_dev/ios/rev-2/ios.ibc" => (404, "text/plain", b"Not Found".to_vec()),
                // Revision 3 delivers a complete paired plan + bytecode.
                "/__exact_dev/ios/rev-3/manifest.json" => (
                    200,
                    "application/json",
                    br#"{"revision":"rev-3","plan":"/__exact_dev/ios/rev-3/ios.plan","sites":"/__exact_dev/ios/rev-3/ios.sites","ibc":"/__exact_dev/ios/rev-3/ios.ibc"}"#.to_vec(),
                ),
                "/__exact_dev/ios/rev-3/ios.sites" => (200, "application/octet-stream", b"XST\x01-sites-3".to_vec()),
                "/__exact_dev/ios/rev-3/ios.plan" => (200, "application/octet-stream", b"EXPL-plan-3".to_vec()),
                "/__exact_dev/ios/rev-3/ios.ibc" => (200, "application/octet-stream", b"IBC0-code-3".to_vec()),
                "/__test/set/rev-2" => {
                    shared.lock().unwrap().current_revision = "rev-2".into();
                    (200, "text/plain", b"ok".to_vec())
                }
                "/__test/set/rev-3" => {
                    shared.lock().unwrap().current_revision = "rev-3".into();
                    (200, "text/plain", b"ok".to_vec())
                }
                _ => (404, "text/plain", b"Not Found".to_vec()),
            };
            let mut out = stream;
            let reason = if status == 200 { "OK" } else { "Not Found" };
            let _ = write!(
                out,
                "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = out.write_all(&body);
        }
    });
    (port, state)
}

/// Exercises `apple/development/LiveReload.swift` compiled for the iOS simulator SDK against a
/// loopback HTTP server: revision 1 supplies both plan and bytecode, revision 2 returns 200 for
/// plan and 404 for bytecode (must be refused without reloading or mixing plan 2 with ibc 1),
/// and revision 3 delivers a complete pair that recovers cleanly.
#[test]
#[cfg(target_os = "macos")]
#[ignore = "boots an isolated iOS simulator"]
fn live_reload_refuses_partial_revision_and_recovers_on_complete_revision() {
    let (port, _state) = start_mock_dev_server();
    let dir = tempfile::tempdir().unwrap();
    let harness = dir.path().join("Harness.swift");
    std::fs::write(
        &harness,
        format!(
            r#"import Foundation
import UIKit

func argument(_ name: String) -> String? {{ name == "--host-socket" ? "driver" : nil }}

final class SessionView: UIView {{
  var session = UnsafeMutableRawPointer(bitPattern: 1)
  var failure: String?
  var disposed = false
  var refusesOpen = false
  var interactiveLocation = ""
  var transport = NSObject()
  func openInteractive(_ path: String) {{
    if refusesOpen {{ failure = "open refused" }}
    else {{ interactiveLocation = path }}
  }}
  func dispose() {{ disposed = true }}
}}

class ScreenController: UIViewController {{
  var sessions: [SessionView] = []
  let location = "/"
  var launches = 0
  var refuse = true
  var candidate: SessionView?
  var launchTransports: [NSObject] = []

  override func viewDidLayoutSubviews() {{
    guard sessions.isEmpty, !view.bounds.isEmpty else {{ return }}
    launches += 1
    mountSessions(0..<1, location: location) {{ _ in view.bounds }}
    sessions.first?.openInteractive(location)
  }}

  func mountSessions(_ indices: Range<Int>, location: String, frame: (Int) -> CGRect) {{
    for i in indices {{
      let next = SessionView(frame: frame(i))
      next.transport = launchTransports.removeLast()
      next.refusesOpen = refuse
      sessions.append(next)
      view.addSubview(next)
      candidate = next
    }}
  }}
}}

@MainActor func prepareAppTransport(_ screen: ScreenController, restartingAt: String) {{
  screen.launchTransports = [NSObject()]
}}

@main
struct LiveReloadCheck {{
  @MainActor static func main() async {{
    let base = URL(string: "http://127.0.0.1:{port}")!
    let reloader = LiveDevReloader()
    var commits: [LiveDevRevision] = []

    // 1. Complete revision 1 commits both plan and bytecode.
    let ok1 = await reloader.pollOnce(base: base) {{ rev in
      commits.append(rev)
      return true
    }}
    precondition(ok1, "rev-1 should commit")
    precondition(commits.count == 1, "expected 1 commit after rev-1")
    precondition(reloader.currentRevision?.id == "rev-1")
    precondition(reloader.currentRevision?.plan == Data("EXPL-plan-1".utf8))
    precondition(reloader.currentRevision?.ibc == Data("IBC0-code-1".utf8))

    // 2. Switch server to rev-2 (plan 200, ibc 404). Must refuse and keep rev-1 intact.
    _ = try! await URLSession.shared.data(from: URL(string: "http://127.0.0.1:{port}/__test/set/rev-2")!)
    let ok2 = await reloader.pollOnce(base: base) {{ rev in
      commits.append(rev)
      return true
    }}
    precondition(!ok2, "rev-2 with missing ibc must be refused")
    precondition(commits.count == 1, "rev-2 must not invoke reload")
    precondition(reloader.currentRevision?.id == "rev-1", "rev-1 must stay active")
    precondition(reloader.currentRevision?.plan == Data("EXPL-plan-1".utf8))
    precondition(reloader.currentRevision?.ibc == Data("IBC0-code-1".utf8))

    // 3. Switch server to rev-3 (complete pair). Must recover and commit rev-3.
    _ = try! await URLSession.shared.data(from: URL(string: "http://127.0.0.1:{port}/__test/set/rev-3")!)
    let screen = ScreenController()
    var failures: [String] = []
    func check(_ ok: Bool, _ message: String) {{
      if !ok {{ failures.append(message) }}
    }}
    precondition(LiveDevReloader.serverBaseURL() != nil, "missing stamped origin")
    startLiveDevReloader(screen)
    check(LiveDevReloader.attached(to: screen) == nil, "socket session started polling")
    stopLiveDevReloader(screen)

    let old = SessionView(frame: CGRect(x: 0, y: 0, width: 300, height: 500))
    old.interactiveLocation = "/detail?q=1"
    let transport = old.transport
    screen.sessions = [old]
    screen.view.addSubview(old)
    screen.view.bounds = .zero
    check(!screen.reloadLiveDevSessions(), "opened without a viewport")
    check(screen.launchTransports.isEmpty, "left a launch transport on the screen")
    screen.view.frame = old.frame
    let refused = await reloader.pollOnce(base: base) {{ _ in screen.reloadLiveDevSessions() }}
    check(!refused && screen.sessions.first === old && !old.disposed, "lost previous session")
    check(old.superview === screen.view && old.transport === transport, "lost old transport or view")
    check(screen.candidate?.failure == "open refused", "missed the refusal after allocation")
    check(screen.candidate?.disposed == true && screen.candidate?.superview == nil, "kept refused view")
    check(screen.launchTransports.isEmpty, "kept unused transport after refusal")
    check(reloader.currentRevision?.id == "rev-1", "lost previous revision")
    screen.refuse = false
    let ok3 = await reloader.pollOnce(base: base) {{ rev in
      commits.append(rev)
      return screen.reloadLiveDevSessions()
    }}
    check(screen.launches == 0, "repeated launch work")
    check(screen.sessions.first?.interactiveLocation == "/detail?q=1", "lost current page")
    check(screen.sessions.first?.transport !== transport, "reused retired transport")
    check(old.disposed && old.superview == nil, "kept replaced session")
    precondition(failures.isEmpty, failures.joined(separator: ", "))
    precondition(ok3, "rev-3 should recover and commit")
    precondition(commits.count == 2, "expected 2 commits total after rev-3")
    precondition(reloader.currentRevision?.id == "rev-3")
    precondition(reloader.currentRevision?.plan == Data("EXPL-plan-3".utf8))
    precondition(reloader.currentRevision?.ibc == Data("IBC0-code-3".utf8))

    print("LIVE_RELOAD_CHECK_PASS")
  }}
}}
"#,
        ),
    )
    .unwrap();

    let sdk = Command::new("xcrun")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
        .expect("xcrun --show-sdk-path");
    assert!(
        sdk.status.success(),
        "{}",
        String::from_utf8_lossy(&sdk.stderr)
    );
    let sdk_path = String::from_utf8(sdk.stdout).unwrap().trim().to_owned();

    let binary = dir.path().join("live_reload_check");
    let info = dir.path().join("Info.plist");
    std::fs::write(
        &info,
        format!(r#"<plist version="1.0"><dict><key>ExactLiveDevServer</key><string>http://127.0.0.1:{port}</string></dict></plist>"#),
    ).unwrap();
    let live_reload = root().join("apple/development/LiveReload.swift");
    let cache = root().join("target/swift-cache");
    let s = |p: &Path| p.display().to_string();
    let compile = Command::new("xcrun")
        .args([
            "--sdk",
            "iphonesimulator",
            "swiftc",
            "-parse-as-library",
            "-target",
            "arm64-apple-ios16.0-simulator",
            "-sdk",
            &sdk_path,
            "-module-cache-path",
            &s(&cache),
            "-Xlinker",
            "-sectcreate",
            "-Xlinker",
            "__TEXT",
            "-Xlinker",
            "__info_plist",
            "-Xlinker",
            &s(&info),
            "-o",
            &s(&binary),
            &s(&live_reload),
            &s(&harness),
        ])
        .output()
        .expect("xcrun swiftc runs");
    assert!(
        compile.status.success(),
        "swiftc failed:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let device = exact_apple_tool::simulator::Simulator::fresh_named(&format!(
        "ios-live-reload-probe-{}",
        std::process::id()
    ))
    .unwrap();
    let spawn = device.run_probe(&binary).unwrap();
    let stdout = String::from_utf8_lossy(&spawn.stdout);
    let stderr = String::from_utf8_lossy(&spawn.stderr);
    assert!(
        spawn.status.success() && stdout.contains("LIVE_RELOAD_CHECK_PASS"),
        "simulator run failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
}

/// Full end-to-end stamped resident development host (`Hello.app`) live reload test on an isolated
/// iOS simulator:
/// - Stamps a real `Hello.app` with `EXACT_IOS_LIVE_SERVER` pointing at a local loopback server.
/// - Initial launch runs bundled v0 (posts "V0").
/// - Revision 1 serves complete paired `ios.plan` + `ios.sites` + `ios.ibc` (posts "V1-r1").
/// - Revision 2 returns 200 for `ios.plan` and 404 for `ios.ibc`; host must refuse without
///   reloading or mixing plan 2 with bytecode 1.
/// - Revision 3 serves a complete paired `ios.plan` + `ios.sites` + `ios.ibc` (posts "V3-r3"); host
///   must recover and reload cleanly.
#[test]
#[cfg(target_os = "macos")]
#[ignore = "builds and launches the stamped resident iOS host on an isolated simulator"]
fn stamped_resident_host_live_reloads_refuses_partial_and_recovers() {
    use exact_apple_tool::{build::resident::Resident, simulator};
    use std::io::Read;
    use std::sync::mpsc;
    use std::time::Duration;

    fn app_contract(origin: &str, seed: &str) -> String {
        format!(
            "type Saved = {{\n  saved: string,\n}}\napi desk:\n  url \"{origin}\"\n  source save(word: string) -> Saved:\n    post \"/save\"\n    body json\ncomponent App:\n  resource loud = shout(\"{seed}\") as shape string\n  mutation saved as shape Saved\n  task record when loud != \"\":\n    after(1, keep)\n  action keep:\n    send saved = desk.save(loud)\n  view:\n    text loud overflow-wrap=\"anywhere\"\n"
        )
    }

    fn compile_pair(
        dir: &Path,
        origin: &str,
        seed: &str,
        suffix: &str,
    ) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("app.json"),
            r#"{"app":{"id":"org.example.livereload","name":"LiveReload"}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("app.contract"), app_contract(origin, seed)).unwrap();
        std::fs::write(
            dir.join("app.ts"),
            format!(
                "export const shout = (word: string): string => word.toUpperCase() + \"{suffix}\";\n"
            ),
        )
        .unwrap();
        let mut session = contract::CompileSession::new();
        let compiled = session
            .compile_path_ported_for_target(&dir.join("app.contract"), "ios")
            .unwrap();
        let contract::PortCompiled::Ordinary(plan, map) = compiled else {
            panic!("expected ordinary iOS plan");
        };
        let plan_bytes = plan.encode();
        let sites_bytes = map.development_table(&plan_bytes, dir).unwrap();
        let ibc_bytes =
            exact_apple_tool::build::resolve_app_bytecode(dir, &plan, &map, true, false)
                .unwrap()
                .expect("expected compiled app.ibc");
        (plan_bytes, sites_bytes, ibc_bytes)
    }

    struct LiveState {
        revision: String,
        rev1: (Vec<u8>, Vec<u8>, Vec<u8>),
        rev2_plan: Vec<u8>,
        rev2_sites: Vec<u8>,
        rev3: (Vec<u8>, Vec<u8>, Vec<u8>),
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin = format!("http://127.0.0.1:{port}");

    let work = tempfile::Builder::new()
        .prefix("ios-live-reload-")
        .tempdir_in(root().join("target"))
        .unwrap();
    let work = work.path();
    let app_v0 = work.join("app-v0");
    let _ = compile_pair(&app_v0, &origin, "v0", "");
    let rev1 = compile_pair(&work.join("app-v1"), &origin, "v1", "-r1");
    let (rev2_plan, rev2_sites, _rev2_ibc) =
        compile_pair(&work.join("app-v2"), &origin, "v2", "-r2");
    let rev3 = compile_pair(&work.join("app-v3"), &origin, "v3", "-r3");

    let state = Arc::new(Mutex::new(LiveState {
        revision: String::new(),
        rev1,
        rev2_plan,
        rev2_sites,
        rev3,
    }));
    let (tx, rx) = mpsc::channel::<String>();
    let shared = Arc::clone(&state);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() || line.is_empty() {
                continue;
            }
            let mut content_len = 0usize;
            loop {
                let mut hdr = String::new();
                if reader.read_line(&mut hdr).is_err() || hdr.trim().is_empty() {
                    break;
                }
                if let Some(v) = hdr.to_ascii_lowercase().strip_prefix("content-length:") {
                    content_len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut req_body = vec![0u8; content_len];
            if content_len > 0 {
                let _ = reader.read_exact(&mut req_body);
            }
            let target = line.split_whitespace().nth(1).unwrap_or("/");
            let path = target.split('?').next().unwrap_or("/");
            let (status, content_type, body): (u16, &str, Vec<u8>) = if path == "/save" {
                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&req_body) {
                    if let Some(word) = json["word"].as_str() {
                        let _ = tx.send(word.to_owned());
                    }
                }
                (200, "application/json", br#"{"saved":"yes"}"#.to_vec())
            } else {
                let mut guard = shared.lock().unwrap();
                match path {
                    "/__exact_dev/ios/version" => (200, "text/plain", guard.revision.as_bytes().to_vec()),
                    "/__exact_dev/ios/rev-1/manifest.json" => (
                        200,
                        "application/json",
                        br#"{"revision":"rev-1","plan":"/__exact_dev/ios/rev-1/ios.plan","sites":"/__exact_dev/ios/rev-1/ios.sites","ibc":"/__exact_dev/ios/rev-1/ios.ibc"}"#.to_vec(),
                    ),
                    "/__exact_dev/ios/rev-1/ios.plan" => (200, "application/octet-stream", guard.rev1.0.clone()),
                    "/__exact_dev/ios/rev-1/ios.sites" => (200, "application/octet-stream", guard.rev1.1.clone()),
                    "/__exact_dev/ios/rev-1/ios.ibc" => (200, "application/octet-stream", guard.rev1.2.clone()),
                    "/__exact_dev/ios/rev-2/manifest.json" => (
                        200,
                        "application/json",
                        br#"{"revision":"rev-2","plan":"/__exact_dev/ios/rev-2/ios.plan","sites":"/__exact_dev/ios/rev-2/ios.sites","ibc":"/__exact_dev/ios/rev-2/ios.ibc"}"#.to_vec(),
                    ),
                    "/__exact_dev/ios/rev-2/ios.plan" => (200, "application/octet-stream", guard.rev2_plan.clone()),
                    "/__exact_dev/ios/rev-2/ios.sites" => (200, "application/octet-stream", guard.rev2_sites.clone()),
                    "/__exact_dev/ios/rev-2/ios.ibc" => {
                        guard.revision = "rev-3".into();
                        let _ = tx.send("missing bytecode".into());
                        (404, "text/plain", b"Not Found".to_vec())
                    }
                    "/__exact_dev/ios/rev-3/manifest.json" => (
                        200,
                        "application/json",
                        br#"{"revision":"rev-3","plan":"/__exact_dev/ios/rev-3/ios.plan","sites":"/__exact_dev/ios/rev-3/ios.sites","ibc":"/__exact_dev/ios/rev-3/ios.ibc"}"#.to_vec(),
                    ),
                    "/__exact_dev/ios/rev-3/ios.plan" => (200, "application/octet-stream", guard.rev3.0.clone()),
                    "/__exact_dev/ios/rev-3/ios.sites" => (200, "application/octet-stream", guard.rev3.1.clone()),
                    "/__exact_dev/ios/rev-3/ios.ibc" => (200, "application/octet-stream", guard.rev3.2.clone()),
                    _ => (404, "text/plain", b"Not Found".to_vec()),
                }
            };
            let mut out = stream;
            let reason = if status == 200 { "OK" } else { "Not Found" };
            let _ = write!(
                out,
                "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = out.write_all(&body);
        }
    });

    std::env::set_var("EXACT_IOS_LIVE_SERVER", &origin);
    assert!(Resident::live_server(true).is_none());
    Resident::preflight_interactive("dev-interactive", &app_v0).unwrap();
    let publication = Resident::launch_live("dev-interactive", &work.join("out"), &app_v0).unwrap();
    std::env::remove_var("EXACT_IOS_LIVE_SERVER");

    let mut device =
        simulator::Simulator::fresh_named(&format!("ios-live-reload-host-{}", std::process::id()))
            .unwrap();
    device.install(&publication).unwrap();
    device
        .start(&publication, &["--interactive", "--url", "exact3:///"])
        .unwrap();

    let v0 = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("bundled v0 did not post");
    assert_eq!(v0, "V0");

    // 1. Publish rev-1 (complete pair): host reloads and posts "V1-r1".
    state.lock().unwrap().revision = "rev-1".into();
    let v1 = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("rev-1 did not reload and post");
    assert_eq!(v1, "V1-r1");

    // 2. Publish rev-2 (plan 200, ibc 404): host must refuse and NOT post any mixed/new write.
    state.lock().unwrap().revision = "rev-2".into();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(15)).unwrap(),
        "missing bytecode"
    );

    // The server offered revision 3 as soon as it refused the bytecode. Its write must be next.
    let v3 = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("rev-3 did not recover and post");
    assert_eq!(v3, "V3-r3");
}
