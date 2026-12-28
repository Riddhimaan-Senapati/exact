import UIKit

private final class ScrollPaintMask: CALayer {
  var rect = CGRect.zero
  var margin = CGSize.zero

  func port(in bounds: CGRect) -> CGRect {
    rect.offsetBy(dx: bounds.minX, dy: bounds.minY)
  }
}

@MainActor func paintScrollMargin(
  _ host: SessionView, _ id: UInt32, _ scroll: SceneScroll?, _ clip: ExactSceneClipRect?,
  _ border: CGFloat
) -> Bool {
  guard let scroll else { return false }
  let layer = scroll.layer
  let current = layer.mask as? ScrollPaintMask
  let mask: ScrollPaintMask
  // After Back the view can keep scrolling while its node ID belongs to another page.
  if let current, host.views[id] !== scroll {
    mask = current
  } else {
    guard let clip, let scene = host.snapshot else { return false }
    let margin = scrollPaintMargin(scene, id)
    guard margin != .zero else { return false }
    mask = current ?? ScrollPaintMask()
    mask.rect = CGRect(
      x: CGFloat(clip.x) - border, y: CGFloat(clip.y) - border,
      width: CGFloat(clip.width), height: CGFloat(clip.height))
    mask.margin = margin
  }
  if layer.mask !== mask {
    suppressLayerActions(mask)
    mask.backgroundColor = UIColor.black.cgColor
    layer.mask = mask
  }
  let frame = mask.port(in: scroll.bounds).insetBy(dx: -mask.margin.width, dy: -mask.margin.height)
  if mask.frame != frame {
    mask.frame = frame
    // A pan or resize closes the room of a pressed glass.
    mask.sublayers = nil
  }
  if scroll.clipsToBounds { scroll.clipsToBounds = false }
  scroll.hasClipMask = true
  return true
}

@MainActor func inScrollMargin(_ view: UIView, _ point: CGPoint) -> Bool {
  guard let mask = view.layer.mask as? ScrollPaintMask else { return false }
  return !mask.port(in: view.bounds).contains(point)
}
