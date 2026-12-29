import Foundation
import ObjectiveC
import UIKit

/// One complete iOS development revision: a plan paired with any required bytecode.
struct LiveDevRevision: Equatable {
  let id: String
  let plan: Data
  let sites: Data?
  let ibc: Data?

  init(id: String, plan: Data, sites: Data? = nil, ibc: Data?) {
    self.id = id
    self.plan = plan
    self.sites = sites
    self.ibc = ibc
  }
}

/// Polls a local Exact dev server for paired iOS plan and bytecode revisions.
/// State hangs off the owning `ScreenController` rather than a process-wide singleton (P12).
@MainActor
final class LiveDevReloader {
  private static let key = unsafeBitCast(LiveDevReloader.self, to: UnsafeRawPointer.self)
  private static let planMagic: [UInt8] = [0x45, 0x58, 0x50, 0x4c]  // EXPL
  private static let sitesMagic: [UInt8] = [0x58, 0x53, 0x54, 0x01]  // XST\x01
  private static let ibcMagic: [UInt8] = [0x49, 0x42, 0x43, 0x30]  // IBC0

  private weak var screen: ScreenController?
  private var pollTask: Task<Void, Never>?
  private var active: LiveDevRevision?
  private let session: URLSession

  static func attached(to screen: ScreenController) -> LiveDevReloader? {
    objc_getAssociatedObject(screen, key) as? LiveDevReloader
  }

