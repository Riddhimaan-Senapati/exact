// Native Apple (iOS/macOS) session adapter for `@exact/local-auth`
// (LLP 1209.003 D1 row 4, LLP 1172.008 E2/E3/E7/E12).
// Conforms directly to generated `ExactLocalAuthCoreSlice`, wraps `LAContext` per session
// with zero cached unlock across sessions (P12), and guarantees `context.invalidate()` in
// `destroy(sessionId:)`, `deinit` and when the calling task is cancelled. With a `secret`
// option, a successful prompt hands its context to the app's kept store for one operation on
// that name (LLP 1172.009.000 D4); the session ends any it left when it is destroyed.

import ExactModules
import Foundation
import os

#if canImport(LocalAuthentication)
  import LocalAuthentication
#endif

#if canImport(LocalAuthentication) && !os(tvOS)
  import Security

  /// Where `authenticate` leaves the unlock of a protected kept name (LLP 1172.009.000 D4).
  public protocol SecretUnlocking: Sendable {
    /// The `SecAccessControlCreateFlags` of `name`, or nil when the app's store keeps no such
    /// name behind a presence policy.
    func policy(_ name: String) -> SecAccessControlCreateFlags?
    /// Leave `context`, evaluated against the policy of `name`, for the next operation on that
    /// name. The store owns the context afterwards and invalidates it after that operation or
    /// a few seconds. `false` when the store did not take it.
    func leave(_ context: LAContext, name: String, owner: UInt64) -> Bool
    /// End every unlock that the module session `owner` left.
    func end(owner: UInt64)
  }
#endif

/// Session-scoped Apple LocalAuthentication adapter conforming to `ExactLocalAuthCoreSlice`.
public final class ExactLocalAuthSession: ExactLocalAuthCoreSlice, Sendable {
  public let packageId: String = "@exact/local-auth"
  public let sliceName: String = "core"

  #if canImport(LocalAuthentication) && !os(tvOS)
    private struct ContextBox: @unchecked Sendable {
      let context: LAContext
    }

    /// Evaluates the owner-authentication policy on a context with a reason.
    typealias Evaluation = @MainActor @Sendable (LAContext, String) async throws -> Bool
    /// Evaluates an item's access control on a context with a reason.
    typealias ControlEvaluation =
      @MainActor @Sendable (LAContext, SecAccessControl, String) async throws -> Bool

    private let evaluation: Evaluation
    private let controlEvaluation: ControlEvaluation
    private let unlocks: (any SecretUnlocking)?
  #endif

  private struct State: Sendable {
    var destroyed: Bool = false
    var inFlight: Bool = false
    #if canImport(LocalAuthentication) && !os(tvOS)
      var activeContext: ContextBox?
      /// The module sessions whose calls left an unlock.
      var owners: Set<UInt64> = []
    #endif
  }

  private let lock: OSAllocatedUnfairLock<State>
  private let sessionId: UInt64?

  public init(sessionId: UInt64? = nil) {
    self.lock = OSAllocatedUnfairLock(initialState: State())
    self.sessionId = sessionId
    #if canImport(LocalAuthentication) && !os(tvOS)
      self.evaluation = Self.ownerEvaluation
      self.controlEvaluation = Self.itemEvaluation
      self.unlocks = nil
    #endif
  }

  #if canImport(LocalAuthentication) && !os(tvOS)
    /// A session whose `secret` option leaves its unlocks with `unlocks`.
    public init(sessionId: UInt64? = nil, unlocks: any SecretUnlocking) {
      self.lock = OSAllocatedUnfairLock(initialState: State())
      self.sessionId = sessionId
      self.evaluation = Self.ownerEvaluation
      self.controlEvaluation = Self.itemEvaluation
      self.unlocks = unlocks
    }

    /// A session whose prompts run `evaluation` in place of LocalAuthentication's.
    init(
      sessionId: UInt64? = nil, unlocks: (any SecretUnlocking)? = nil,
      evaluation: @escaping Evaluation
    ) {
      self.lock = OSAllocatedUnfairLock(initialState: State())
      self.sessionId = sessionId
      self.evaluation = evaluation
      self.controlEvaluation = { context, _, reason in try await evaluation(context, reason) }
      self.unlocks = unlocks
    }

    private static let ownerEvaluation: Evaluation = { context, reason in
      try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
    }

    private static let itemEvaluation: ControlEvaluation = { context, control, reason in
      try await context.evaluateAccessControl(
        control, operation: .useItem, localizedReason: reason)
    }

    /// The access control of the protected kept name `name`, which the prompt evaluates.
    private func control(for name: String) throws -> SecAccessControl {
      guard let flags = unlocks?.policy(name),
        let control = SecAccessControlCreateWithFlags(
          nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, flags, nil)
      else {
        throw ModuleCallError.invalidArgument(
          field: "secret",
          detail: "name a secret.keep name whose presence policy this app's store applies"
        )
      }
      return control
    }
  #endif

  deinit {
    invalidateAllInternal()
  }

  public func canAuthenticate(
    context _: CallContext,
    args: ExactLocalAuth_CanAuthenticateArgs
  ) async throws -> LocalAuthCapabilities {
    try ensureAlive()
    try args.validate()
    #if os(tvOS)
      throw ModuleCallError.declaredRefusal(
        reason: "tvOS has no local biometric authentication."
      )
    #elseif canImport(LocalAuthentication)
      let ctx = LAContext()
      defer { ctx.invalidate() }
      var bioError: NSError?
      let hasBiometry = ctx.canEvaluatePolicy(
        .deviceOwnerAuthenticationWithBiometrics,
        error: &bioError
      )
      var passcodeError: NSError?
      return LocalAuthCapabilities(
        available: ctx.canEvaluatePolicy(.deviceOwnerAuthentication, error: &passcodeError),
        biometry: hasBiometry && ctx.biometryType != .none ? .strongClass3 : .none
      )
    #else
      return LocalAuthCapabilities(available: false, biometry: .none)
    #endif
  }

