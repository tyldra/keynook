/// Reads `NAME=value` assignments from a .env file or a shell startup file, without running
/// a shell.
///
/// A line is read the way a POSIX shell would set the variable, as far as that is possible
/// without running anything: an optional `export`, single quotes kept literally, double
/// quotes with `\\`, `\"`, `\$` and `` \` `` escapes, and unquoted values up to a ` #` comment.
/// A value that needs the shell to work out, such as `$HOME` or a command substitution, is
/// reported rather than guessed.
///
/// Findings name lines and keys, never the text of a value.
public enum Dotenv {
  /// One line that sets, or tries to set, a variable.
  public struct Line: Sendable, Equatable {
    public enum Content: Sendable, Equatable {
      /// A literal value.
      case value(String)
      /// Not a value Keynook can read; the reason never quotes the value.
      case unreadable(String)
    }

    public let number: Int
    /// The variable name as written, when the line has one.
    public let name: String?
    public let content: Content
  }

  public static func parse(_ text: String) -> [Line] {
    var lines: [Line] = []
    // A Windows line ending, "\r\n", is one Character in Swift.
    let rawLines = text.split(
      omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
    for (index, raw) in rawLines.enumerated() {
      var line = raw.drop(while: isBlank)
      if line.isEmpty || line.hasPrefix("#") { continue }
      if line.hasPrefix("export"), let next = line.dropFirst(6).first, isBlank(next) {
        line = line.dropFirst(6).drop(while: isBlank)
      }
      let number = index + 1
      guard let equals = line.firstIndex(of: "="), isName(line[..<equals]) else {
        lines.append(Line(number: number, name: nil, content: .unreadable("not a NAME=value line")))
        continue
      }
      let name = String(line[..<equals])
      let content = value(of: line[line.index(after: equals)...])
      lines.append(Line(number: number, name: name, content: content))
    }
    return lines
  }

  private static func value(of text: Substring) -> Line.Content {
    var rest = text
    var value = ""
    guard let first = rest.first, !isBlank(first) else {
      return .unreadable("has no value")
    }
    // A value can join several quoted and unquoted parts, as in a shell: A='x'"y"z.
    while let character = rest.first, !isBlank(character) {
      switch character {
      case "'":
        rest = rest.dropFirst()
        guard let close = rest.firstIndex(of: "'") else {
          return .unreadable("a quote isn't closed on this line")
        }
        value += rest[..<close]
        rest = rest[rest.index(after: close)...]
      case "\"":
        rest = rest.dropFirst()
        var closed = false
        while let next = rest.first {
          rest = rest.dropFirst()
          if next == "\"" {
            closed = true
            break
          }
          if next == "$" || next == "`" { return .unreadable(expansion) }
          if next == "\\", let escaped = rest.first, "\\\"$`".contains(escaped) {
            value.append(escaped)
            rest = rest.dropFirst()
          } else {
            value.append(next)
          }
        }
        guard closed else { return .unreadable("a quote isn't closed on this line") }
      case "$", "`":
        return .unreadable(expansion)
      case "\\":
        rest = rest.dropFirst()
        guard let escaped = rest.first else { return .unreadable("ends with a backslash") }
        value.append(escaped)
        rest = rest.dropFirst()
      case ";", "&", "|", "(", ")", "<", ">":
        return .unreadable("is part of a shell command")
      default:
        value.append(character)
        rest = rest.dropFirst()
      }
    }
    let trailing = rest.drop(while: isBlank)
    guard trailing.isEmpty || trailing.hasPrefix("#") else {
      return .unreadable("has more than one word after the =; quote the value")
    }
    guard !value.isEmpty else { return .unreadable("has no value") }
    return .value(value)
  }

  private static let expansion = "takes its value from the shell ($ or a backtick)"

  private static func isBlank(_ character: Character) -> Bool {
    character == " " || character == "\t"
  }

  private static func isName(_ text: Substring) -> Bool {
    guard let first = text.unicodeScalars.first, !("0"..."9").contains(first) else { return false }
    return text.unicodeScalars.allSatisfy {
      ("A"..."Z").contains($0) || ("a"..."z").contains($0) || ("0"..."9").contains($0) || $0 == "_"
    }
  }
}
