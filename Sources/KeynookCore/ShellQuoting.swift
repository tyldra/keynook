import Foundation

/// Quotes `word` for POSIX shells: single quotes keep everything literal, and each
/// `'` inside becomes `'\''`.
public func shellQuoted(_ word: String) -> String {
  "'" + word.replacingOccurrences(of: "'", with: "'\\''") + "'"
}
