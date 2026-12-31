// The redirects that pictures follow (LLP 1240.003 D1), with the delegates of UIKit and AppKit.
// Nothing leaves the process: this protocol answers for every server.
final class FakeWeb: URLProtocol {
  nonisolated(unsafe) static var asked: [URLRequest] = []

  override class func canInit(with request: URLRequest) -> Bool { true }
  override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
  override func stopLoading() {}

  override func startLoading() {
    Self.asked.append(request)
    let url = request.url!
    var next: String?
    if let to = url.query { next = to }
    if url.path.hasPrefix("/loop") {
      next = "https://a.test/loop/\(Int(url.lastPathComponent)! + 1)"
    }
    guard let next else {
      let found = HTTPURLResponse(
        url: url, statusCode: 200, httpVersion: nil, headerFields: nil)!
      client?.urlProtocol(self, didReceive: found, cacheStoragePolicy: .notAllowed)
      client?.urlProtocol(self, didLoad: Data("picture".utf8))
      client?.urlProtocolDidFinishLoading(self)
      return
    }
    let moved = HTTPURLResponse(
      url: url, statusCode: 302, httpVersion: nil, headerFields: ["Location": next])!
    var request = request
    request.url = URL(string: next)!
    client?.urlProtocol(self, wasRedirectedTo: request, redirectResponse: moved)
    client?.urlProtocol(self, didReceive: moved, cacheStoragePolicy: .notAllowed)
    client?.urlProtocolDidFinishLoading(self)
  }
}

func check<Delegate: URLSessionDataDelegate>(
  _ delegate: Delegate,
  _ register: (URLSessionDataTask, @escaping (Data?, HTTPURLResponse?, Error?) -> Void) -> Void
) {
  let settings = URLSessionConfiguration.ephemeral
  settings.protocolClasses = [FakeWeb.self]
  let session = URLSession(configuration: settings, delegate: delegate, delegateQueue: nil)
  defer { session.invalidateAndCancel() }
  func load(_ url: String) -> (asked: [String], data: Data?, from: String?, error: Error?) {
    FakeWeb.asked = []
    var request = URLRequest(url: URL(string: url)!)
    request.setValue("\"1\"", forHTTPHeaderField: "If-None-Match")
    let done = DispatchSemaphore(value: 0)
    var answer: (Data?, String?, Error?)
    let task = session.dataTask(with: request)
    register(task) { data, response, error in
      answer = (data, response?.url?.absoluteString, error)
      done.signal()
    }
    task.resume()
    precondition(done.wait(timeout: .now() + 10) == .success, "no answer for \(url)")
    return (FakeWeb.asked.map { $0.url!.absoluteString }, answer.0, answer.1, answer.2)
  }
  let far = "https://b.test/photo.png"
  let cover = load("https://a.test/cover?\(far)")
  precondition(cover.asked == ["https://a.test/cover?\(far)", far], "\(cover.asked)")
  precondition(cover.data == Data("picture".utf8) && cover.error == nil)
  precondition(cover.from == far, "the loader cannot tell that the picture moved")
  let validators = FakeWeb.asked.map { $0.value(forHTTPHeaderField: "If-None-Match") }
  precondition(validators == ["\"1\"", nil], "\(validators)")
  let plain = load("https://a.test/cover?http://b.test/photo.png")
  precondition(plain.asked.count == 1 && plain.data == nil && plain.error != nil)
  let loop = load("https://a.test/loop/0")
  precondition(loop.asked.count == 6 && loop.data == nil && loop.error != nil, "\(loop.asked)")
}

let appKit = MacImageSessionDelegate()
check(appKit) { appKit.register($0, done: $1) }
let uiKit = ImageSessionDelegate()
check(uiKit) { uiKit.register($0, done: $1) }
