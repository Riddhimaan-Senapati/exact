import Network
import WebKit

#if os(iOS)
  import UIKit
#else
  import AppKit
#endif

@main @MainActor struct WebPage {
  static func wait(_ condition: () -> Bool, line: UInt = #line) {
    let end = Date(timeIntervalSinceNow: 12)
    while !condition() {
      precondition(Date() < end, "Timed out at line \(line)")
      _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
    }
  }

  static func main() throws {
    let parameters = NWParameters.tcp
    parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
    let server = try NWListener(using: parameters)
    var hits: [String] = []
    server.newConnectionHandler = { connection in
      connection.start(queue: .main)
      connection.receive(minimumIncompleteLength: 1, maximumLength: 4096) { data, _, _, _ in
        guard let data,
          let path = String(decoding: data, as: UTF8.self).split(separator: " ").dropFirst().first
        else { return }
        if path == "/ok" { precondition(data.starts(with: "POST /ok ".utf8)) }
        MainActor.assumeIsolated { hits.append(String(path)) }
        let status = path == "/go" ? "302 Found\r\nLocation: /end" : "200 OK"
        let attachment = path == "/attachment" ? "Content-Disposition: attachment\r\n" : ""
        let html =
          path == "/"
          ? """
          <meta name="viewport" content="width=device-width">
          <iframe src="/child"></iframe><a id="link" href="/link">Link</a>
          <a id="save" href="/file" download>Save</a>
          <form method="post" action="/post"></form><div style="height:4000px"></div>
          """ : "<p>Next</p>"
        let reply =
          "HTTP/1.1 \(status)\r\nContent-Type: text/html\r\n\(attachment)Connection: close\r\n\r\n\(html)"
        connection.send(
          content: Data(reply.utf8), completion: .contentProcessed { _ in connection.cancel() })
      }
    }
    server.start(queue: .main)
    defer { server.cancel() }
    wait { (server.port?.rawValue ?? 0) > 0 }
    let base = "http://127.0.0.1:\(server.port!.rawValue)"
    let frame = CGRect(x: 0, y: 0, width: 320, height: 300)
    #if os(iOS)
      let window = UIWindow(frame: UIScreen.main.bounds)
      window.rootViewController = UIViewController()
      window.makeKeyAndVisible()
      let parent = window.rootViewController!.view!
    #else
      _ = NSApplication.shared
      let window = NSWindow(contentRect: frame, styleMask: [], backing: .buffered, defer: true)
      let parent = window.contentView!
    #endif
    let reader = ExactWebViewReader(frame: frame)
    parent.addSubview(reader)
    defer {
      reader.detach()
      withExtendedLifetime(window) {}
    }
    var requests: [String] = []
    var busy = true
    var loads = 0
    let gate = ReaderPageGate(
      scripts: true, live: { true },
      loaded: {
        if busy {
          busy = false
          return false
        }
        loads += 1
        return true
      })
    gate.ask = { token, value in
      requests.append(value.replacingOccurrences(of: base, with: ""))
      // A stale answer must not release the suspended action.
      gate.answer(token - 1, true)
      DispatchQueue.main.async {
        gate.answer(token, ["/go", "/attachment", "/ok"].contains(where: value.hasSuffix))
      }
      return true
    }
    reader.present(
      session: 1, node: 2, generation: 3, document: 4, source: base + "/", width: 320,
      policy: { true }, resized: { _, _ in false }, makeGate: { _, _ in gate },
      csp: "", rules: "")
    wait { loads == 1 }
    let web = reader.content!
    func js(_ script: String) -> Int {
      var answer: Int?
      web.evaluateJavaScript(script) { value, _ in answer = value as? Int }
      wait { answer != nil }
      return answer!
    }
    precondition(requests.isEmpty && hits.contains("/child"))
    #if os(iOS)
      var scrolled = false
      web.callAsyncJavaScript(
        """
        await new Promise(requestAnimationFrame)
        scrollTo(0, 540)
        await new Promise(requestAnimationFrame)
        return scrollY
        """, arguments: [:], in: nil, in: .defaultClient
      ) { result in
        scrolled = (try? result.get() as? Int) == 540
      }
      wait { scrolled }
    #else
      precondition(js("scrollTo(0, 540); scrollY") == 540)
    #endif
    func refused(_ script: String, count: Int) {
      _ = js(script + "; 1")
      if script.contains("/attachment") { wait { hits.contains("/attachment") } }
      wait { requests.count >= count && !web.isLoading }
      let y = js("scrollY")
      precondition(y == 540 && loads == 1, "y=\(y) loads=\(loads) requests=\(requests)")
    }
    refused(
      "document.getElementById('save').click(); document.getElementById('link').click()", count: 1)
    refused("document.forms[0].submit()", count: 2)
    refused("location='/go'", count: 4)
    refused("location='/no'", count: 5)
    refused("location='/attachment'", count: 6)
    _ = js("document.forms[0].action='/ok'; document.forms[0].submit(); 1")
    wait { loads == 2 }
    precondition(web.url?.path == "/ok")
    precondition(
      requests == [
        "push\n/\n/link", "form\n/\n/post", "automatic\n/\n/go", "redirect\n/\n/end",
        "automatic\n/\n/no", "automatic\n/\n/attachment", "form\n/\n/ok",
      ], "\(requests)")
    precondition(Set(hits).isDisjoint(with: ["/link", "/file", "/post", "/end", "/no"]), "\(hits)")
    precondition(hits.filter { $0 == "/ok" }.count == 1 && hits.contains("/attachment"), "\(hits)")
    print("passed", requests, hits)
  }
}
