import Foundation

/// The ways `keynook env` writes keys out.
public enum EnvFormat: String, CaseIterable, Sendable {
  /// `export NAME='value'` lines for zsh, bash and other POSIX shells.
  case sh
  /// `NAME='value'` lines for a .env file.
  case dotenv
  /// One JSON object from name to value.
  case json

  public func render(_ entries: [(name: KeyName, value: SecretValue)]) -> String {
    switch self {
    case .sh:
      return entries.map { "export \($0.name)=\(shellQuoted($0.value.exposed))\n" }.joined()
    case .dotenv:
      return entries.map { "\($0.name)=\(Self.dotenvQuoted($0.value.exposed))\n" }.joined()
    case .json:
      let object = Dictionary(entries.map { ($0.name.rawValue, $0.value.exposed) }) { first, _ in
        first
      }
      // A dictionary of strings always serializes.
      let data =
        (try? JSONSerialization.data(
          withJSONObject: object, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]))
        ?? Data("{}".utf8)
      return String(decoding: data, as: UTF8.self) + "\n"
    }
  }

  /// Single quotes when the value has none, since dotenv readers keep single-quoted text
  /// literal; otherwise double quotes, escaping backslashes, double quotes, dollar signs and
  /// backticks, so a shell that sources the file (`set -a; . ./.env`) runs nothing in it.
  static func dotenvQuoted(_ value: String) -> String {
    guard value.contains("'") else { return "'\(value)'" }
    let escaped = value.replacingOccurrences(of: "\\", with: "\\\\")
      .replacingOccurrences(of: "\"", with: "\\\"")
      .replacingOccurrences(of: "$", with: "\\$")
      .replacingOccurrences(of: "`", with: "\\`")
    return "\"\(escaped)\""
  }
}
