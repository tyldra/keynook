import Foundation
import KeynookCore

/// Runs the full-screen key manager until the person quits.
public enum KeynookUI {
  /// Whether this process can open the screen: both ends are a terminal.
  public static var isAvailable: Bool {
    isatty(STDIN_FILENO) == 1 && isatty(STDOUT_FILENO) == 1
  }

  /// `announcement` shows in the status line until the first key, such as a newer version
  /// being out.
  /// With `offerSetup`, the setup dialog opens first; else, with `offerUpdate`, the dialog
  /// that offers that newer version. Returns why the screen closed.
  @discardableResult
  public static func run(
    services: ScreenServices, announcement: String? = nil, offerSetup: Bool = false,
    offerUpdate: String? = nil
  ) throws -> UIExit {
    let terminal = try TerminalSession()
    defer { terminal.close() }
    let variables = ProcessInfo.processInfo.environment
    let colors = variables["NO_COLOR"] == nil && variables["TERM"] != "dumb"
    var palette = colors ? Palette.basic : Palette.plain
    if colors, let reported = terminal.reportedColors() {
      let trueColor = ["truecolor", "24bit"].contains(variables["COLORTERM"] ?? "")
      palette.tones = Tones(
        text: reported.text, background: reported.background, trueColor: trueColor)
    }
    var screen = KeynookScreen(services: services)
    screen.drawsSurfaces = palette.tones != nil
    screen.accent = services.settings?.load().accent ?? .terminal
    screen.reload()
    if let announcement { screen.announce(announcement) }
    if offerSetup {
      screen.offerSetup()
    } else if let offerUpdate {
      screen.offerUpdate(offerUpdate)
    }
    var decoder = KeyDecoder()
    var shown = ""
    var pointer = Frame.Pointer.default
    while true {
      let (width, height) = terminal.size
      screen.prepare(height: height, width: width)
      if colors, palette.accent != screen.accent { palette = palette.with(accent: screen.accent) }
      let frame = screen.frame(width: width, height: height)
      let text = render(frame, palette: palette)
      if text != shown {
        terminal.write(text)
        shown = text
      }
      // A hand over what can be clicked, in terminals that let a program choose (OSC 22).
      if frame.pointer != pointer {
        pointer = frame.pointer
        terminal.write("\u{1B}]22;\(pointer.rawValue)\u{1B}\\")
      }
      // A short wait, so a resize or an expiring notice redraws without a key press.
      guard let bytes = terminal.read(waiting: 250) else { continue }
      for key in decoder.decode(bytes) where !screen.respond(to: key, on: frame) {
        return screen.exit
      }
    }
  }

  /// One frame: home the cursor, draw every line, clear what's left, then put the cursor in
  /// the field being typed in, or hide it on the selection. Synchronized output keeps
  /// terminals that support it from showing a half-drawn frame.
  static func render(_ frame: Frame, palette: Palette) -> String {
    var text =
      "\u{1B}[?2026h\u{1B}[H"
      + frame.lines.map { $0.ansi(palette) + "\u{1B}[K" }.joined(separator: "\r\n")
      + "\u{1B}[J"
    if let caret = frame.caret {
      text += "\u{1B}[\(caret.row + 1);\(caret.column + 1)H"
      text += caret.isVisible ? "\u{1B}[?25h" : "\u{1B}[?25l"
    } else {
      text += "\u{1B}[?25l"
    }
    return text + "\u{1B}[?2026l"
  }
}
