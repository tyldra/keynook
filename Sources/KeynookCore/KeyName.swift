/// The name of an environment variable Keynook manages, such as `GITHUB_TOKEN`.
///
/// A name uses uppercase letters, digits and underscores, doesn't start with a digit, and isn't
/// one of the variables the system and shells depend on.
public struct KeyName: Hashable, Comparable, Sendable, CustomStringConvertible {
  public let rawValue: String

  public init(_ raw: String) throws(KeyNameError) {
    guard let first = raw.unicodeScalars.first else { throw .empty }
    guard raw.unicodeScalars.allSatisfy(Self.isAllowed) else {
      throw .invalidCharacters(raw, suggestion: Self.suggestion(for: raw))
    }
    guard !Self.isDigit(first) else { throw .startsWithDigit(raw) }
    guard !Self.isReserved(raw) else { throw .reserved(raw) }
    rawValue = raw
  }

  public var description: String { rawValue }

  public static func < (lhs: KeyName, rhs: KeyName) -> Bool { lhs.rawValue < rhs.rawValue }

  /// Variables that the system, the dynamic loader or a shell sets or reads. Publishing one of these
  /// to every app would break them, or let a stored value change how programs load.
  static let reservedNames: Set<String> = [
    "_", "DISPLAY", "EDITOR", "HOME", "IFS", "LANG", "LOGNAME", "OLDPWD", "PATH", "PS1", "PS2",
    "PS4", "PWD", "SHELL", "SHLVL", "SSH_AUTH_SOCK", "TERM", "TMPDIR", "USER", "VISUAL",
    "__CF_USER_TEXT_ENCODING",
  ]
  static let reservedPrefixes = ["DYLD_", "LD_", "LC_", "KEYNOOK_"]

  static func isReserved(_ raw: String) -> Bool {
    reservedNames.contains(raw) || reservedPrefixes.contains { raw.hasPrefix($0) }
  }

  private static func isAllowed(_ scalar: Unicode.Scalar) -> Bool {
    ("A"..."Z").contains(scalar) || isDigit(scalar) || scalar == "_"
  }

  private static func isDigit(_ scalar: Unicode.Scalar) -> Bool {
    ("0"..."9").contains(scalar)
  }

  /// The valid name a person most likely meant: `gh-token` becomes `GH_TOKEN`.
  static func suggestion(for raw: String) -> String? {
    var scalars = String.UnicodeScalarView()
    for scalar in raw.uppercased().unicodeScalars {
      scalars.append(isAllowed(scalar) ? scalar : "_")
    }
    return (try? KeyName(String(scalars)))?.rawValue
  }
}

public enum KeyNameError: Error, Equatable, CustomStringConvertible {
  case empty
  case invalidCharacters(String, suggestion: String?)
  case startsWithDigit(String)
  case reserved(String)

  public var description: String {
    switch self {
    case .empty:
      "A key name can't be empty."
    case .invalidCharacters(let raw, let suggestion):
      "\"\(raw)\" isn't a valid key name. Use uppercase letters, digits and underscores"
        + (suggestion.map { ", like \($0)." } ?? ".")
    case .startsWithDigit(let raw):
      "\(raw) starts with a digit, which an environment variable name can't. Try _\(raw)."
    case .reserved(let raw):
      "\(raw) is reserved: the system or your shell relies on it, so Keynook won't manage it."
    }
  }
}
