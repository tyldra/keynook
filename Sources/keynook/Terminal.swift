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
    // SAFETY: stdout is the C library's own stream, valid for the life of the process.
    _ = unsafe fflush(stdout)
    writeError(text + "\n")
  }

  static func warn(_ text: String) {
    say(styled("warning:", .yellow, for: STDERR_FILENO) + " " + text)
  }

  /// Reads a line from the terminal without echoing it.
  static func readHidden(prompt: String) throws -> String {
    var buffer = [CChar](repeating: 0, count: 4096)
    // SAFETY: both calls get the array's own storage and its exact length, and
    // readpassphrase writes at most that many bytes, ending with a NUL.
    defer { _ = unsafe memset_s(&buffer, buffer.count, 0, buffer.count) }
    guard unsafe readpassphrase(prompt, &buffer, buffer.count, RPP_REQUIRE_TTY) != nil else {
      say("Cancelled.")
      throw ExitCode.failure
    }
    let bytes = buffer.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }
    return String(decoding: bytes, as: UTF8.self)
  }

  /// Writes to stderr without buffering. A failed write to a closed stderr has nowhere to be
  /// reported, so it is dropped.
  private static func writeError(_ text: String) {
    try? FileHandle.standardError.write(contentsOf: Data(text.utf8))
  }

  /// Asks a yes-or-no question on the terminal; anything but yes is no.
  static func confirm(_ question: String) -> Bool {
    writeError("\(question) [y/N] ")
    guard let answer = readLine() else { return false }
    return ["y", "yes"].contains(answer.trimmingCharacters(in: .whitespaces).lowercased())
  }
}
