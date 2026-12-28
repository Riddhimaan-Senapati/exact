import UIKit

/// One timer per session. A hint never becomes the first responder or takes a tap.
@MainActor func refreshInterest(_ host: SessionView) {
  if let hover = host.hintHover {
    hover.validate()
    return
  }
  let hover = HintHover(target: nil, action: nil)
  hover.install(on: host)
}

extension SessionView {
  fileprivate var hintHover: HintHover? {
    gestureRecognizers?.first { $0 is HintHover } as? HintHover
  }

  @objc fileprivate func dismissHint(_ command: UIKeyCommand) { hintHover?.dismiss() }
}

private final class HintHover: UIHoverGestureRecognizer, UIGestureRecognizerDelegate {
  private weak var anchor: UIView?
  private var identity: [UInt32]?
  private var fromKeyboard = false
  private var timer: Timer?
  private weak var hint: UILabel?
  private weak var owner: UIViewController?
  private var scrolls = [NSKeyValueObservation]()
  private let escape = UIKeyCommand(
    input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(SessionView.dismissHint))

  func install(on host: SessionView) {
    cancelsTouchesInView = false
    delegate = self
    escape.wantsPriorityOverSystemBehavior = true
    addTarget(self, action: #selector(moved))
    host.addGestureRecognizer(self)
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(focusChanged), name: UIFocusSystem.didUpdateNotification,
      object: nil)
    center.addObserver(
      self, selector: #selector(resigned), name: UIApplication.willResignActiveNotification,
      object: nil)
  }

  func gestureRecognizer(
    _ gestureRecognizer: UIGestureRecognizer,
    shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
  ) -> Bool { true }

  @objc private func moved() {
    let inside = state == .began || state == .changed
    enter(inside ? view?.hitTest(location(in: view), with: nil) : nil, keyboard: false)
  }

  @objc private func resigned(_ notification: Notification) { leave() }

  @objc private func focusChanged(_ notification: Notification) {
    guard let view else { return }
    enter(UIFocusSystem.focusSystem(for: view)?.focusedItem as? UIView, keyboard: true)
  }

  private func target(_ control: UIView, _ host: SessionView, _ scene: Snapshot) -> [UInt32]? {
    guard let id = UInt32(exactly: control.tag), host.views[id] === control,
      sequence(first: control, next: \.superview).allSatisfy({
        !$0.isHidden && $0.alpha > 0.01 && $0.isUserInteractionEnabled
      }),
      let inv: ExactSceneInvocation = scene.row(id, .invocation), inv.interest != 0,
      let node = scene.node(id), node.flags & SceneFlag.disabled == 0, !scene.inert(id),
      let tip = scene.node(inv.interest)
    else { return nil }
    return [id, node.generation, inv.interest, tip.generation]
  }

  private func enter(_ hit: UIView?, keyboard: Bool) {
    guard let host = view as? SessionView, let scene = host.snapshot else { return leave() }
    var next = hit
    while let control = next, control !== host {
      next = control.superview
      guard let key = target(control, host, scene) else { continue }
      fromKeyboard = keyboard
      if control === anchor && identity == key { return }
      leave()
      anchor = control
      identity = key
      owner =
        sequence(first: control as UIResponder, next: { $0.next })
        .first { $0 is UIViewController } as? UIViewController
      owner?.addKeyCommand(escape)
      (control as? UIControl)?.addTarget(
        self, action: #selector(dismiss), for: [.primaryActionTriggered, .touchUpInside])
      while let parent = next {
        if let scroll = parent as? UIScrollView {
          scrolls.append(
            scroll.observe(\.contentOffset) { [weak self] _, _ in
              MainActor.assumeIsolated { self?.dismiss() }
            })
        }
        next = parent.superview
      }
      let delay = keyboard ? 0.18 : 0.5
      timer = Timer.scheduledTimer(withTimeInterval: delay, repeats: false) { [weak self] _ in
        MainActor.assumeIsolated { self?.show() }
      }
      return
    }
    if fromKeyboard == keyboard { leave() }
  }

  private func leave() {
    dismiss()
    anchor = nil
    identity = nil
  }

  // Keep the identity after Escape so a move inside the control cannot reopen its hint.
  @objc func dismiss() {
    guard identity != nil else { return }
    timer?.invalidate()
    timer = nil
    hint?.removeFromSuperview()
    scrolls.removeAll()
    owner?.removeKeyCommand(escape)
    owner = nil
    (anchor as? UIControl)?.removeTarget(
      self, action: #selector(dismiss), for: [.primaryActionTriggered, .touchUpInside])
  }

  func validate() {
    guard identity != nil else { return }
    guard let host = view as? SessionView, let scene = host.snapshot, let anchor,
      anchor.window != nil, target(anchor, host, scene) == identity
    else { return leave() }
    if hint != nil { show() }
  }

  private func show() {
    guard let host = view as? SessionView, let scene = host.snapshot, let anchor,
      let window = anchor.window, let key = target(anchor, host, scene), key == identity
    else { return leave() }
    let area = window.safeAreaLayoutGuide.layoutFrame.insetBy(dx: 8, dy: 8)
    let rect = anchor.convert(anchor.bounds, to: window)
    var stack = [key[2]]
    var words = [String]()
    while let id = stack.popLast() {
      let effect: ExactSceneEffect? = scene.row(id, .effect)
      guard !scene.displayNone(id), effect?.opacity != 0 else { continue }
      let text = scene.text(id)
      if !text.isEmpty { words.append(text) }
      stack.append(contentsOf: scene.children(id).reversed())
    }
    guard !words.isEmpty, area.width > 16, rect.intersects(area) else { return dismiss() }
    let label = hint ?? UILabel()
    label.isAccessibilityElement = false
    label.numberOfLines = 0
    label.font = .preferredFont(forTextStyle: .footnote)
    label.textAlignment = .center
    label.text = words.joined(separator: " ")
    label.backgroundColor = .secondarySystemBackground
    label.layer.cornerRadius = 6
    label.clipsToBounds = true
    let size = label.sizeThatFits(CGSize(width: min(288, area.width - 16), height: area.height))
    let width = min(area.width, size.width + 16)
    let height = min(area.height, size.height + 8)
    let above = rect.minY - height - 6
    let y = above >= area.minY ? above : min(rect.maxY + 6, area.maxY - height)
    let x = max(area.minX, min(rect.midX - width / 2, area.maxX - width))
    label.frame = host.convert(CGRect(x: x, y: y, width: width, height: height), from: window)
    host.addSubview(label)
    hint = label
  }
}
