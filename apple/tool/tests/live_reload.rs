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
                "/__exact_dev/version" => (200, "text/plain", rev.into_bytes()),
                "/__exact_dev/ios/rev-1/manifest.json" => (
                    200,
                    "application/json",
                    br#"{"revision":"rev-1","plan":"/__exact_dev/ios/rev-1/ios.plan","ibc":"/__exact_dev/ios/rev-1/ios.ibc"}"#.to_vec(),
                ),
                "/__exact_dev/ios/rev-1/ios.plan" => (200, "application/octet-stream", b"EXPL-plan-1".to_vec()),
                "/__exact_dev/ios/rev-1/ios.ibc" => (200, "application/octet-stream", b"IBC0-code-1".to_vec()),
                // Revision 2 serves manifest + plan 200 but drops bytecode with 404.
                "/__exact_dev/ios/rev-2/manifest.json" => (
                    200,
                    "application/json",
                    br#"{"revision":"rev-2","plan":"/__exact_dev/ios/rev-2/ios.plan","ibc":"/__exact_dev/ios/rev-2/ios.ibc"}"#.to_vec(),
                ),
                "/__exact_dev/ios/rev-2/ios.plan" => (200, "application/octet-stream", b"EXPL-plan-2".to_vec()),
                "/__exact_dev/ios/rev-2/ios.ibc" => (404, "text/plain", b"Not Found".to_vec()),
                // Revision 3 delivers a complete paired plan + bytecode.
                "/__exact_dev/ios/rev-3/manifest.json" => (
                    200,
                    "application/json",
                    br#"{"revision":"rev-3","plan":"/__exact_dev/ios/rev-3/ios.plan","ibc":"/__exact_dev/ios/rev-3/ios.ibc"}"#.to_vec(),
                ),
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
fn live_reload_refuses_partial_revision_and_recovers_on_complete_revision() {
    let (port, _state) = start_mock_dev_server();
    let dir = tempfile::tempdir().unwrap();
    let harness = dir.path().join("Harness.swift");
    std::fs::write(
        &harness,
        format!(
            r#"import Foundation
import UIKit

final class SessionView: UIView {{
  var session: UnsafeMutableRawPointer?
  func dispose() {{}}
}}

class ScreenController: UIViewController {{
  var sessions: [SessionView] = []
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
    let ok3 = await reloader.pollOnce(base: base) {{ rev in
      commits.append(rev)
      return true
    }}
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

    let mut pinned = None;
    let mut created_fallback = None;
    let udid = match exact_apple_tool::simulator::Simulator::named(&format!(
        "live-reload-{}",
        std::process::id()
    )) {
        Ok(device) => {
            let id = device.id.clone();
            pinned = Some(device);
            id
        }
        Err(_) => {
            let list = Command::new("xcrun")
                .args(["simctl", "list", "devices", "available", "--json"])
                .output()
                .expect("xcrun simctl list runs");
            assert!(
                list.status.success(),
                "{}",
                String::from_utf8_lossy(&list.stderr)
            );
            let parsed: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
            let ios_devices: Vec<&serde_json::Value> = parsed["devices"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.iter())
                .filter(|(rt, _)| rt.contains(".iOS-"))
                .flat_map(|(_, arr)| arr.as_array().into_iter().flatten())
                .filter(|d| d["isAvailable"].as_bool() == Some(true))
                .collect();
            if let Some(booted) = ios_devices
                .iter()
                .find(|d| d["state"].as_str() == Some("Booted"))
                .and_then(|d| d["udid"].as_str())
            {
                booted.to_owned()
            } else {
                let first = ios_devices
                    .first()
                    .and_then(|d| d["udid"].as_str())
                    .expect("at least one available iOS simulator")
                    .to_owned();
                let boot = Command::new("xcrun")
                    .args(["simctl", "bootstatus", &first, "-b"])
                    .output()
                    .expect("xcrun simctl bootstatus runs");
                assert!(
                    boot.status.success(),
                    "{}",
                    String::from_utf8_lossy(&boot.stderr)
                );
                created_fallback = Some(first.clone());
                first
            }
        }
    };
    let spawn = Command::new("xcrun")
        .args(["simctl", "spawn", &udid, &s(&binary)])
        .output()
        .expect("simctl spawn runs");
    if let Some(mut device) = pinned {
        let _ = device.delete();
    } else if let Some(id) = created_fallback {
        let _ = Command::new("xcrun")
            .args(["simctl", "shutdown", &id])
            .output();
    }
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
    use exact_apple_tool::{
        build::resident::Resident,
        interactive::{self, HumanSimulator},
        simulator,
    };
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
        rev2_ibc_404_hits: usize,
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin = format!("http://127.0.0.1:{port}");

    let work = root().join(format!("target/live-reload-e2e-{}", std::process::id()));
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
        rev2_ibc_404_hits: 0,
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
                    "/__exact_dev/version" => {
                        if guard.revision.is_empty() {
                            (404, "text/plain", b"none".to_vec())
                        } else {
                            (200, "text/plain", guard.revision.as_bytes().to_vec())
                        }
                    }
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
                        guard.rev2_ibc_404_hits += 1;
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
    Resident::preflight_interactive("dev-interactive", &app_v0).unwrap();
    let publication = Resident::launch_live("dev-interactive", &work.join("out"), &app_v0).unwrap();
    std::env::remove_var("EXACT_IOS_LIVE_SERVER");

    let list = Command::new("xcrun")
        .args(["simctl", "list", "devices", "available", "--json"])
        .output()
        .expect("simctl list devices");
    assert!(list.status.success());
    let devices_json: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    let (runtime, device_type) = devices_json["devices"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(rt, _)| rt.contains(".iOS-"))
        .flat_map(|(rt, arr)| {
            arr.as_array()
                .into_iter()
                .flatten()
                .filter(|d| {
                    d["isAvailable"].as_bool() == Some(true)
                        && d["deviceTypeIdentifier"]
                            .as_str()
                            .is_some_and(|id| id.contains("iPhone"))
                })
                .filter_map(move |d| {
                    Some((rt.clone(), d["deviceTypeIdentifier"].as_str()?.to_owned()))
                })
        })
        .next()
        .expect("at least one available iPhone runtime/deviceType pair");
    let created = Command::new("xcrun")
        .args([
            "simctl",
            "create",
            &format!("exact-live-reload-e2e-{}", std::process::id()),
            &device_type,
            &runtime,
        ])
        .output()
        .expect("simctl create");
    assert!(
        created.status.success(),
        "simctl create failed: {}",
        String::from_utf8_lossy(&created.stderr)
    );
    let udid = String::from_utf8(created.stdout).unwrap().trim().to_owned();
    let boot = Command::new("xcrun")
        .args(["simctl", "bootstatus", &udid, "-b"])
        .output()
        .expect("simctl bootstatus");
    assert!(
        boot.status.success(),
        "simctl boot failed: {}",
        String::from_utf8_lossy(&boot.stderr)
    );

    let sim = HumanSimulator {
        udid: udid.clone(),
        name: "LiveReload E2E".into(),
        runtime,
        state: "Booted".into(),
        device_type,
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        interactive::launch_bundle(
            &sim,
            &publication.bundle,
            &publication.identifier,
            "exact3:///",
        )
        .unwrap()
        .expect("launched resident Hello.app");

        // 0. Initial bundled v0 launches and posts "V0".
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
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        while state.lock().unwrap().rev2_ibc_404_hits == 0 && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
        }
        assert!(
            state.lock().unwrap().rev2_ibc_404_hits > 0,
            "host never polled rev-2"
        );
        let unexpected = rx.recv_timeout(Duration::from_millis(1500));
        assert!(
            unexpected.is_err(),
            "rev-2 with 404 ibc must not reload, but observed write: {unexpected:?}"
        );

        // 3. Publish rev-3 (complete pair): host recovers, reloads, and posts "V3-r3".
        state.lock().unwrap().revision = "rev-3".into();
        let v3 = rx
            .recv_timeout(Duration::from_secs(15))
            .expect("rev-3 did not recover and post");
        assert_eq!(v3, "V3-r3");
    }));

    let _ = simulator::simctl(&["terminate", &udid, &publication.identifier]);
    let _ = Command::new("xcrun")
        .args(["simctl", "shutdown", &udid])
        .output();
    let _ = Command::new("xcrun")
        .args(["simctl", "delete", &udid])
        .output();
    drop(publication);
    let _ = std::fs::remove_dir_all(&work);
    if let Err(payload) = result {
        std::panic::resume_unwind(payload);
    }
}
