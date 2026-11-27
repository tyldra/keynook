/// A failure Keynook explains to the person running it: what went wrong and, when there is one,
/// the step that fixes it.
public struct KeynookError: Error, Equatable, CustomStringConvertible {
  public let message: String
  public let hint: String?

  public init(_ message: String, hint: String? = nil) {
    self.message = message
    self.hint = hint
  }

  public var description: String {
    guard let hint else { return message }
    return "\(message)\n\(hint)"
  }

  /// Wraps any error so callers deal with one error type.
  public static func wrapping(_ error: any Error) -> KeynookError {
    error as? KeynookError ?? KeynookError(String(describing: error))
  }
}
