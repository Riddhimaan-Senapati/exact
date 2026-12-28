@MainActor class ExactModule {}
struct CallContext {
  var foreground = true
  var userActivation = true
}
struct LocalMenuCommands_MenuCommandsArgs { let bundle: String }
struct LocalMenuCommands_InvokeMenuCommandArgs { let choice: String }
struct MenuCommand: Sendable {
  let choice: String
  let path: [String]
  let enabled: Bool
  let key: String
  let modifiers, glyph, virtualKey: Int64
}
enum ModuleCallError: Error { case declaredRefusal(reason: String) }

// The driver changes the menu only between calls to the provider.
private final class Editor: @unchecked Sendable {
  var target = MenuTarget(process: 1, bundle: "editor")
  var rows = [
    MenuRow(children: [1]), MenuRow(children: [2], title: "File"), MenuRow(children: [3, 4]),
    MenuRow(children: [], title: "Export as PDF"), MenuRow(children: [], title: "Save", key: "S"),
  ]
  var pressed = [Int]()
  var fail = false
}

private let fixture = TaskLocal<Editor?>(wrappedValue: nil)
struct MacMenu {
  typealias Element = Int
  let root = 0
  private let editor = fixture.get()!
  init(_ target: MenuTarget) throws { precondition(target == editor.target) }
  static func frontmost() -> MenuTarget? { fixture.get()!.target }
  func verify() throws { if editor.fail { throw menuChanged } }
  func read(_ element: Int, limit: Int) throws -> MenuRow { editor.rows[element] }
  func same(_ a: Int, _ b: Int) -> Bool { a == b }
  func press(_ element: Int) throws { editor.pressed.append(element) }
}

@main struct Main {
  @MainActor static func main() async throws {
    let editor = Editor()
    try await fixture.withValue(editor) {
      let module = MenuCommandsModule()
      @MainActor func list() async throws -> String {
        let rows = try await module.menuCommands(context: .init(), args: .init(bundle: "editor"))
        precondition(rows[0].path == ["File", "Export as PDF"] && rows[0].key.isEmpty)
        precondition(rows[1].path == ["File", "Save"] && rows[1].key == "S")
        return rows[0].choice
      }
      @MainActor func attempt(_ id: String, _ context: CallContext = .init()) async throws {
        _ = try await module.invokeMenuCommand(context: context, args: .init(choice: id))
      }
      @MainActor func refused(_ action: @MainActor () async throws -> Void) async {
        do {
          try await action()
          fatalError("accepted a stale or incomplete choice")
        } catch { precondition(editor.pressed == [3]) }
      }
      let id = try await list()
      try await attempt(id)
      precondition(editor.pressed == [3])
      await refused { try await attempt(id) }
      await refused {
        _ = try await module.menuCommands(context: .init(), args: .init(bundle: "elsewhere"))
      }
      await refused {
        _ = try await module.menuCommands(
          context: .init(userActivation: false), args: .init(bundle: "editor"))
      }
      let original = editor.rows
      for change in 0..<14 {
        let choice = try await list()
        var context = CallContext()
        switch change {
        case 0: context.userActivation = false
        case 1: context.foreground = false
        case 2: editor.target = MenuTarget(process: 2, bundle: "editor")
        case 3: editor.rows[3].enabled = false
        case 4: editor.rows[1].enabled = false
        case 5: editor.rows[4].title = editor.rows[3].title
        case 6: editor.rows[1].title = "Edit"
        case 7: editor.rows.swapAt(3, 4)
        case 8: editor.fail = true
        case 9: editor.rows[3].key = "P"
        case 10: editor.rows[3].modifiers = 1
        case 11: editor.rows[3].glyph = 20
        case 12: editor.rows[3].virtualKey = 19
        default: _ = try await list()
        }
        await refused { try await attempt(choice, context) }
        editor.target = MenuTarget(process: 1, bundle: "editor")
        editor.rows = original
        editor.fail = false
        await refused { try await attempt(choice) }
      }
      editor.rows[3].enabled = false
      let disabled = try await list()
      editor.rows = original
      await refused { try await attempt(disabled) }
      editor.rows[0].children = [0]
      await refused { _ = try await list() }
      editor.rows = original
      editor.rows[0].children += Array(repeating: 5, count: 507)
      editor.rows.append(MenuRow(children: []))
      _ = try await list()
      editor.rows[0].children.append(5)
      await refused { _ = try await list() }
    }
    print(
      "Confirmed one press. Rejected repeats, changed targets, incomplete menus and missing activation."
    )
  }
}
