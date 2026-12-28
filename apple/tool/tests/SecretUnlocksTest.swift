import ExactAppModules
import ExactModules
import LocalAuthentication
import UIKit

func installIbexHTTP(_ raw: UnsafeMutableRawPointer) -> UnsafeMutableRawPointer? { raw }

final class SessionView: UIView {
  func transferIbexImports(_: UnsafeMutableRawPointer?) -> Bool { false }
  func dispatchIbexImports() {}
  func refuse(_ reason: String) { fatalError(reason) }
  var reply: CheckedContinuation<Void, Never>?
  func take() {
    reply?.resume()
    reply = nil
  }
}

@main final class App: UIResponder, UIApplicationDelegate {}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?
  let owner = UIViewController()
  let view = SessionView()
  var started = false
  var failures = [String]()
  weak var evaluated: LAContext?

  func scene(
    _ scene: UIScene, willConnectTo _: UISceneSession, options _: UIScene.ConnectionOptions
  ) {
    window = UIWindow(windowScene: scene as! UIWindowScene)
    owner.view = view
    window?.rootViewController = owner
    window?.makeKeyAndVisible()
  }

  func sceneDidBecomeActive(_ scene: UIScene) {
    guard !started else { return }
    started = true
    Task {
      do { try await verify() } catch { failures.append(String(describing: error)) }
      let file = URL.documentsDirectory.appending(path: "unlock.json")
      try! JSONEncoder().encode(failures).write(to: file, options: .atomic)
    }
  }

  func check(_ ok: Bool, _ message: String) {
    if !ok { failures.append(message) }
  }

  func verify() async throws {
    let plan = try Data(contentsOf: Bundle.main.bundleURL.appending(path: "hello.plan"))
    let ibc = try Data(contentsOf: Bundle.main.bundleURL.appending(path: "app.ibc"))
    let host = IbexCarrierHost(plan: plan, ibc: ibc)
    IbexCarrierHost.attach(host, to: view)
    defer { IbexCarrierHost.detach(from: view) }
    let raw = plan.withCarrierBytes {
      exact_session_create(
        $0, $1, 1, 320, 640, 16,
        { _, _, _, _, metrics in
          metrics?.pointee = ExactSceneMetrics(width: 1, height: 1, baseline: 1)
        }, nil)
    }!
    defer { exact_session_free(raw) }
    let name = "vault.key"
    check(view.beginSecret(name) != nil, "first prompt after worker start")
    check(view.beginSecret("unknown") == nil, "accepted an undeclared name")
    host.reload(plan: plan, ibc: ibc)
    let sdk = ExactSDKHost(anchor: view)
    let context = ExactModuleContext()
    let module = ExactLocalAuthModule(context: context)
    module.session = ExactLocalAuthSession { [self] ctx, control, reason in
      check(control != nil, "no access control")
      if reason == "cancel" {
        check(evaluated == nil, "the previous unlock survived until evaluation")
        throw LAError(.userCancel)
      }
      if reason == "reload" {
        host.reload(plan: plan, ibc: ibc)
        check(view.beginSecret(name) != nil, "replacement worker unavailable")
      }
      evaluated = ctx
      return true
    }
    func prompt(_ reason: String, busy: Bool = false) async throws -> LocalAuthStatus {
      let call = CallContext(
        sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: .userGesture,
        userActivation: true, foreground: true)
      sdk.begin(call, resolve: { [self] _ in busy ? nil : owner }, live: { true })
      sdk.bind(context, call, grants: ["local-auth"])
      defer { sdk.retire(call.requestId) }
      return try await module.authenticate(context: call, args: .init(reason: reason, secret: name))
        .status
    }
    func unlock() async throws {
      check(
        try await prompt("save") == .authenticated && evaluated?.interactionNotAllowed == true,
        "no noninteractive unlock")
    }

    // Start the worker from a prompt immediately after reload, before the first pump.
    try await unlock()
    await withCheckedContinuation { done in
      view.reply = done
      if !host.pump(raw) {
        failures.append("the worker refused the read")
        view.take()
      }
    }
    check(evaluated == nil, "the read did not consume the unlock")
    try await unlock()
    do {
      _ = try await prompt(" ")
      failures.append("blank reason accepted")
    } catch ModuleCallError.invalidArgument(let field, _) where field == "reason" {}
    check(evaluated != nil, "invalid reason consumed the unlock")
    try await unlock()
    do {
      _ = try await prompt("busy", busy: true)
      failures.append("presented without a screen")
    } catch ModuleCallError.busy {}
    check(evaluated != nil, "busy presentation consumed the unlock")
    try await unlock()
    check(try await prompt("cancel") == .cancelled && evaluated == nil, "cancel left an unlock")
    check(
      try await prompt("reload") == .failed && evaluated == nil,
      "replaced worker accepted an unlock")
    let start = ContinuousClock.now
    try await unlock()
    // The simulator does not notify the app when the last reference is released.
    while evaluated != nil && ContinuousClock.now - start < .seconds(15) {
      try await Task.sleep(for: .milliseconds(50))
    }
    check(evaluated == nil && ContinuousClock.now - start >= .seconds(10), "wrong expiry")
    try await unlock()
    module.destroy()
    check(evaluated == nil, "destroy left an unlock")
  }
}
