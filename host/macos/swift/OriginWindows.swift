@MainActor func startAppOriginSession(_ host: SessionView) {
  for case let window as ExactWindow in NSApp.windows {
    if let shared = window.sessionView?.originStartupStorage as? MacOriginWindows,
      shared.join(host)
    {
      return
    }
  }
  // Closing the last window queues its teardown after the current take returns.
  if let app = NSApp.delegate as? ExactMacAppDelegate, !app.retiringSessions.isEmpty {
    DispatchQueue.main.async { [weak host] in host?.bootIfNeeded() }
    return
  }
  let startup = MacOriginWindows()
  host.originStartupStorage = startup
  startup.begin(in: host)
}

@MainActor func findAppWindowByTarget(_: UnsafeMutableRawPointer?, _ targetId: String) -> UInt64 {
  Array(targetId.utf8).withUnsafeBufferPointer { bytes in
    for case let window as ExactWindow in NSApp.windows {
      guard let view = window.sessionView, !view.retired, let raw = view.session else { continue }
      if exact_origin_view_matches_target(raw, bytes.baseAddress, bytes.count) {
        return view.sessionId
      }
    }
    return 0
  }
}

/// A returning window can arrive before the writer answers the first window.
@MainActor private final class MacOriginWindows: MacOriginStartup {
  private let views = NSHashTable<SessionView>.weakObjects()
  private var failure: String?

  private var live: [SessionView] { views.allObjects.filter { !$0.retired } }

  override func begin(in host: SessionView) {
    views.add(host)
    super.begin(in: host)
  }

  func join(_ host: SessionView) -> Bool {
    let open = live
    guard !open.isEmpty else { return false }
    host.originStartupStorage = self
    views.add(host)
    if let failure {
      host.presentRefusal(failure)
    } else if let owner = open.first(where: { $0.session != nil })?.session {
      attach(host, to: owner)
    }
    return true
  }

  private func attach(_ host: SessionView, to owner: UnsafeMutableRawPointer) {
    guard
      let raw = exact_origin_view_join(
        owner, host.sessionId, Float(max(1, host.bounds.width)), Float(max(1, host.bounds.height)),
        Float(NSFont.systemFontSize), measureStyledTextMac)
    else {
      return host.presentRefusal(stringBytes { exact_session_error(owner, $0) })
    }
    host.mountPreparedOriginSession(raw)
  }

  override func mount(_ raw: UnsafeMutableRawPointer, first: UInt64) {
    let open = live
    for view in open where view.sessionId != first && !view.retired {
      attach(view, to: raw)
    }
    guard let initial = open.first(where: { $0.sessionId == first && !$0.retired }) else {
      return exact_session_free(raw)
    }
    initial.mountPreparedOriginSession(raw)
  }

  override func refuse(_ message: String) {
    failure = message
    for view in live { view.presentRefusal(message) }
  }

  override func resume() {
    let open = live
    guard let raw = open.first(where: { $0.session != nil })?.session else { return }
    exact_origin_session_pump(raw)
    for view in open where !view.retired && view.session != nil { view.take() }
  }
}
