// A WidgetKit timeline request can run without a window or an app session (LLP 1126.001 WP16).
import Foundation

func refreshWidget(_ kind: String, at date: Date) -> String? {
  let bundle = Bundle.main
  guard let source = bundle.url(forResource: kind, withExtension: "refresh"),
    let code = bundle.url(forResource: kind, withExtension: "ibc"),
    let plan = try? Data(contentsOf: source), let ibc = try? Data(contentsOf: code)
  else { return nil }
  var output = [UInt8](repeating: 0, count: 256 * 1024)
  let capacity = output.count
  let count = plan.withUnsafeBytes { plan in
    ibc.withUnsafeBytes { ibc in
      exact_widget_refresh(
        plan.bindMemory(to: UInt8.self).baseAddress, plan.count,
        ibc.bindMemory(to: UInt8.self).baseAddress, ibc.count, date.timeIntervalSince1970 * 1000,
        &output, capacity)
    }
  }
  guard count >= 0 else {
    NSLog("Could not refresh widget %@. Check the timeline returned by app.ts.", kind)
    return nil
  }
  return String(decoding: output.prefix(count), as: UTF8.self)
}
