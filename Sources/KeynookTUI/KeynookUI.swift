import Foundation
import KeynookCore

/// Runs the full-screen key manager until the person quits.
public enum KeynookUI {
  /// Whether this process can open the screen: both ends are a terminal.
  public static var isAvailable: Bool {
    isatty(STDIN_FILENO) == 1 && isatty(STDOUT_FILENO) == 1
  }

  public static func run(services: ScreenServices) throws {
    let terminal = try TerminalSession()
    defer { terminal.close() }
    let variables = ProcessInfo.processInfo.environment
    let colors = variables["NO_COLOR"] == nil && variables["TERM"] != "dumb"
    var screen = KeynookScreen(services: services)
    screen.reload()
    var decoder = KeyDecoder()
    var shown = ""
    while true {
      let (width, height) = terminal.size
      screen.prepare(height: height)
      let frame = render(screen.lines(width: width, height: height), colors: colors)
      if frame != shown {
        terminal.write(frame)
        shown = frame
      }
      // A short wait, so a resize or an expiring notice redraws without a key press.
      guard let bytes = terminal.read(waiting: 250) else { continue }
      for key in decoder.decode(bytes) where !screen.handle(key) {
        return
      }
    }
  }

  /// One frame: home the cursor, draw every line, clear what's left. Synchronized output
  /// keeps terminals that support it from showing a half-drawn frame.
  static func render(_ lines: [Line], colors: Bool) -> String {
    "\u{1B}[?2026h\u{1B}[H"
      + lines.map { $0.ansi(colors: colors) + "\u{1B}[K" }.joined(separator: "\r\n")
      + "\u{1B}[J\u{1B}[?2026l"
  }
}
