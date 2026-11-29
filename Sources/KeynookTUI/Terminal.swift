import Darwin
import Foundation

/// The terminal settings to put back when a signal ends the screen early. Set once before
/// the screen opens; read only by the signal handler.
nonisolated(unsafe) private var savedSettings = termios()
private let leaveSequence = Array(
  ("\u{1B}]22;default\u{1B}\\\u{1B}[?1006l\u{1B}[?1003l\u{1B}[?1000l\u{1B}[?7h\u{1B}[?2004l"
    + "\u{1B}[?25h\u{1B}[?1049l").utf8)

/// The terminal in raw mode on the alternate screen: keys arrive one at a time without
/// echo, the person's scrollback stays untouched, and everything is put back on the way out.
final class TerminalSession {
  private var isOpen = false

  /// Opens the screen. Throws when standard input or output isn't a terminal.
  init() throws {
    guard isatty(STDIN_FILENO) == 1, isatty(STDOUT_FILENO) == 1 else {
      throw TerminalError.notATerminal
    }
    // SAFETY: tcgetattr writes the settings into the global, which nothing else touches yet.
    guard unsafe tcgetattr(STDIN_FILENO, &savedSettings) == 0 else {
      throw TerminalError.notATerminal
    }
    var raw = unsafe savedSettings
    // SAFETY: cfmakeraw and tcsetattr read and write only the local copy for the call.
    unsafe cfmakeraw(&raw)
    guard unsafe tcsetattr(STDIN_FILENO, TCSAFLUSH, &raw) == 0 else {
      throw TerminalError.notATerminal
    }
    isOpen = true
    for signal in [SIGTERM, SIGHUP, SIGQUIT] {
      _ = Darwin.signal(signal) { number in
        // SAFETY: only async-signal-safe calls: write and tcsetattr on a buffer and settings
        // that were set before the handler was installed, then _exit.
        leaveSequence.withUnsafeBufferPointer { buffer in
          _ = unsafe Darwin.write(STDOUT_FILENO, buffer.baseAddress, buffer.count)
        }
        _ = unsafe tcsetattr(STDIN_FILENO, TCSAFLUSH, &savedSettings)
        _exit(128 + number)
      }
    }
    // The alternate screen, no cursor, bracketed paste, no line wrap, and clicks, the scroll
    // wheel and the pointer's movement reported as SGR mouse events.
    write("\u{1B}[?1049h\u{1B}[?25l\u{1B}[?2004h\u{1B}[?7l\u{1B}[?1003h\u{1B}[?1006h")
  }

  func close() {
    guard isOpen else { return }
    isOpen = false
    write(String(decoding: leaveSequence, as: UTF8.self))
    // SAFETY: puts back the settings read in init; the global isn't written after that.
    _ = unsafe tcsetattr(STDIN_FILENO, TCSAFLUSH, &savedSettings)
    for signal in [SIGTERM, SIGHUP, SIGQUIT] { _ = Darwin.signal(signal, SIG_DFL) }
  }

  deinit { close() }

  /// Columns and rows, with a fallback when the terminal doesn't say.
  var size: (width: Int, height: Int) {
    var window = winsize()
    // SAFETY: TIOCGWINSZ fills exactly one winsize, the local variable.
    guard unsafe ioctl(STDOUT_FILENO, TIOCGWINSZ, &window) == 0, window.ws_col > 0 else {
      return (80, 24)
    }
    return (Int(window.ws_col), Int(window.ws_row))
  }

  /// Waits up to `milliseconds` for input; nil when nothing arrived.
  func read(waiting milliseconds: Int32) -> [UInt8]? {
    var descriptor = pollfd(fd: STDIN_FILENO, events: Int16(POLLIN), revents: 0)
    // SAFETY: poll reads one pollfd, the local variable.
    guard unsafe poll(&descriptor, 1, milliseconds) > 0 else { return nil }
    var buffer = [UInt8](repeating: 0, count: 4096)
    // SAFETY: read writes at most buffer.count bytes into the array's own storage.
    let count = buffer.withUnsafeMutableBytes { bytes in
      unsafe Darwin.read(STDIN_FILENO, bytes.baseAddress, bytes.count)
    }
    // Pasted values pass through here; clear the copy once it's decoded.
    defer { for index in buffer.indices { buffer[index] = 0 } }
    guard count > 0 else { return nil }
    return Array(buffer.prefix(count))
  }

  /// The text and background colours the terminal reports, or nil when it doesn't answer
  /// within `milliseconds`. Keys typed while it waits are dropped.
  func reportedColors(waiting milliseconds: Int = 200) -> (text: RGB, background: RGB)? {
    write(ColorReport.request)
    var received: [UInt8] = []
    let deadline = ContinuousClock.now + .milliseconds(milliseconds)
    while !ColorReport.isComplete(received) {
      let left = deadline - ContinuousClock.now
      let waiting = Int32(
        left.components.seconds * 1000 + left.components.attoseconds / 1_000_000_000_000_000)
      guard waiting > 0, let bytes = read(waiting: waiting) else { break }
      received += bytes
    }
    return ColorReport.parse(received)
  }

  func write(_ text: String) {
    let bytes = Array(text.utf8)
    var offset = 0
    while offset < bytes.count {
      // SAFETY: write reads the bytes from offset to the end of the array's own storage.
      let written = bytes.withUnsafeBytes { buffer in
        unsafe Darwin.write(STDOUT_FILENO, buffer.baseAddress! + offset, buffer.count - offset)
      }
      if written <= 0 { return }
      offset += written
    }
  }
}

enum TerminalError: Error {
  case notATerminal
}
