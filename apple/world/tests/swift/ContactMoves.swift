import Foundation

final class UITouch: NSObject {
  let timestamp: Double
  init(_ time: Double) { timestamp = time }
  func location(in _: WorldView) -> CGPoint { .zero }
}

struct UIEvent {
  let timestamp = 1.0
  func coalescedTouches(for touch: UITouch) -> [UITouch] { [UITouch(timestamp), touch] }
}

@MainActor class WorldView {
  let surfaceName = "dice"
  let acceptsInput = true
  let handle = OpaquePointer(bitPattern: 1)
  var onRefusal: ((String) -> Void)?
  var moves = [UInt8]()
  var released = [UInt8]()

  func exact_world_contact(
    _: OpaquePointer, _ slot: UInt8, _ phase: UInt8, _: Double, _: Double, _: Double
  ) -> Bool {
    if phase == 1 {
      moves.append(slot)
      return moves.count > 2
    }
    if phase > 1 { released.append(slot) }
    return true
  }

  func forgetTouches() {}
  func touchesBegan(_: Set<UITouch>, with _: UIEvent?) {}
  func touchesMoved(_: Set<UITouch>, with _: UIEvent?) {}
  func touchesEnded(_: Set<UITouch>, with _: UIEvent?) {}
  func touchesCancelled(_: Set<UITouch>, with _: UIEvent?) {}
}

@main struct ContactMoves {
  @MainActor static func main() {
    let world = TwoContactWorldView()
    world.contactLimit = 16
    var refusals = [String]()
    world.onRefusal = { refusals.append($0) }
    let first = UITouch(2)
    let second = UITouch(3)
    world.touchesBegan([first, second], with: nil)
    world.touchesMoved([first, second], with: UIEvent())
    precondition(
      refusals.count == 1 && refusals[0].contains("move") && refusals[0].contains("full"))
    world.touchesMoved([first], with: nil)
    world.touchesEnded([second], with: nil)
    world.touchesCancelled([first], with: nil)
    precondition(
      world.moves == [0, 1, 0, 1, 0] && world.released == [1, 0] && refusals.count == 1)
  }
}
