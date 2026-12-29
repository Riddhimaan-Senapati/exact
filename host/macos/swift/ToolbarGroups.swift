import AppKit

@MainActor func groupedCommands(
  _ items: [MacToolbarHost.ItemSpec], _ scene: Snapshot
) -> [MacToolbarHost.ItemSpec] {
  var result: [MacToolbarHost.ItemSpec] = []
  var rest = items[...]
  while let first = rest.first {
    guard let id = UInt32(exactly: scene.parent(first.nodeId)), scene.role(id) == .group,
      let row: ExactSceneAuthored = scene.row(id, .authored),
      row.state & macToolbarRow != 0, let _: ExactSceneLabel = scene.row(id, .label),
      !scene.name(id).allSatisfy(\.isWhitespace)
    else {
      result.append(first)
      rest = rest.dropFirst()
      continue
    }
    let members = rest.prefix {
      scene.parent($0.nodeId) == Int64(id) && $0.leading == first.leading
    }
    rest = rest.dropFirst(members.count)
    result.append(
      MacToolbarHost.ItemSpec(
        identifier: "exact.group.\(id)", title: scene.name(id), toolTip: nil, symbolName: nil,
        nodeId: id, enabled: members.contains(where: \.enabled), leading: first.leading,
        flags: row.state & macCompactGroup, members: Array(members)))
  }
  return result
}

extension MacToolbarHost {
  @objc fileprivate func chooseCommand(_ sender: NSToolbarItemGroup) {
    let index = sender.selectedIndex
    guard sender.subitems.indices.contains(index), sender.subitems[index].isEnabled,
      let host = accepting(sender)
    else { return }
    _ = host.performAccessiblePress(UInt32(sender.subitems[index].tag))
  }

  @objc fileprivate func chooseMenuCommand(_ sender: NSMenuItem) {
    guard
      let group = toolbar.items.first(where: { $0.menuFormRepresentation?.submenu === sender.menu })
        as? NSToolbarItemGroup, sender.isEnabled
    else { return }
    group.selectedIndex = sender.tag
    chooseCommand(group)
  }
}

@MainActor func macCommandGroup(_ host: MacToolbarHost, _ spec: MacToolbarHost.ItemSpec)
  -> NSToolbarItemGroup?
{
  guard let members = spec.members else { return nil }
  let titles = members.map(\.title)
  let group = NSToolbarItemGroup(
    itemIdentifier: .init(spec.identifier), titles: titles, selectionMode: .momentary,
    labels: titles, target: host, action: #selector(MacToolbarHost.chooseCommand))
  group.label = spec.title
  group.title = spec.title
  group.toolTip = spec.title
  group.isNavigational = spec.leading
  group.controlRepresentation = spec.flags == 0 ? .automatic : .collapsed
  let menu = NSMenu(title: spec.title)
  menu.autoenablesItems = false
  for (index, member) in members.enumerated() {
    let item = group.subitems[index]
    item.tag = Int(member.nodeId)
    item.autovalidates = false
    item.isEnabled = member.enabled
    let entry = menu.addItem(
      withTitle: member.title, action: #selector(MacToolbarHost.chooseMenuCommand),
      keyEquivalent: "")
    entry.target = host
    entry.tag = index
    entry.isEnabled = member.enabled
  }
  let parent = NSMenuItem(title: spec.title, action: nil, keyEquivalent: "")
  parent.submenu = menu
  group.menuFormRepresentation = parent
  return group
}
