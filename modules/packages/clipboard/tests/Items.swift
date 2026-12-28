import ExactAppModules
import ExactModules

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

@main
struct Items {
  @MainActor static func main() throws {
    #if os(macOS)
      let board = NSPasteboard.withUniqueName()
      let other = NSPasteboard.withUniqueName()
      defer {
        board.releaseGlobally()
        other.releaseGlobally()
      }
    #else
      let board = UIPasteboard.withUniqueName()
      let other = UIPasteboard.withUniqueName()
      defer {
        UIPasteboard.remove(withName: board.name)
        UIPasteboard.remove(withName: other.name)
      }
    #endif
    let writer = ExactClipboardModule(context: ExactModuleContext())
    func call(_ id: UInt64 = 1, active: Bool = true) -> CallContext {
      CallContext(
        sessionId: id, generation: 1, owner: 1, requestId: 1, origin: .userGesture,
        userActivation: active, foreground: true)
    }
    let grants: Set<String> = ["clipboard.read"]
    let cards = ["One", "Two"].map {
      ClipboardItem(text: $0, type: "x-exact/card", data: "Private " + $0)
    }
    try writer.write(cards, for: call(), to: board)
    #if os(macOS)
      let reader = NSPasteboard(name: board.name)
      let texts = reader.readObjects(forClasses: [NSString.self]) as? [String]
      precondition(texts == cards.map(\.text))
      precondition(reader.pasteboardItems?.allSatisfy { $0.types == [.string] } == true)
    #else
      let reader = UIPasteboard(name: board.name, create: false)!
      precondition(reader.strings == cards.map(\.text))
      precondition(reader.items.allSatisfy { $0.count == 1 })
    #endif
    precondition(writer.items(for: call(), grants: grants, from: reader) == cards)
    precondition(writer.items(for: call(2), grants: grants, from: reader).isEmpty)
    precondition(writer.items(for: call(), grants: [], from: reader).isEmpty)
    precondition(writer.items(for: call(active: false), grants: grants, from: reader).isEmpty)
    precondition(writer.items(for: call(), grants: grants, from: other).isEmpty)
    for (kind, data) in [
      ("public.text", ""), ("x-exact/card", String(repeating: "é", count: 1 << 19)),
    ] {
      do {
        try writer.write([.init(text: "A", type: kind, data: data)], for: call(), to: board)
        fatalError("Accepted invalid copy")
      } catch ModuleCallError.custom(let code, _) {
        precondition(code == (data.isEmpty ? "INVALID_ITEMS" : "PAYLOAD_TOO_LARGE"))
      }
    }
    precondition(writer.items(for: call(), grants: grants, from: reader) == cards)
    #if os(macOS)
      board.clearContents()
      precondition(board.writeObjects(cards.map { $0.text as NSString }))
    #else
      board.strings = cards.map(\.text)
    #endif
    precondition(writer.items(for: call(), grants: grants, from: reader).isEmpty)
    try writer.write(cards, for: call(), to: board)
    writer.destroy()
    precondition(writer.items(for: call(), grants: grants, from: reader).isEmpty)
  }
}
