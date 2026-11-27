/// A key's value. It prints as `<secret>` everywhere, so it can't reach a log or an error
/// message by accident; code that needs the text reads `exposed` on purpose.
public struct SecretValue: Sendable, Equatable, CustomStringConvertible,
  CustomDebugStringConvertible, CustomReflectable
{
  /// Values above this size are almost certainly a paste mistake, and launchd keeps every
  /// published value in memory for each app.
  public static let maximumBytes = 16_384

  public let exposed: String

  public init(_ value: String) throws(SecretValueError) {
    guard !value.isEmpty else { throw .empty }
    guard value.utf8.count <= Self.maximumBytes else { throw .tooLong(bytes: value.utf8.count) }
    guard !value.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
    else { throw .controlCharacter }
    exposed = value
  }

  public var description: String { "<secret>" }
  public var debugDescription: String { "<secret>" }
  public var customMirror: Mirror { Mirror(self, children: [:]) }

  /// What a person can see to recognise the value without revealing it: its length, plus the
  /// last four characters when the value is long enough that they give little away.
  public var hint: String {
    let count = exposed.count
    let length = count == 1 ? "1 character" : "\(count) characters"
    guard count >= 16 else { return length }
    return "…\(exposed.suffix(4)), \(length)"
  }
}

public enum SecretValueError: Error, Equatable, CustomStringConvertible {
  case empty
  case controlCharacter
  case tooLong(bytes: Int)

  public var description: String {
    switch self {
    case .empty:
      "The value is empty."
    case .controlCharacter:
      "The value has a line break or another control character, which an environment variable can't carry."
    case .tooLong(let bytes):
      "The value is \(bytes) bytes; Keynook stores up to \(SecretValue.maximumBytes)."
    }
  }
}
