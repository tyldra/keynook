import ArgumentParser
import Darwin
import Foundation

/// Output and input for a person at a terminal. Data goes to stdout; messages go to stderr so
/// they never mix into `$(keynook get NAME)` or `eval`.
enum Terminal {
  enum Style: String {
    case green = "32"
    case yellow = "33"
    case red = "31"
    case dim = "2"
    case bold = "1"
  }

  static func isTerminal(_ descriptor: Int32) -> Bool { isatty(descriptor) == 1 }

  static func styled(_ text: String, _ style: Style, for descriptor: Int32 = STDOUT_FILENO)
    -> String
  {
    let variables = ProcessInfo.processInfo.environment
    guard isTerminal(descriptor), variables["NO_COLOR"] == nil, variables["TERM"] != "dumb" else {
      return text
    }
    return "\u{1B}[\(style.rawValue)m\(text)\u{1B}[0m"
  }

  /// A line for the person running keynook, on stderr.
  static func say(_ text: String) {
    // Print what stdout holds first, so a message lands after the lines above it.
    fflush(stdout)
    fputs(text + "\n", stderr)
  }

  static func warn(_ text: String) {
    say(styled("warning:", .yellow, for: STDERR_FILENO) + " " + text)
  }

  /// Reads a line from the terminal without echoing it.
  static func readHidden(prompt: String) throws -> String {
    var buffer = [CChar](repeating: 0, count: 4096)
    defer { _ = memset_s(&buffer, buffer.count, 0, buffer.count) }
    guard readpassphrase(prompt, &buffer, buffer.count, RPP_REQUIRE_TTY) != nil else {
      say("Cancelled.")
      throw ExitCode.failure
    }
    let bytes = buffer.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }
    return String(decoding: bytes, as: UTF8.self)
  }

  /// Asks a yes-or-no question on the terminal; anything but yes is no.
  static func confirm(_ question: String) -> Bool {
    fputs("\(question) [y/N] ", stderr)
    guard let answer = readLine() else { return false }
    return ["y", "yes"].contains(answer.trimmingCharacters(in: .whitespaces).lowercased())
  }
}
