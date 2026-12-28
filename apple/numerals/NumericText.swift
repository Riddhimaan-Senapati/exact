import SwiftUI

// The native label owns layout and speech. SwiftUI sees successive strings
// at the same identity and matches their digits, including leading zeroes.
struct NumericText: View {
  let text: String
  let font: Font
  let ink: Color
  let alignment: Alignment
  let countdown: Bool
  let previous: String?
  var reduceMotion: Bool

  var baseline: CGFloat? = nil

  var rolls: Bool { !reduceMotion && previous != nil && previous != text }
  var transition: ContentTransition {
    if !countdown, let number = Double(text), number.isFinite {
      if #available(iOS 17, macOS 14, *) { return .numericText(value: number) }
      return .numericText(countsDown: number < (previous.flatMap(Double.init) ?? number))
    }
    return .numericText(countsDown: countdown)
  }

  var body: some View {
    Text(verbatim: text)
      .font(font)
      .foregroundStyle(ink)
      .lineLimit(1)
      .contentTransition(transition)
      .animation(rolls ? .default : nil, value: text)
      .alignmentGuide(.top) { line in
        baseline.map { line[.firstTextBaseline] - $0 } ?? line[.top]
      }
      .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: alignment)
      .accessibilityHidden(true)
  }
}
