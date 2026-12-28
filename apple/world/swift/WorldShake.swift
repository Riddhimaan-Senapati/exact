import UIKit

// A player enables shake by giving this game the focus. UIKit sends a single
// begin and end for the whole gesture, regardless of how many peaks it has.
@MainActor
func applyWorldFocus(_ session: SessionView, _ kind: UInt32, _ id: UInt32) {
  if kind == 2, let world = session.views[id] as? WorldView {
    guard session.takeFocus(id, world) else { return }
    world.syncControllers()
  } else if kind == 3 {
    session.views.values.first { $0.isFirstResponder && $0 is WorldView }?.resignFirstResponder()
  }
}

extension WorldView {
  override var canBecomeFirstResponder: Bool {
    guard let handle else { return false }
    return controllerActive && exact_world_wants_shake(handle)
      && sequence(first: self as UIView, next: { $0.superview }).allSatisfy {
        $0.isUserInteractionEnabled && $0.alpha > 0.01
      }
  }

  override func resignFirstResponder() -> Bool {
    pendingShake = nil
    return super.resignFirstResponder()
  }

  override func motionBegan(_ motion: UIEvent.EventSubtype, with event: UIEvent?) {
    guard motion == .motionShake, isFirstResponder, canBecomeFirstResponder else {
      return super.motionBegan(motion, with: event)
    }
    // Even a brief interruption between the two UIKit events cancels the gesture.
    pendingShake = sequence(first: self as UIView, next: { $0.superview }).flatMap { view in
      [
        view.observe(\.isUserInteractionEnabled) { [weak self] view, _ in
          MainActor.assumeIsolated {
            if !view.isUserInteractionEnabled { self?.pendingShake = nil }
          }
        },
        view.observe(\.alpha) { [weak self] view, _ in
          MainActor.assumeIsolated { if view.alpha <= 0.01 { self?.pendingShake = nil } }
        },
      ]
    }
  }

  override func motionCancelled(_ motion: UIEvent.EventSubtype, with event: UIEvent?) {
    guard motion == .motionShake, pendingShake != nil else {
      return super.motionCancelled(motion, with: event)
    }
    pendingShake = nil
  }

  override func motionEnded(_ motion: UIEvent.EventSubtype, with event: UIEvent?) {
    guard motion == .motionShake, pendingShake != nil else {
      return super.motionEnded(motion, with: event)
    }
    pendingShake = nil
    guard isFirstResponder, canBecomeFirstResponder, let handle else { return }
    if !exact_world_shake(handle, event?.timestamp ?? 0) {
      onRefusal?("The game could not take the shake. Try again in a moment.")
    }
  }
}
