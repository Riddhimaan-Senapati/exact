import UIKit

// A pinned sidebar and its page are peers. Let UIKit see the same touch on both
// native pans so it owns the drag, its velocity and all scroll delegate calls.
class ChainScroll: ChainScrollBase {
  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    sharePagePan(self, super.hitTest(point, with: event), event)
  }

  private var pageTouch: PageTouch? {
    gestureRecognizers?.first { $0 is PageTouch } as? PageTouch
  }

  override func willMove(toSuperview newSuperview: UIView?) {
    if superview != nil && superview !== newSuperview {
      pageTouch?.detach()
      if let side = panGestureRecognizer.view as? ChainScroll, side !== self {
        side.pageTouch?.detach()
      }
    }
    super.willMove(toSuperview: newSuperview)
  }

  fileprivate var travel: ClosedRange<CGFloat> {
    let inset = adjustedContentInset
    let top = -inset.top
    return top...max(top, contentSize.height + inset.bottom - bounds.height)
  }

  fileprivate func canMove(_ dy: CGFloat) -> Bool {
    let tolerance = 0.5 / max(1, traitCollection.displayScale)
    return dy > 0
      ? contentOffset.y > travel.lowerBound + tolerance
      : contentOffset.y < travel.upperBound - tolerance
  }

  override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
    guard let pan = gesture as? UIPanGestureRecognizer, let page = pageTouch?.page,
      pan === panGestureRecognizer || pan === page.panGestureRecognizer
    else { return super.gestureRecognizerShouldBegin(gesture) }
    let velocity = pan.velocity(in: nil)
    let outward =
      abs(velocity.y) > abs(velocity.x) && !canMove(velocity.y)
      && page.canMove(velocity.y) && (velocity.y < 0 || refreshControl == nil)
    if pan === page.panGestureRecognizer { return outward }
    return !outward && super.gestureRecognizerShouldBegin(gesture)
  }
}

@MainActor func sharePagePan(_ side: ChainScroll, _ hit: UIView?, _ event: UIEvent?) -> UIView? {
  guard event?.type == .touches, let hit, side.isScrollEnabled, side.panGestureRecognizer.isEnabled,
    side.traitCollection.horizontalSizeClass == .regular,
    let row = side.superview, !(row is UIScrollView), side.bounds.width * 2 < row.bounds.width,
    side.frame.minY == row.bounds.minY, side.frame.height == row.bounds.height,
    side.maximumZoomScale == 1,
    side.frame.minX == row.bounds.minX || side.frame.maxX == row.bounds.maxX,
    !side.isDragging, !side.isDecelerating, !side.canMove(-1) || !side.canMove(1),
    sequence(first: hit, next: \.superview).first(where: { $0 is UIScrollView }) === side
  else { return hit }
  let remaining = row.bounds.divided(
    atDistance: side.frame.width, from: side.frame.minX == row.bounds.minX ? .minXEdge : .maxXEdge
  ).remainder
  var target: ChainScroll?
  for case let page as ChainScroll in row.subviews where page !== side {
    guard page.frame == remaining || page.frame == row.bounds, !page.isHidden, page.alpha > 0.01,
      page.isUserInteractionEnabled, page.isScrollEnabled, page.panGestureRecognizer.isEnabled,
      page.maximumZoomScale == 1,
      !page.isTracking, !page.isDragging, page.travel.lowerBound < page.travel.upperBound,
      page.panGestureRecognizer.view === page
    else { continue }
    guard target == nil else { return hit }
    target = page
  }
  if let target {
    let touch = PageTouch(target: nil, action: nil)
    touch.page = target
    touch.cancelsTouchesInView = false
    touch.delaysTouchesEnded = false
    side.addGestureRecognizer(touch)
    side.addGestureRecognizer(target.panGestureRecognizer)
    touch.returnWhenIdle()
  }
  return hit
}

// Hit testing can visit the sidebar even when a control in front wins the touch.
private final class PageTouch: UIGestureRecognizer {
  weak var page: ChainScroll?
  override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
  override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
    state = .failed
  }
  override func reset() {
    super.reset()
    returnWhenIdle()
  }
  func returnWhenIdle() {
    DispatchQueue.main.async { [weak self] in
      if let self, numberOfTouches == 0 { detach() }
    }
  }

  func detach() {
    guard let view else { return }
    if let page, page.panGestureRecognizer.view === view {
      page.addGestureRecognizer(page.panGestureRecognizer)
    }
    view.removeGestureRecognizer(self)
  }
}
