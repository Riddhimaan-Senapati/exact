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
