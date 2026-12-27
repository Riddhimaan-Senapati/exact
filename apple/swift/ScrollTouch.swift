import UIKit

protocol SceneTapTarget: AnyObject {}

@MainActor
protocol ScrollPressTracking: UIControl, SceneTapTarget {
  var pressOrigin: CGPoint? { get set }
}

extension ScrollPressTracking {
  func beginPress(_ touch: UITouch) {
    let inScroll = sequence(first: self as UIView, next: \.superview).contains {
      $0 is SceneTapScroll
    }
    pressOrigin = inScroll ? touch.location(in: nil) : nil
  }

  // A scroll view can decline a pan that stays inside one wide row.
  func continuePress(_ touch: UITouch, with event: UIEvent?) -> Bool {
    guard let pressOrigin else { return true }
    let point = touch.location(in: nil)
    guard hypot(point.x - pressOrigin.x, point.y - pressOrigin.y) > 22 else { return true }
    cancelTracking(with: event)
    isHighlighted = false
    return false
  }
}

class SceneControlBase: LinkFeedbackControl, ScrollPressTracking {
  var pressOrigin: CGPoint?

  override func beginTracking(_ touch: UITouch, with event: UIEvent?) -> Bool {
    beginPress(touch)
    return super.beginTracking(touch, with: event)
  }

  override func continueTracking(_ touch: UITouch, with event: UIEvent?) -> Bool {
    continuePress(touch, with: event) && super.continueTracking(touch, with: event)
  }
}

class SceneTapScroll: UIScrollView, UIGestureRecognizerDelegate {
  // https://developer.apple.com/documentation/uikit/uiscrollview/touchesshouldcancel(in:)
  override func touchesShouldCancel(in view: UIView) -> Bool {
    view is SceneTapTarget || super.touchesShouldCancel(in: view)
  }

  private weak var chainedSibling: UIScrollView?
  private var chainedStartOffsetY: CGFloat = 0
  private var chainedOriginY: CGFloat = 0
  private var chainedPan: UIPanGestureRecognizer?
  private var decelLink: CADisplayLink?
  private weak var decelTarget: UIScrollView?
  private var decelVelocityY: CGFloat = 0
  private var decelLastTime: CFTimeInterval = 0

  private final class DecelProxy: NSObject {
    weak var owner: SceneTapScroll?
    init(_ owner: SceneTapScroll) { self.owner = owner }
    @objc func step(_ link: CADisplayLink) {
      guard let owner else {
        link.invalidate()
        return
      }
      MainActor.assumeIsolated { owner.stepChainedDeceleration(link) }
    }
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window == nil {
      stopChainedDeceleration(notifyEnd: true)
      chainedSibling = nil
      return
    }
    if chainedPan == nil {
      let pan = UIPanGestureRecognizer(target: self, action: #selector(handleChainedPan(_:)))
      pan.delegate = self
      pan.cancelsTouchesInView = true
      addGestureRecognizer(pan)
      chainedPan = pan
    }
  }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
    stopChainedDeceleration(notifyEnd: true)
    super.touchesBegan(touches, with: event)
  }

  private func stopChainedDeceleration(notifyEnd: Bool) {
    let target = decelTarget
    decelLink?.invalidate()
    decelLink = nil
    decelTarget = nil
    decelVelocityY = 0
    decelLastTime = 0
    if notifyEnd, let target {
      target.delegate?.scrollViewDidEndDecelerating?(target)
    }
  }

  private func startChainedDeceleration(on sib: UIScrollView, velocityY: CGFloat) {
    stopChainedDeceleration(notifyEnd: false)
    guard abs(velocityY) > 40 else {
      sib.delegate?.scrollViewDidEndDecelerating?(sib)
      return
    }
    decelTarget = sib
    decelVelocityY = velocityY
    decelLastTime = 0
    let link = CADisplayLink(target: DecelProxy(self), selector: #selector(DecelProxy.step(_:)))
    if #available(iOS 15.0, *) {
      link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
    }
    link.add(to: .main, forMode: .common)
    decelLink = link
  }

  private func stepChainedDeceleration(_ link: CADisplayLink) {
    guard let sib = decelTarget, !sib.isDragging, !sib.isTracking, window != nil,
      sib.window === window
    else {
      stopChainedDeceleration(notifyEnd: false)
      return
    }
    let now = link.timestamp
    let dt =
      decelLastTime > 0
      ? min(max(now - decelLastTime, 0.001), 0.05)
      : min(max(link.targetTimestamp - link.timestamp, 0.001), 0.05)
    decelLastTime = now
    let rate = UIScrollView.DecelerationRate.normal.rawValue
    let decay = pow(rate, dt * 1000.0)
    let nextV = decelVelocityY * decay
    let deltaY = (nextV - decelVelocityY) / (1000.0 * log(rate))
    decelVelocityY = nextV
    let oi = sib.adjustedContentInset
    let oMinY = -oi.top
    let oMaxY = max(oMinY, sib.contentSize.height + oi.bottom - sib.bounds.height)
    let rawY = sib.contentOffset.y - deltaY
    let clampedY = min(oMaxY, max(oMinY, rawY))
    sib.setContentOffset(CGPoint(x: sib.contentOffset.x, y: clampedY), animated: false)
    if abs(decelVelocityY) < 15 || clampedY != rawY {
      stopChainedDeceleration(notifyEnd: true)
    }
  }