  @discardableResult
  static func attach(to screen: ScreenController, session: URLSession? = nil) -> LiveDevReloader {
    if let existing = attached(to: screen) { return existing }
    let reloader = LiveDevReloader(screen: screen, session: session)
    objc_setAssociatedObject(screen, key, reloader, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return reloader
  }

  static func detach(from screen: ScreenController) {
    attached(to: screen)?.stop()
    objc_setAssociatedObject(screen, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  init(screen: ScreenController? = nil, session: URLSession? = nil) {
    self.screen = screen
    if let session {
      self.session = session
    } else {
      let cfg = URLSessionConfiguration.ephemeral
      cfg.timeoutIntervalForRequest = 10
      cfg.timeoutIntervalForResource = 60
      self.session = URLSession(configuration: cfg)
    }
  }

  deinit {
    pollTask?.cancel()
  }

  var currentRevision: LiveDevRevision? { active }

  static func serverBaseURL(from bundle: Bundle = .main) -> URL? {
    guard let raw = bundle.object(forInfoDictionaryKey: "ExactLiveDevServer") as? String,
      !raw.isEmpty
    else { return nil }
    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else { return nil }
    let withScheme = trimmed.contains("://") ? trimmed : "http://\(trimmed)"
    let normalized = withScheme.hasSuffix("/") ? String(withScheme.dropLast()) : withScheme
    guard let url = URL(string: normalized),
      let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
      url.host != nil
    else { return nil }
    return url
  }

  static func hasMagic(_ data: Data, _ magic: [UInt8]) -> Bool {
    data.count >= magic.count && data.prefix(magic.count).elementsEqual(magic)
  }

  func startIfConfigured(bundle: Bundle = .main) {
    guard pollTask == nil, let base = Self.serverBaseURL(from: bundle) else { return }
    NSLog("Exact live dev: listening to %@", base.absoluteString)
    pollTask = Task { @MainActor [weak self] in
      await self?.pollLoop(base: base)
    }
  }

  func stop() {
    pollTask?.cancel()
    pollTask = nil
  }

  private struct Manifest: Decodable {
    let revision: String
    let plan: String
    let sites: String?
    let ibc: String?
  }

  private func fetchBytes(_ url: URL, magic: [UInt8]? = nil) async -> Data? {
    var req = URLRequest(url: url)
    req.cachePolicy = .reloadIgnoringLocalCacheData
    guard let (data, resp) = try? await session.data(for: req),
      let http = resp as? HTTPURLResponse, http.statusCode == 200
    else { return nil }
    if let magic, !Self.hasMagic(data, magic) {
      return nil
    }
    return data
  }

  private func resolvePath(_ base: URL, _ path: String) -> URL? {
    guard path.hasPrefix("/") else { return nil }
    return URL(string: "\(base.absoluteString)\(path)")
  }

  /// Fetch one complete revision (manifest, plan, and any required bytecode).
  /// Returns nil without mutating `active` if any required artifact is missing, mismatched, or invalid.
  func fetchCompleteRevision(base: URL, expectedRevision: String) async -> LiveDevRevision? {
    guard
      let encoded = expectedRevision.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed),
      let manifestURL = URL(
        string: "\(base.absoluteString)/__exact_dev/ios/\(encoded)/manifest.json"),
      let manifestBytes = await fetchBytes(manifestURL),
      let manifest = try? JSONDecoder().decode(Manifest.self, from: manifestBytes),
      manifest.revision == expectedRevision,
      let planURL = resolvePath(base, manifest.plan),
      let plan = await fetchBytes(planURL, magic: Self.planMagic)
    else { return nil }

    var sites: Data? = nil
    if let sitesPath = manifest.sites {
      guard let sitesURL = resolvePath(base, sitesPath),
        let bytes = await fetchBytes(sitesURL, magic: Self.sitesMagic)
      else { return nil }
      sites = bytes
    }
    var ibc: Data? = nil
    if let ibcPath = manifest.ibc {
      guard let ibcURL = resolvePath(base, ibcPath),
        let bytes = await fetchBytes(ibcURL, magic: Self.ibcMagic)
      else { return nil }
      ibc = bytes
    }
    return LiveDevRevision(id: manifest.revision, plan: plan, sites: sites, ibc: ibc)
  }

  /// Attempt one poll step. Commits `active` and invokes `onCommit` only when the full revision
  /// succeeds. A failed fetch or failed commit leaves the previous `active` revision untouched.
  @discardableResult
  func pollOnce(
    base: URL,
    onCommit: @MainActor (LiveDevRevision) -> Bool
  ) async -> Bool {
    let prev = active?.id ?? ""
    let query = prev.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ""
    guard let versionURL = URL(string: "\(base.absoluteString)/__exact_dev/version?\(query)"),
      let data = await fetchBytes(versionURL),
      let rev = String(data: data, encoding: .utf8)?.trimmingCharacters(
        in: .whitespacesAndNewlines),
      !rev.isEmpty, rev != prev
    else { return false }

    guard let candidate = await fetchCompleteRevision(base: base, expectedRevision: rev) else {
      return false
    }
    let previous = active
    active = candidate
    if !onCommit(candidate) {
      active = previous
      return false
    }
    return true
  }

  private func pollLoop(base: URL) async {
    while !Task.isCancelled {
      _ = await pollOnce(base: base) { [weak self] revision in
        guard let screen = self?.screen else { return false }
        NSLog(
          "Exact live dev: loaded revision %@ (plan=%ld bytes, ibc=%ld bytes)",
          revision.id, revision.plan.count, revision.ibc?.count ?? 0)
        return screen.reloadLiveDevSessions()
      }
      try? await Task.sleep(nanoseconds: 400_000_000)
    }
  }
}

@MainActor func startLiveDevReloader(_ screen: ScreenController) {
  guard LiveDevReloader.serverBaseURL() != nil else { return }
  LiveDevReloader.attach(to: screen).startIfConfigured()
}

@MainActor func stopLiveDevReloader(_ screen: ScreenController?) {
  guard let screen else { return }
  LiveDevReloader.detach(from: screen)
}

@MainActor func liveDevPlan(for screen: ScreenController?) -> Data? {
  screen.flatMap { LiveDevReloader.attached(to: $0)?.currentRevision?.plan }
}

@MainActor private func liveDevScreen(for view: SessionView) -> ScreenController? {
  view.window?.rootViewController as? ScreenController
    ?? UIApplication.shared.connectedScenes
    .compactMap { ($0 as? UIWindowScene)?.keyWindow?.rootViewController as? ScreenController }
    .first
}

@MainActor func liveDevPlan(for view: SessionView) -> Data? {
  liveDevPlan(for: liveDevScreen(for: view))
}

@MainActor func liveDevSites(for view: SessionView) -> Data? {
  liveDevScreen(for: view).flatMap { LiveDevReloader.attached(to: $0)?.currentRevision?.sites }
}

@MainActor func liveDevIbc(for screen: ScreenController?) -> Data? {
  screen.flatMap { LiveDevReloader.attached(to: $0)?.currentRevision?.ibc }
}

extension ScreenController {
  @MainActor func reloadLiveDevSessions() -> Bool {
    let previous = sessions
    sessions.removeAll()
    #if TRANSPORT
      prepareAppTransport(self, restartingAt: location)
    #endif
    view.setNeedsLayout()
    view.layoutIfNeeded()
    let ready = !sessions.isEmpty && sessions.allSatisfy { $0.session != nil }
    if ready {
      for s in previous {
        s.dispose()
        s.removeFromSuperview()
      }
      return true
    }
    for s in sessions {
      s.dispose()
      s.removeFromSuperview()
    }
    sessions = previous
    return false
  }
}
