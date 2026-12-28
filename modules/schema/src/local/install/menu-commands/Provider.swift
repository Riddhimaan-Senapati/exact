import ExactAppModules
import ExactModules
import Foundation

final class MenuCommandsModule: ExactModule {
  private let menus = MenuReader()

  func menuCommands(
    context: CallContext, args: LocalMenuCommands_MenuCommandsArgs
  ) async throws -> [MenuCommand] {
    try await menus.list(target(context), bundle: args.bundle)
  }

  func invokeMenuCommand(
    context: CallContext, args: LocalMenuCommands_InvokeMenuCommandArgs
  ) async throws -> Bool {
    try await menus.invoke(target(context), choice: args.choice)
  }

  private func target(_ context: CallContext) -> MenuTarget? {
    guard context.foreground, context.userActivation else { return nil }
    return MacMenu.frontmost()
  }
}

struct MenuTarget: Equatable {
  let process: Int32
  let bundle: String
}

struct MenuRow {
  var children: [MacMenu.Element]
  var title: String?
  var enabled = true
  var key = ""
  var modifiers: Int64 = -1
  var glyph: Int64 = -1
  var virtualKey: Int64 = -1
}

let menuChanged = ModuleCallError.declaredRefusal(
  reason: "Check Accessibility access, focus the chosen app and list its commands again.")

// Keep the handles on one actor. A slow editor must not block the app's main thread.
private actor MenuReader {
  private struct Entry {
    let element: MacMenu.Element
    let command: MenuCommand
  }

  private var last: (MenuTarget, [Entry])?

  func list(_ target: MenuTarget?, bundle: String) throws -> [MenuCommand] {
    last = nil
    guard let target, target.bundle == bundle else { throw menuChanged }
    let entries = try scan(MacMenu(target))
    last = (target, entries)
    return entries.map(\.command)
  }

  func invoke(_ target: MenuTarget?, choice: String) throws -> Bool {
    let previous = last
    last = nil
    guard let (original, entries) = previous, original == target,
      let old = entries.first(where: { $0.command.choice == choice }), old.command.enabled
    else { throw menuChanged }
    let menu = try MacMenu(original)
    let matches = try scan(menu).filter { $0.command.path == old.command.path }
    guard matches.count == 1, let item = matches.first, item.command.enabled,
      menu.same(item.element, old.element),
      item.command.key == old.command.key, item.command.modifiers == old.command.modifiers,
      item.command.glyph == old.command.glyph, item.command.virtualKey == old.command.virtualKey
    else { throw menuChanged }
    try menu.press(item.element)
    return true
  }

  private func scan(_ menu: MacMenu) throws -> [Entry] {
    var entries = [Entry]()
    var remaining = 512
    var paths = Set<[String]>()
    func visit(_ element: MacMenu.Element, depth: Int, path: [String], enabled: Bool) throws {
      guard remaining > 0, depth <= 8 else { throw menuChanged }
      remaining -= 1
      let row = try menu.read(element, limit: remaining)
      let current = row.title.map { path + [$0] } ?? path
      let available = enabled && row.enabled
      if row.children.isEmpty, row.title != nil {
        guard paths.insert(current).inserted else { throw menuChanged }
        let command = MenuCommand(
          choice: UUID().uuidString, path: current, enabled: available, key: row.key,
          modifiers: row.modifiers, glyph: row.glyph, virtualKey: row.virtualKey)
        entries.append(Entry(element: element, command: command))
      }
      for child in row.children {
        try visit(child, depth: depth + 1, path: current, enabled: available)
      }
    }
    try visit(menu.root, depth: 0, path: [], enabled: true)
    try menu.verify()
    return entries
  }
}
