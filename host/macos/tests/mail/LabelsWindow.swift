import Metal
import QuartzCore

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("missing search window")
    }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func view(_ name: String) -> NSView? { find(name).flatMap { host.views[$0] } }
    func wait(_ name: String) {
      let deadline = Date().addingTimeInterval(8)
      while view(name) == nil {
        if Date() > deadline { fatalError("waiting for \(name)") }
        RunLoop.main.run(mode: .default, before: deadline)
      }
      window.layoutIfNeeded()
    }
    window.setContentSize(NSSize(width: 480, height: 600))
    wait("center")
    let center = view("center")!
    var root = center.layer!
    while let parent = root.superlayer { root = parent }
    let descriptor = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: .bgra8Unorm, width: Int(root.bounds.width), height: Int(root.bounds.height),
      mipmapped: false)
    descriptor.usage = [.renderTarget, .shaderRead, .shaderWrite]
    let texture = MTLCreateSystemDefaultDevice()!.makeTexture(descriptor: descriptor)!
    let queue = texture.device.makeCommandQueue()!
    let renderer = CARenderer(mtlTexture: texture, options: [kCARendererMetalCommandQueue: queue])
    renderer.layer = root
    renderer.bounds = root.bounds
    root.speed = 0
    root.timeOffset = 1
    defer {
      renderer.layer = nil
      root.speed = 1
      root.timeOffset = 0
    }
    func present() {
      CATransaction.flush()
      renderer.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
      renderer.addUpdate(renderer.bounds)
      renderer.render()
      renderer.endFrame()
    }
    func edge(_ view: NSView, displayed: Bool) -> CGFloat {
      let layer = view.layer!
      let frame = displayed ? layer.presentation()!.frame : layer.frame
      precondition(frame.size == layer.bounds.size)
      let x = expectsWorker ? frame.maxX : frame.minX
      return view.superview!.convert(CGPoint(x: x, y: frame.midY), to: host).x
    }
    present()
    let start = edge(center, displayed: true)
    precondition(host.performAccessiblePress(find("toggle")!))
    wait("leading")
    let leading = view("leading")!
    precondition(view("center") == nil && center.window == nil)
    precondition(host.focusMacNodeById(find("query")!, notifyEngine: true))
    let end = edge(leading, displayed: false)
    precondition(abs(end - start) > 80)
    root.timeOffset += 0.15
    present()
    let middle = edge(leading, displayed: true)
    if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
      precondition(middle == end)
      return
    }
    precondition(middle > min(start, end) + 1 && middle < max(start, end) - 1)
    precondition(host.performAccessiblePress(find("toggle")!))
    wait("center")
    present()
    let back = view("center")!
    precondition(abs(edge(back, displayed: true) - middle) < 1)
    root.timeOffset += 0.15
    present()
    let reverse = edge(back, displayed: true)
    precondition(reverse > min(start, middle) && reverse < max(start, middle))
  }
}
