import WebKit

/// An HTTPS declaration has its own ephemeral store and no document bridge.
@MainActor final class ReaderPageGate: ExactWebViewNavigationGate {
  private let scripts: Bool
  private let live: @MainActor () -> Bool
  private let loaded: @MainActor () -> Bool
  var ask: (@MainActor (UInt64, String) -> Bool)?
  private var initial = true
  private var provisional = false
  private var committed = "about:blank"
  // The high bit distinguishes page decisions from dialog replies. A replacement
  // starts a new sequence even at the same scene node and generation.
  private var token = UInt64.random(in: (1 << 31)...UInt64(UInt32.max)) << 32
  private var pending: CheckedContinuation<Bool, Never>?

  init(
    scripts: Bool, live: @escaping @MainActor () -> Bool, loaded: @escaping @MainActor () -> Bool
  ) {
    self.scripts = scripts
    self.live = live
    self.loaded = loaded
    super.init(policy: ExactWebViewPolicy(allowedOrigins: []))
  }

  override func pageView(_ source: String) -> WKWebView? {
    guard live(), let url = URL(string: source),
      ExactWebViewPolicy.origin(url, httpsOnly: false) != nil
    else { return nil }
    let view = WKWebView(frame: .zero, configuration: webConfiguration(scripts: scripts))
    view.allowsLinkPreview = false
    view.navigationDelegate = self
    view.load(URLRequest(url: url))
    return view
  }

  func answer(_ request: UInt64, _ allow: Bool) {
    guard token == request, let reply = pending else { return }
    pending = nil
    reply.resume(returning: allow)
  }

  override func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
    detach()
  }

  override func detach() {
    answer(token, false)
    ask = nil
    super.detach()
  }

  override func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async
    -> WKNavigationActionPolicy
  {
    guard !detached, live(), !action.shouldPerformDownload, let url = action.request.url,
      ExactWebViewPolicy.origin(url, httpsOnly: false) != nil
    else { return .cancel }
    if action.targetFrame?.isMainFrame == false { return .allow }
    if initial {
      initial = false
      return .allow
    }
    guard let ask else { return .cancel }
    let kind: String
    // WebKit changes its provisional URL before asking about the redirected request.
    if provisional && webView.url == url {
      kind = "redirect"
    } else {
      switch action.navigationType {
      case .linkActivated: kind = "push"
      case .formSubmitted, .formResubmitted: kind = "form"
      default: kind = "automatic"
      }
    }
    answer(token, false)
    token += 1
    let request = token
    let value = "\(kind)\n\(committed)\n\(url.absoluteString)"
    let allow = await withCheckedContinuation { reply in
      pending = reply
      if !ask(request, value) { answer(request, false) }
    }
    return allow && token == request && !detached && live() ? .allow : .cancel
  }

  func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async
    -> WKNavigationResponsePolicy
  {
    let http = response.response as? HTTPURLResponse
    let disposition = http?.value(forHTTPHeaderField: "Content-Disposition") ?? ""
    return !detached && live() && response.canShowMIMEType
      && !disposition.lowercased().hasPrefix("attachment")
      ? .allow : .cancel
  }

  func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
    provisional = true
  }

  func webView(
    _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
    withError error: Error
  ) {
    provisional = false
  }

  override func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
    provisional = false
    committed = webView.url?.absoluteString ?? "about:blank"
  }

  override func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    // A full Mac worker queue can defer delivery beyond this delegate call.
    Task { @MainActor [weak self] in
      while let self, !self.detached, self.live(), !self.loaded() {
        do { try await Task.sleep(nanoseconds: 1_000_000) } catch { return }
      }
    }
  }
}
