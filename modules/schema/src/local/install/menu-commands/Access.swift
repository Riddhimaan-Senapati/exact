import AppKit
import ApplicationServices
import Carbon
import ExactModules

struct MacMenu {
  typealias Element = AXUIElement
  let root: Element
  private let app: Element
  private let pid: pid_t

  @MainActor static func frontmost() -> MenuTarget? {
    guard let app = NSWorkspace.shared.frontmostApplication,
      let bundle = app.bundleIdentifier, app.processIdentifier != getpid()
    else { return nil }
    return MenuTarget(process: app.processIdentifier, bundle: bundle)
  }

  init(_ target: MenuTarget) throws {
    pid = target.process
    app = AXUIElementCreateApplication(pid)
    guard Self.permitted, try Self.value(app, kAXFrontmostAttribute) as? Bool == true,
      let bar = try Self.value(app, kAXMenuBarAttribute),
      CFGetTypeID(bar) == AXUIElementGetTypeID()
    else { throw menuChanged }
    root = bar as! AXUIElement
  }

  private static var permitted: Bool {
    !Task.isCancelled && AXIsProcessTrusted() && !IsSecureEventInputEnabled()
  }

  func verify() throws {
    guard Self.permitted, try Self.value(app, kAXFrontmostAttribute) as? Bool == true else {
      throw menuChanged
    }
  }

  private static func value(_ element: Element, _ name: String) throws -> CFTypeRef? {
    var value: CFTypeRef?
    switch AXUIElementCopyAttributeValue(element, name as CFString, &value) {
    case .success: return value
    case .noValue, .attributeUnsupported: return nil
    default: throw menuChanged
    }
  }

  func read(_ node: Element, limit: Int) throws -> MenuRow {
    var owner: pid_t = 0
    guard !Task.isCancelled, AXUIElementGetPid(node, &owner) == .success, owner == pid,
      let role = try Self.value(node, kAXRoleAttribute) as? String
    else { throw menuChanged }
    let container = role == kAXMenuBarRole || role == kAXMenuRole
    guard container || role == kAXMenuBarItemRole || role == kAXMenuItemRole else {
      throw menuChanged
    }
    var count = 0
    switch AXUIElementGetAttributeValueCount(node, kAXChildrenAttribute as CFString, &count) {
    case .success: break
    case .noValue, .attributeUnsupported: guard role == kAXMenuItemRole else { throw menuChanged }
    default: throw menuChanged
    }
    var children = [Element]()
    if count > 0 {
      var values: CFArray?
      guard count <= limit,
        AXUIElementCopyAttributeValues(node, kAXChildrenAttribute as CFString, 0, count, &values)
          == .success, let array = values as? [AnyObject], array.count == count,
        array.allSatisfy({ CFGetTypeID($0) == AXUIElementGetTypeID() })
      else { throw menuChanged }
      children = array.map { $0 as! AXUIElement }
    }
    var row = MenuRow(children: children)
    if container { return row }
    guard let enabled = try Self.value(node, kAXEnabledAttribute) as? Bool else {
      throw menuChanged
    }
    guard let title = try Self.value(node, kAXTitleAttribute) as? String, !title.isEmpty else {
      // A separator is an unnamed, disabled leaf.
      guard !enabled, children.isEmpty, role == kAXMenuItemRole else { throw menuChanged }
      return row
    }
    guard title.utf16.count <= 512 else { throw menuChanged }
    row.title = title
    row.enabled = enabled
    if children.isEmpty {
      guard role == kAXMenuItemRole else { throw menuChanged }
      row.key = try Self.value(node, kAXMenuItemCmdCharAttribute) as? String ?? ""
      row.modifiers = try Self.value(node, kAXMenuItemCmdModifiersAttribute) as? Int64 ?? -1
      row.glyph = try Self.value(node, kAXMenuItemCmdGlyphAttribute) as? Int64 ?? -1
      row.virtualKey = try Self.value(node, kAXMenuItemCmdVirtualKeyAttribute) as? Int64 ?? -1
    }
    return row
  }

  func same(_ a: Element, _ b: Element) -> Bool { CFEqual(a, b) }

  func press(_ element: Element) throws {
    try verify()
    guard try Self.value(element, kAXEnabledAttribute) as? Bool == true, Self.permitted,
      AXUIElementPerformAction(element, kAXPressAction as CFString) == .success
    else { throw menuChanged }
  }
}