  @MainActor
  public func authenticate(
    context: CallContext,
    args: ExactLocalAuth_AuthenticateArgs
  ) async throws -> LocalAuthResult {
    try ensureAlive()
    try args.validate()
    guard context.foreground else {
      throw ModuleCallError.custom(
        code: "FOREGROUND_REQUIRED",
        message: "authenticate requires foreground session state"
      )
    }
    guard context.userActivation || context.origin == .userGesture else {
      throw ModuleCallError.custom(
        code: "USER_ACTIVATION_REQUIRED",
        message: "authenticate requires user activation"
      )
    }
    guard !args.reason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
      throw ModuleCallError.invalidArgument(
        field: "reason",
        detail: "localized reason must be non-empty"
      )
    }

    #if os(tvOS)
      throw ModuleCallError.declaredRefusal(
        reason: "tvOS has no local biometric authentication."
      )
    #elseif canImport(LocalAuthentication)
      let secret = args.secret
      let control = try secret.map { try self.control(for: $0) }
      let laContext = LAContext()
      laContext.touchIDAuthenticationAllowableReuseDuration = 0
      let contextBox = ContextBox(context: laContext)
      try lock.withLock { st in
        if st.destroyed {
          contextBox.context.invalidate()
          throw ModuleCallError.custom(
            code: "SESSION_DESTROYED",
            message: "@exact/local-auth session is destroyed"
          )
        }
        if st.inFlight {
          contextBox.context.invalidate()
          throw ModuleCallError.busy(resource: "prompt")
        }
        st.inFlight = true
        st.activeContext = contextBox
      }

      // A context handed to the kept store is the store's to invalidate.
      var handedOver = false
      defer {
        lock.withLock { st in
          st.inFlight = false
          st.activeContext = nil
        }
        if !handedOver {
          laContext.invalidate()
        }
      }

      do {
        // A cancelled caller ends its prompt: the sheet goes and the evaluation ends.
        let evaluate = evaluation
        let evaluateControl = controlEvaluation
        let passed = try await withTaskCancellationHandler {
          if let control {
            return try await evaluateControl(contextBox.context, control, args.reason)
          }
          return try await evaluate(contextBox.context, args.reason)
        } onCancel: {
          contextBox.context.invalidate()
        }
        // An evaluation that succeeded as `destroy()` ran or its task was cancelled cannot be
        // retracted by `invalidate()`; the caller is answered as destroyed or cancelled.
        try ensureAlive()
        if Task.isCancelled {
          throw ModuleCallError.custom(code: "UserCancelled", message: "authentication cancelled")
        }
        if passed, let secret, let unlocks {
          // The store's Keychain calls must never prompt with this context.
          laContext.interactionNotAllowed = true
          handedOver = unlocks.leave(laContext, name: secret, owner: context.sessionId)
          if !handedOver {
            return LocalAuthResult(status: .failed)
          }
          lock.withLock { st in _ = st.owners.insert(context.sessionId) }
        }
        return LocalAuthResult(status: passed ? .authenticated : .failed)
      } catch let error as LAError {
        // Check session liveness first so `destroy()` reports SESSION_DESTROYED rather than
        // misreporting an invalidated context as UserCancelled or LocalAuthFailed.
        try ensureAlive()
        // A context invalidated before its evaluation began ends as `invalidContext`.
        if Task.isCancelled {
          throw ModuleCallError.custom(code: "UserCancelled", message: "authentication cancelled")
        }
        return LocalAuthResult(status: Self.status(error.code))
      }
    #else
      throw ModuleCallError.declaredRefusal(
        reason: "LocalAuthentication is unavailable on this platform"
      )
    #endif
  }

  #if canImport(LocalAuthentication) && !os(tvOS)
    /// The system does not say whether biometry or the passcode succeeded, so no result has a method.
    static func status(_ code: LAError.Code) -> LocalAuthStatus {
      switch code {
      case .userCancel, .appCancel, .systemCancel: .cancelled
      case .biometryLockout: .lockedOut
      case .passcodeNotSet, .biometryNotAvailable, .biometryNotEnrolled, .notInteractive:
        .unavailable
      default: .failed
      }
    }
  #endif

  func close() { invalidateAllInternal() }

  public func destroy(sessionId: UInt64) async {
    if let ownId = self.sessionId, ownId != sessionId {
      return
    }
    invalidateAllInternal()
  }

  private func invalidateAllInternal() {
    #if canImport(LocalAuthentication) && !os(tvOS)
      let (ctx, owners) = lock.withLock { st -> (ContextBox?, Set<UInt64>) in
        st.destroyed = true
        st.inFlight = false
        let existing = st.activeContext
        st.activeContext = nil
        let owners = st.owners
        st.owners = []
        return (existing, owners)
      }
      ctx?.context.invalidate()
      for owner in owners {
        unlocks?.end(owner: owner)
      }
    #else
      lock.withLock { st in
        st.destroyed = true
        st.inFlight = false
      }
    #endif
  }

  private func ensureAlive() throws {
    let destroyed = lock.withLock { $0.destroyed }
    if destroyed {
      throw ModuleCallError.custom(
        code: "SESSION_DESTROYED",
        message: "@exact/local-auth session is destroyed"
      )
    }
  }
}
