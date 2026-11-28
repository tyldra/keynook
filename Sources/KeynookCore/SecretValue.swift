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
  public var hint: String { ValueHint(self).text }
}

/// What may be shown of a value: its length and, for a long value, its last four characters.
/// Lists and the screen hold this instead of the value, so they don't keep every key in memory.
public struct ValueHint: Sendable, Equatable {
  public let length: Int
  /// The last four characters, only for values of 16 characters or more.
  public let ending: String?

  public init(_ value: SecretValue) {
    length = value.exposed.count
    ending = length >= 16 ? String(value.exposed.suffix(4)) : nil
  }

  /// "…1234, 25 characters", or "8 characters" for a short value.
  public var text: String {
    let count = length == 1 ? "1 character" : "\(length) characters"
    guard let ending else { return count }
    return "…\(ending), \(count)"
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
