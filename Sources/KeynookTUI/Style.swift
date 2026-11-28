/// Text attributes by role. The colours are the terminal's own palette entries, so the screen
/// follows the person's theme instead of imposing one.
public struct Style: OptionSet, Sendable, Hashable {
  public let rawValue: UInt8
  public init(rawValue: UInt8) { self.rawValue = rawValue }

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

  func codes(colors: Bool) -> [String] {
    var codes: [String] = []
    if contains(.strong) { codes.append("1") }
    if contains(.quiet) { codes.append("2") }
    if contains(.field) { codes.append("4") }
    if contains(.focused) { codes.append("7") }
    guard colors else { return codes }
    if contains(.accent) { codes.append("36") }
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

  func ansi(colors: Bool) -> String {
    spans.map { span in
      let codes = span.style.codes(colors: colors)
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