  private func isInteractiveInHierarchy(_ view: UIView) -> Bool {
    var cur: UIView? = view
    while let v = cur {
      if v.isHidden || v.alpha <= 0.01 || !v.isUserInteractionEnabled { return false }
      cur = v.superview
    }
    return true
  }

  private func canScroll(_ s: UIScrollView, atTop: Bool, atBottom: Bool, tol: CGFloat) -> Bool {
    let oi = s.adjustedContentInset
    let oMinY = -oi.top
    let oMaxY = max(oMinY, s.contentSize.height + oi.bottom - s.bounds.height)
    guard oMaxY > oMinY + tol else { return false }
    return (atTop && s.contentOffset.y > oMinY + tol)
      || (atBottom && s.contentOffset.y < oMaxY - tol)
  }

  private func findScrollableAncestor(atTop: Bool, atBottom: Bool, tol: CGFloat) -> UIScrollView? {
    var cur = superview
    while let v = cur {
      if let outer = v as? UIScrollView, outer.isScrollEnabled, isInteractiveInHierarchy(outer),
        canScroll(outer, atTop: atTop, atBottom: atBottom, tol: tol)
      {
        return outer
      }
      cur = v.superview
    }
    return nil
  }

  private func firstPageScroll(in view: UIView, tol: CGFloat, depth: Int) -> UIScrollView? {
    if let s = view as? UIScrollView, s !== self, s.isScrollEnabled, isInteractiveInHierarchy(s) {
      let oi = s.adjustedContentInset
      let oMinY = -oi.top
      let oMaxY = max(oMinY, s.contentSize.height + oi.bottom - s.bounds.height)
      if oMaxY > oMinY + tol, s.bounds.width >= 745, s.bounds.width > bounds.width * 1.5 {
        return s
      }
    }
    guard depth > 0 else { return nil }
    for sub in view.subviews {
      if let found = firstPageScroll(in: sub, tol: tol, depth: depth - 1) { return found }
    }
    return nil
  }

  private func findSiblingPageScroll(tol: CGFloat) -> UIScrollView? {
    var cur: UIView? = self
    while let v = cur, let parent = v.superview {
      for sib in parent.subviews where sib !== v {
        if let found = firstPageScroll(in: sib, tol: tol, depth: 2) { return found }
      }
      cur = parent
    }
    return nil
  }

  private func edgeState(for vel: CGPoint) -> (atTop: Bool, atBottom: Bool, tol: CGFloat)? {
    guard let win = window, win.bounds.width >= 745 else { return nil }
    guard abs(vel.y) > abs(vel.x), vel.y != 0 else { return nil }
    let inset = adjustedContentInset
    let minY = -inset.top
    let maxY = max(minY, contentSize.height + inset.bottom - bounds.height)
    let tol = 1.0 / max(1.0, traitCollection.displayScale)
    let atTop = vel.y > 0 && contentOffset.y <= minY + tol
    let atBottom = vel.y < 0 && contentOffset.y >= maxY - tol
    guard atTop || atBottom else { return nil }
    return (atTop, atBottom, tol)
  }

  override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
    if gesture === chainedPan, let pan = gesture as? UIPanGestureRecognizer {
      stopChainedDeceleration(notifyEnd: true)
      let vel = pan.velocity(in: self)
      guard let (atTop, atBottom, tol) = edgeState(for: vel) else { return false }
      guard findScrollableAncestor(atTop: atTop, atBottom: atBottom, tol: tol) == nil else {
        return false
      }
      guard let sib = findSiblingPageScroll(tol: tol),
        canScroll(sib, atTop: atTop, atBottom: atBottom, tol: tol)
      else { return false }
      chainedSibling = sib
      chainedStartOffsetY = sib.contentOffset.y
      chainedOriginY = contentOffset.y
      return true
    }
    let superAllows = super.gestureRecognizerShouldBegin(gesture)
    guard gesture === panGestureRecognizer else { return superAllows }
    stopChainedDeceleration(notifyEnd: true)
    let vel = panGestureRecognizer.velocity(in: self)
    guard let (atTop, atBottom, tol) = edgeState(for: vel) else { return superAllows }
    if findScrollableAncestor(atTop: atTop, atBottom: atBottom, tol: tol) != nil {
      return false
    }
    if let sib = findSiblingPageScroll(tol: tol),
      canScroll(sib, atTop: atTop, atBottom: atBottom, tol: tol)
    {
      return false
    }
    return superAllows
  }

  @objc private func handleChainedPan(_ pan: UIPanGestureRecognizer) {
    guard let sib = chainedSibling else { return }
    let dy = pan.translation(in: self).y
    let oi = sib.adjustedContentInset
    let oMinY = -oi.top
    let oMaxY = max(oMinY, sib.contentSize.height + oi.bottom - sib.bounds.height)
    let nextY = min(oMaxY, max(oMinY, chainedStartOffsetY - dy))
    sib.setContentOffset(CGPoint(x: sib.contentOffset.x, y: nextY), animated: false)
    if contentOffset.y != chainedOriginY {
      setContentOffset(CGPoint(x: contentOffset.x, y: chainedOriginY), animated: false)
    }
    if pan.state == .ended {
      let vy = pan.velocity(in: self).y
      chainedSibling = nil
      startChainedDeceleration(on: sib, velocityY: vy)
    } else if pan.state == .cancelled || pan.state == .failed {
      chainedSibling = nil
      sib.delegate?.scrollViewDidEndDecelerating?(sib)
    }
  }
}
