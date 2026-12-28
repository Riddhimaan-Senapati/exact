// Both ends of watch.sync share the same snapshot format (LLP 1172.016 E4).
import Foundation

struct WatchSnapshot: Sendable {
  let install: String
  private var retired: Set<String>
  let revision: Int
  let states: [String: String]

  static func revision(_ context: [String: Any]) -> Int {
    if let revision = context["revision"] as? Int { return revision }
    // A phone built before numbered snapshots sent only the date.
    guard let date = context["sent"] as? Date else { return 0 }
    return Int(exactly: (date.timeIntervalSince1970 * 1_000_000).rounded(.towardZero)) ?? 0
  }

  var inbox: [String: Any] {
    [
      "format": 1, "install": install, "retired": Array(retired), "revision": revision,
      "state": states,
    ]
  }

  init?(_ context: [String: Any], names: Set<String>) {
    revision = Self.revision(context)
    guard revision > 0, context["format"] as? Int == 1,
      let values = context["state"] as? [String: String]
    else { return nil }
    install = context["install"] as? String ?? ""
    retired = Set(context["retired"] as? [String] ?? [])
    // A change of names can empty the inbox without resetting its revision.
    states = values.filter { names.contains($0.key) && !$0.value.contains("\0") }
  }

  func after(_ last: Self?) -> Self? {
    var next = self
    next.retired = last?.retired ?? []
    if let last {
      if install == last.install {
        guard revision > last.revision else { return nil }
      } else {
        guard !install.isEmpty, !last.retired.contains(install) else { return nil }
        next.retired.insert(last.install)
      }
    }
    return next
  }
}

struct WatchSender {
  private typealias Bytes = [String: Data]
  private var sent: (String?, Bytes)?
  private var oversized: Bytes?

  mutating func reactivate() { sent = nil }

  mutating func send(
    _ states: [String: String], install: String, to peer: String?,
    previous: @autoclosure () -> [String: Any], report: (Int) -> Void,
    update: ([String: Any]) throws -> Void
  ) throws {
    let bytes = states.mapValues { Data($0.utf8) }
    if let sent, sent == (peer, bytes) { return }
    let previous = previous()
    let last = previous["install"] as? String == install ? WatchSnapshot.revision(previous) : 0
    if bytes != oversized { oversized = nil }
    var values = oversized == nil ? states : [:]
    // Announce this install even if its values don't fit yet. Never clear queued values.
    while !values.isEmpty || last == 0 {
      guard last < Int.max else { throw CocoaError(.coderInvalidValue) }
      let context: [String: Any] = [
        "format": 1, "install": install, "revision": last + 1, "state": values, "sent": Date(),
      ]
      let size = try PropertyListSerialization.data(
        fromPropertyList: context, format: .binary, options: 0
      ).count
      if size <= 65_536 {
        try update(context)
        break
      }
      report(size)
      oversized = bytes
      if values.isEmpty { break }
      values = [:]
    }
    sent = (peer, bytes)
  }
}

#if os(iOS) || os(watchOS)
  import WatchConnectivity

  @MainActor final class PhoneLink: NSObject, WCSessionDelegate {
    private let keys: [String: String]
    private let names: Set<String>
    private var sender = WatchSender()
    private let install: String
    private let inbox: String
    private var latest: WatchSnapshot?
    var receive: (([String: String]) -> Void)? {
      didSet {
        if let latest, !latest.states.isEmpty { receive?(latest.states) }
      }
    }

    init(app: String, send: [String], receive: [String]) {
      let prefix = app == Bundle.main.bundleIdentifier ? "exact." : "exact.app.\(app)."
      inbox = prefix + "watch.received"
      let key = prefix + "watch.install"
      install = UserDefaults.standard.string(forKey: key) ?? UUID().uuidString
      UserDefaults.standard.set(install, forKey: key)
      keys = Dictionary(uniqueKeysWithValues: send.map { ($0, "\(prefix)state.\($0)") })
      names = Set(receive)
      super.init()
      latest = WatchSnapshot(
        UserDefaults.standard.dictionary(forKey: inbox) ?? [:], names: names)
      guard WCSession.isSupported() else { return }
      WCSession.default.delegate = self
      WCSession.default.activate()
    }

    func send() {
      guard WCSession.isSupported() else { return }
      let session = WCSession.default
      guard session.activationState == .activated else { return }
      #if os(iOS)
        guard session.isPaired, session.isWatchAppInstalled else { return }
      #endif
      let states = keys.compactMapValues(UserDefaults.standard.string(forKey:))
      do {
        try sender.send(
          states, install: install, to: latest?.install, previous: session.applicationContext,
          report: { NSLog("watch.sync holds %ld bytes, over 65536. Shorten a state.", $0) },
          update: session.updateApplicationContext)
      } catch {
        NSLog("watch.sync was not sent: %@", String(describing: error))
      }
    }

    nonisolated private func exchange(_ context: [String: Any], reactivate: Bool = false) {
      let snapshot = WatchSnapshot(context, names: names)
      DispatchQueue.main.async { [self] in
        if reactivate { sender.reactivate() }
        if let next = snapshot?.after(latest) {
          // Replay on open even if the app stops before it commits the turn.
          UserDefaults.standard.set(next.inbox, forKey: inbox)
          latest = next
          if !next.states.isEmpty { receive?(next.states) }
        }
        send()
      }
    }

    nonisolated func session(
      _ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?
    ) {
      guard state == .activated else { return }
      exchange(session.receivedApplicationContext, reactivate: true)
    }

    nonisolated func session(
      _ session: WCSession, didReceiveApplicationContext context: [String: Any]
    ) {
      exchange(context)
    }

    #if os(iOS)
      nonisolated func sessionWatchStateDidChange(_ session: WCSession) {
        exchange([:], reactivate: true)
      }
      nonisolated func sessionDidBecomeInactive(_ session: WCSession) {}
      nonisolated func sessionDidDeactivate(_ session: WCSession) { session.activate() }
    #endif
  }
#endif
