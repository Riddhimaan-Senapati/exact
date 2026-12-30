import ExactAppModules
import ExactModules

#if os(iOS)
  import UIKit
#endif

/// Answers an app's calls from one session.
final class ExactLocalAuthModule: ExactModule {
  private let session = ExactLocalAuthSession()

  #if os(iOS)
    private var waiting: [String: @MainActor () -> Void] = [:]
    /// Each name's hold (LLP 1172.009.000 D4): `stop` removes its observers, and `end` also
    /// clears it from the store.
    private var held: [String: (stop: () -> Void, end: @MainActor () -> Void)] = [:]
  #endif

  func canAuthenticate(
    context call: CallContext, args: ExactLocalAuth_CanAuthenticateArgs
  ) async throws -> LocalAuthCapabilities {
    try await session.canAuthenticate(context: call, args: args)
  }

  func authenticate(
    context call: CallContext, args: ExactLocalAuth_AuthenticateArgs
  ) async throws -> LocalAuthResult {
    let hold = args.hold == .foreground
    if hold && args.secret == nil {
      throw ModuleCallError.invalidArgument(field: "hold", detail: "Name the held secret.")
    }
    #if os(macOS)
      if hold {
        throw ModuleCallError.invalidArgument(field: "hold", detail: "Only iOS holds a secret.")
      }
      // The system's panel belongs to no window, and a window with a sheet open could not present.
      return try await session.authenticate(context: call, args: args)
    #else
      var access: ExactSecretPrompt?
      let prompt = args.secret.map { name in
        ExactLocalAuthSession.Prompt { [self] in
          let request = try context.beginSecret(name, hold: hold, for: call)
          // A hold prompt leaves the single unlock for a write, and the current hold until
          // this one replaces it.
          if !hold { waiting.removeValue(forKey: name)?() }
          access = request
          return request.control
        }
      }
      var delivered = false
      defer { if !delivered { prompt?.context.invalidate() } }
      let result: LocalAuthResult = try await context.present(call) { [session] _, reply in
        let task = Task {
          do {
            reply.send(try await session.authenticate(context: call, args: args, prompt: prompt))
          } catch {
            reply.fail(error)
          }
        }
        return { task.cancel() }
      }
      // present checks that the requesting screen still owns the answer.
      if let name = args.secret, let access, let prompt, result.status == .authenticated {
        guard access.set(prompt.context) else {
          return LocalAuthResult(status: .failed)
        }
        delivered = true
        if hold {
          keep(name, end: { _ = access.set(nil) }, scene: context.secretScene(for: call))
          return result
        }
        let expiry = Task { [weak self] in
          try await Task.sleep(for: .seconds(10))
          guard !Task.isCancelled else { return }
          self?.waiting.removeValue(forKey: name)?()
        }
        waiting[name] = {
          expiry.cancel()
          _ = access.set(nil)
        }
      }
      return result
    #endif
  }

  #if os(iOS)
    /// End the hold of `name` when `scene` enters the background, as protected data becomes
    /// unavailable, or when the module ends. The store checks the grant's `hold=` time at
    /// each read. An inactive scene keeps the hold, since Control Center and the prompt
    /// itself make a scene inactive.
    private func keep(_ name: String, end: @escaping @MainActor () -> Void, scene: UIScene?) {
      // The store has already replaced the previous hold.
      held.removeValue(forKey: name)?.stop()
      let center = NotificationCenter.default
      let observers = [
        center.addObserver(
          forName: UIScene.didEnterBackgroundNotification, object: scene, queue: .main
        ) { [weak self] _ in MainActor.assumeIsolated { self?.release(name) } },
        center.addObserver(
          forName: UIApplication.protectedDataWillBecomeUnavailableNotification, object: nil,
          queue: .main
        ) { [weak self] _ in MainActor.assumeIsolated { self?.release(name) } },
      ]
      held[name] = (stop: { observers.forEach(center.removeObserver) }, end: end)
    }

    private func release(_ name: String) {
      guard let hold = held.removeValue(forKey: name) else { return }
      hold.stop()
      hold.end()
    }
  #endif

  override func destroy() {
    session.close()
    #if os(iOS)
      for end in waiting.values { end() }
      waiting.removeAll()
      for name in Array(held.keys) { release(name) }
    #endif
  }
}
