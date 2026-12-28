// The buttons of a Live Activity, over what it draws (LLP 1126.001 WP13).
import AppIntents
import SwiftUI

/// iOS performs the intent in the app, never here.
func pressActivity(_ kind: String, _ arguments: [String]) async {}

func activityButtons(_ items: [WidgetItem], _ kind: String, _ activity: String) -> some View {
  ForEach(items.filter { $0.press != nil }) { item in
    let press = item.press ?? WidgetPress(name: "", value: "")
    Button(
      intent: ExactActivityPress(
        kind: kind, activity: activity, name: press.name, value: press.value)
    ) { Color.clear.contentShape(Rectangle()) }
    .buttonStyle(.plain)
    .accessibilityLabel(Text(verbatim: item.name))
    .accessibilityHidden(item.hidden)
    .frame(width: item.frame.width, height: item.frame.height)
    .offset(x: item.frame.minX, y: item.frame.minY)
  }
}
