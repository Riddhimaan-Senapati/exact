import UIKit

@MainActor func namedBarGroup(_ scene: Snapshot, _ id: UInt32?) -> BarGroup? {
  guard let id, let row: ExactSceneAuthored = scene.row(id, .authored),
    row.state & SceneState.horizontalGroup != 0,
    let _: ExactSceneLabel = scene.row(id, .label)
  else { return nil }
  let title = scene.name(id)
  guard !title.allSatisfy(\.isWhitespace) else { return nil }
  return BarGroup(title: title, compact: row.state & SceneState.compactGroup != 0)
}

@MainActor func installBarGroups(
  _ scene: Snapshot, _ items: [UIBarButtonItem]?, _ bar: UINavigationItem, leading: Bool
) {
  func owner(_ item: UIBarButtonItem) -> UInt32? {
    (item as? ProjectedBarButton)?.toolbarGroup
  }
  guard let items, items.contains(where: { namedBarGroup(scene, owner($0)) != nil }) else { return }
  // UIKit orders the trailing buttons from the outside edge. Menus follow the authored order.
  var rest = items[...]
  var groups: [UIBarButtonItemGroup] = []
  while let first = rest.first {
    guard let id = owner(first), let group = namedBarGroup(scene, id) else {
      groups.append(UIBarButtonItemGroup(barButtonItems: [first], representativeItem: nil))
      rest = rest.dropFirst()
      continue
    }
    let run = rest.prefix { owner($0) == id }
    rest = rest.dropFirst(run.count)
    let buttons = leading ? Array(run) : Array(run.reversed())
    let menu = UIMenu(title: group.title, children: overflowCommands(buttons))
    let button = ProjectedBarButton()
    button.title = group.title
    button.accessibilityLabel = group.title
    button.menu = menu
    let native = UIBarButtonItemGroup(
      barButtonItems: group.compact ? [button] : buttons,
      representativeItem: group.compact ? nil : button)
    native.menuRepresentation = menu
    groups.append(native)
  }
  if leading { bar.leadingItemGroups = groups } else { bar.trailingItemGroups = groups }
}
