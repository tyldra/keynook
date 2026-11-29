import KeynookCore

/// Text attributes by role. The colours are the terminal's own palette entries, so the screen
/// follows the person's theme instead of imposing one.
public struct Style: OptionSet, Sendable, Hashable {
  public let rawValue: UInt32
  public init(rawValue: UInt32) { self.rawValue = rawValue }

  /// Names and the thing in focus.
  public static let strong = Style(rawValue: 1 << 0)
  /// Secondary text: headers, hints, explanations.
  public static let quiet = Style(rawValue: 1 << 1)
  /// The one accent: the selection, carets and the chosen option.
  public static let accent = Style(rawValue: 1 << 2)
  public static let good = Style(rawValue: 1 << 3)
  public static let warn = Style(rawValue: 1 << 4)
  public static let bad = Style(rawValue: 1 << 5)
  /// An editable text box: underlined, so it reads as a field without colour.
  public static let field = Style(rawValue: 1 << 6)
  /// The focused button: shown in reverse, which needs no colour either.
  public static let focused = Style(rawValue: 1 << 7)
  /// The selected row: a soft surface mixed from the terminal's colours, or a reverse bar in
  /// the accent when the terminal didn't say what its colours are.
  public static let selected = Style(rawValue: 1 << 8)
  /// Borders and rules: a hairline, quieter than any text.
  public static let line = Style(rawValue: 1 << 9)
  /// What sits behind an open dialog.
  public static let faint = Style(rawValue: 1 << 10)
  /// Under the pointer: a soft surface, or an underline where there's no room for one.
  public static let hovered = Style(rawValue: 1 << 11)
  /// Drawn in one accent colour whatever the chosen one is, for the colour choices themselves.
  public static let swatchTerminal = Style(rawValue: 1 << 12)
  public static let swatchBlue = Style(rawValue: 1 << 13)
  public static let swatchViolet = Style(rawValue: 1 << 14)
  public static let swatchPink = Style(rawValue: 1 << 15)
  /// A dialog's surface: a step lighter than the screen, or the screen itself without colours.
  public static let raised = Style(rawValue: 1 << 16)
  /// A text field: a flat tinted line, or underlined without colours.
  public static let input = Style(rawValue: 1 << 17)
  /// The screen behind a dialog: darker, with its text faded.
  public static let scrim = Style(rawValue: 1 << 18)
  /// The shadow a dialog casts on the screen behind it.
  public static let shadow = Style(rawValue: 1 << 19)
  /// A small tinted block, like a profile or a choice: tinted with the accent, warn or bad
  /// when it has one of them.
  public static let chip = Style(rawValue: 1 << 20)
  /// The header while prod is on: tinted with the bad colour from end to end.
  public static let prodBar = Style(rawValue: 1 << 21)

  static func swatch(_ accent: Accent) -> Style {
    switch accent {
    case .terminal: .swatchTerminal
    case .blue: .swatchBlue
    case .violet: .swatchViolet
    case .pink: .swatchPink
    }
  }

  func codes(_ palette: Palette) -> [String] {
    let tones = palette.tones
    var codes: [String] = []
    // Under the pointer: a surface where it shows; on a bar or a button that already has one,
    // or without colours, an underline.
    if contains(.hovered), tones == nil || contains(.selected) || contains(.focused) {
      codes.append("4")
    }
    if contains(.strong) { codes.append("1") }
    if contains(.quiet) { codes.append(tones?.quiet ?? "2") }
    if contains(.line) { codes.append(tones?.line ?? "2") }
    if contains(.faint) { codes.append(tones?.faint ?? "2") }
    if contains(.field) { codes.append("4") }
    if contains(.focused) { codes.append("7") }
    if contains(.selected), tones == nil {
      // The bar is the whole row in reverse, in the accent where there is colour.
      codes.append("7")
      if palette.colors { codes.append(palette.code(for: palette.accent)) }
      return codes
    }
    if let tones {
      // One background, the most specific role winning.
      var background: String?
      if contains(.raised) { background = tones.raised }
      if contains(.prodBar) { background = tones.dangerSoft }
      if contains(.scrim) { background = tones.scrim }
      if contains(.input) { background = tones.input }
      if contains(.chip) {
        background =
          contains(.accent)
          ? tones.accentSoft
          : contains(.warn) ? tones.warnSoft : contains(.bad) ? tones.dangerSoft : tones.input
      }
      if contains(.selected) { background = tones.surface }
      if contains(.hovered), !contains(.selected), !contains(.focused) {
        background = tones.hover
      }
      if contains(.shadow) { background = tones.shadow }
      if let background { codes.append(background) }
    } else if contains(.input) {
      codes.append("4")
    }
    guard palette.colors else { return codes }
    if contains(.accent) { codes.append(palette.code(for: palette.accent)) }
    for accent in Accent.allCases where contains(.swatch(accent)) {
      codes.append(palette.code(for: accent))
    }
    if contains(.good) { codes.append("32") }
    if contains(.warn) { codes.append("33") }
    if contains(.bad) { codes.append("31") }
    return codes
  }
}

/// A run of text in one style.
public struct Span: Equatable, Sendable {
  public var text: String
  public var style: Style
}

/// One screen row, built from styled spans. Widths count characters, which matches the
/// terminal for the text Keynook shows: key names are ASCII and the symbols are one cell wide.
public struct Line: Equatable, Sendable {
  public var spans: [Span] = []

  public init() {}

  public init(_ text: String, _ style: Style = []) {
    add(text, style)
  }

  public init(spans: [Span]) {
    self.spans = spans
  }

  public mutating func add(_ text: String, _ style: Style = []) {
    guard !text.isEmpty else { return }
    spans.append(Span(text: text, style: style))
  }

  /// Pads with spaces to `column`.
  mutating func pad(to column: Int) {
    if width < column { add(String(repeating: " ", count: column - width)) }
  }

  public var width: Int { spans.reduce(0) { $0 + $1.text.count } }

  /// The text without styles, for tests.
  public var plain: String { spans.map(\.text).joined() }

  /// The line cut to `limit` cells, ending in "…" when something was cut.
  func truncated(to limit: Int) -> Line {
    guard width > limit else { return self }
    guard limit > 0 else { return Line() }
    var result = Line()
    var room = limit - 1
    for span in spans {
      if room <= 0 { break }
      let piece = String(span.text.prefix(room))
      result.add(piece, span.style)
      room -= piece.count
    }
    result.add("…", spans.last?.style ?? [])
    return result
  }

  func ansi(_ palette: Palette) -> String {
    spans.map { span in
      let codes = span.style.codes(palette)
      guard !codes.isEmpty else { return span.text }
      return "\u{1B}[\(codes.joined(separator: ";"))m\(span.text)\u{1B}[0m"
    }.joined()
  }
}

/// Fits text into `width` cells, cutting it with "…".
func fit(_ text: String, _ width: Int) -> String {
  guard text.count > width else { return text }
  guard width > 1 else { return String(text.prefix(width)) }
  return String(text.prefix(width - 1)) + "…"
}

/// Splits text into lines of at most `width` cells at spaces.
func wrap(_ text: String, _ width: Int) -> [String] {
  guard width > 8 else { return [text] }
  var lines: [String] = []
  var current = ""
  for word in text.split(separator: " ") {
    if current.isEmpty {
      current = String(word)
    } else if current.count + 1 + word.count <= width {
      current += " " + word
    } else {
      lines.append(current)
      current = String(word)
    }
  }
  if !current.isEmpty { lines.append(current) }
  return lines.isEmpty ? [""] : lines
}
