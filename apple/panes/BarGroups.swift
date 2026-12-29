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

private final class GroupMenuButton: ProjectedBarButton {
  var members: [UIBarButtonItem] = []
  override func represents(_ item: UIBarButtonItem) -> Bool { members.contains(item) }
}

@MainActor func barGroups(
  _ scene: Snapshot, _ items: [UIBarButtonItem]
) -> [UIBarButtonItemGroup] {
  func owner(_ item: UIBarButtonItem) -> UInt32? {
    (item as? ProjectedBarButton)?.toolbarGroup
  }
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
    let buttons = Array(run)
    let menu = UIMenu(title: group.title, children: overflowCommands(buttons))
    let button = GroupMenuButton()
    button.members = buttons
    button.isEnabled = buttons.contains(where: \.isEnabled)
    button.title = group.title
    button.accessibilityLabel = group.title
    button.menu = menu
    let native = UIBarButtonItemGroup(
      barButtonItems: group.compact ? [button] : buttons,
      representativeItem: group.compact ? nil : button)
    native.menuRepresentation = menu
    groups.append(native)
  }
  return groups
}

// A module can set the item arrays, which clears UIKit's groups on that side.
@MainActor func preserveBarGroups(_ bar: UINavigationItem) -> (() -> Void)? {
  let left = bar.leadingItemGroups
  let right = bar.trailingItemGroups
  guard (left + right).contains(where: { $0.barButtonItems.first is ProjectedBarButton }) else {
    return nil
  }
  return {
    @MainActor func restored(_ groups: [UIBarButtonItemGroup], _ modules: [UIBarButtonItem])
      -> [UIBarButtonItemGroup]
    {
      groups.filter { $0.barButtonItems.first is ProjectedBarButton }
        + modules.filter { !($0 is ProjectedBarButton) }.map {
          UIBarButtonItemGroup(barButtonItems: [$0], representativeItem: nil)
        }
    }
    if bar.leadingItemGroups.isEmpty {
      bar.leadingItemGroups = restored(left, bar.leftBarButtonItems ?? [])
    }
    if bar.trailingItemGroups.isEmpty {
      bar.trailingItemGroups = restored(right, Array((bar.rightBarButtonItems ?? []).reversed()))
    }
  }
}
