import AppKit
import ExactAppModules

final class DesktopWindowModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [RoutePanel.tag: RoutePanel.factory { RoutePanel(owner: $0, events: $1) }]
  }

  fileprivate var names = Set<String>()
}

private final class RouteContainer: NSView {
  override func willRemoveSubview(_ subview: NSView) {
    window?.orderOut(nil)
    super.willRemoveSubview(subview)
  }
}

private func anchoredOrigin(_ edge: CGRectEdge, inset: CGFloat, size: NSSize, in area: NSRect)
  -> NSPoint
{
  let x = max(0, area.width - size.width)
  let y = max(0, area.height - size.height)
  switch edge {
  case .minXEdge: return NSPoint(x: area.minX + min(inset, x), y: area.minY + y / 2)
  case .maxXEdge: return NSPoint(x: area.minX + max(0, x - inset), y: area.minY + y / 2)
  case .minYEdge: return NSPoint(x: area.minX + x / 2, y: area.minY + min(inset, y))
  case .maxYEdge: return NSPoint(x: area.minX + x / 2, y: area.minY + max(0, y - inset))
  }
}

@MainActor private final class PanelAnchor: NSObject {
  private weak var window: NSPanel?
  private var edge: CGRectEdge?
  private var inset: CGFloat = 0
  private var display: NSNumber?

  func update(_ panel: NSPanel, edge choice: PanelEdge, inset distance: CGFloat) {
    let next: CGRectEdge? =
      switch choice {
      case .free: nil
      case .left: .minXEdge
      case .right: .maxXEdge
      case .top: .maxYEdge
      case .bottom: .minYEdge
      }
    // A route or size change must not undo a drag.
    guard next != edge || distance != inset else { return }
    detach()
    edge = next
    inset = distance
    guard next != nil else { return }
    window = panel
    display = panel.screen.flatMap(number)
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(place), name: NSWindow.didResizeNotification, object: panel)
    center.addObserver(
      self, selector: #selector(place), name: NSApplication.didChangeScreenParametersNotification,
      object: nil)
    center.addObserver(
      self, selector: #selector(detach), name: NSWindow.willMoveNotification, object: panel)
    place()
  }

  @objc func detach(_ note: Notification? = nil) {
    NotificationCenter.default.removeObserver(self)
    window = nil
  }

  private func number(_ screen: NSScreen) -> NSNumber? {
    screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber
  }

  @objc private func place(_ note: Notification? = nil) {
    guard let window, let edge else { return }
    let screens = NSScreen.screens
    guard let screen = screens.first(where: { number($0) == display }) ?? screens.first else {
      return
    }
    display = number(screen)
    let origin = anchoredOrigin(
      edge, inset: inset, size: window.frame.size, in: screen.visibleFrame)
    if origin != window.frame.origin { window.setFrameOrigin(origin) }
  }
}

private final class RoutePanel: LocalDesktopWindow_RoutePanel {
  let owner: DesktopWindowModule
  let mount = NSView()
  let container = RouteContainer()
  let anchor = PanelAnchor()
  var name: String?
  var panel: NSPanel?
  override var view: NSView { mount }

  init(owner: DesktopWindowModule, events: ExactNativeEvents) {
    self.owner = owner
    super.init(events: events)
  }

  override func update(_ props: Props) throws {
    let clear = props.chrome == "clear"
    let size = NSSize(width: props.panelWidth ?? 200, height: props.panelHeight ?? 48)
    let inset = props.edgeInset ?? 0
    guard size.width.isFinite, size.width > 0, size.height.isFinite, size.height > 0,
      inset.isFinite, inset >= 0
    else {
      throw NSError(
        domain: "route-panel", code: 2,
        userInfo: [
          NSLocalizedDescriptionKey:
            "Use positive panelWidth and panelHeight and a nonnegative edgeInset."
        ])
    }
    guard props.chrome == nil || clear || props.chrome == "utility",
      props.level == nil || props.level == "floating" || props.level == "statusBar",
      !props.panelName.isEmpty, name == props.panelName || !owner.names.contains(props.panelName)
    else {
      throw NSError(
        domain: "route-panel", code: 1,
        userInfo: [
          NSLocalizedDescriptionKey:
            "Choose a unique panelName, utility or clear chrome and floating or statusBar level."
        ])
    }
    if panel == nil { container.setFrameSize(size) }
    try owner.context.setRoute(props.route, in: container)
    if let name { owner.names.remove(name) }
    name = props.panelName
    owner.names.insert(props.panelName)
    let style: NSWindow.StyleMask =
      clear
      ? [.borderless, .nonactivatingPanel] : [.titled, .utilityWindow, .nonactivatingPanel]
    let window =
      panel
      ?? NSPanel(
        contentRect: container.bounds, styleMask: style, backing: .buffered, defer: false)
    if window.styleMask != style { window.styleMask = style }
    window.title = props.panelName
    window.isOpaque = !clear
    window.backgroundColor = clear ? .clear : .windowBackgroundColor
    window.hasShadow = !clear
    window.level = props.level == "statusBar" ? .statusBar : .floating
    window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    window.hidesOnDeactivate = false
    window.isMovableByWindowBackground = true
    if panel == nil {
      panel = window
      window.isReleasedWhenClosed = false
      window.contentView = container
      window.center()
    }
    if container.bounds.size != size { window.setContentSize(size) }
    anchor.update(window, edge: props.edge ?? .free, inset: inset)
    if !window.isVisible { window.orderFrontRegardless() }
  }

  override func destroy() {
    anchor.detach()
    panel?.orderOut(nil)
    panel?.contentView = nil
    panel = nil
    try? owner.context.setRoute(nil, in: container)
    if let name { owner.names.remove(name) }
    name = nil
  }
}
