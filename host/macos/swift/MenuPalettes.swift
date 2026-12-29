import AppKit

/// Move a complete group together. A missing image leaves every labeled item in place.
func macMenuPalettes(_ scene: Snapshot, _ owner: UInt32, _ menu: NSMenu) {
  // Context menus can have section headers between the authored rows.
  let items = menu.items
  let ids = items.map { UInt32(exactly: $0.tag) }
  for group in scene.children(owner) where scene.role(group) == .group && !scene.displayNone(group)
  {
    guard let state: ExactSceneAuthored = scene.row(group, .authored),
      state.state & macHorizontalGroup != 0
    else { continue }
    let rows = scene.children(group).filter {
      !scene.displayNone($0) && scene.node($0)?.kind != SceneKind.text.rawValue
    }
    guard !rows.isEmpty,
      let start = ids.firstIndex(of: rows[0]), ids[start...].starts(with: rows, by: { $0 == $1 })
    else { continue }
    let choices = items[start..<(start + rows.count)]
    let title = scene.name(group)
    let parent = NSMenuItem(title: title, action: nil, keyEquivalent: "")
    let palette = NSMenu(title: title)
    palette.autoenablesItems = false
    if !macUsePalette(scene, rows, choices, palette) {
      guard let _: ExactSceneLabel = scene.row(group, .label), !title.isEmpty,
        rows.allSatisfy({
          scene.role($0) != .menuitemradio && scene.role($0) != .menuitemcheckbox
        }), choices.allSatisfy({ $0.submenu == nil })
      else { continue }
      parent.tag = Int(group)
      if start > 0, ids[start - 1] == group { menu.removeItem(items[start - 1]) }
    }
    parent.submenu = palette
    menu.insertItem(parent, at: menu.index(of: items[start]))
    for item in choices {
      menu.removeItem(item)
      palette.addItem(item)
    }
  }
}
