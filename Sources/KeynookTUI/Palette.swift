import Foundation
import KeynookCore

/// How the screen turns styles into terminal codes. The colours stay the terminal's own: the
/// status colours are its palette entries, the quieter tones are mixed from the text and
/// background colours it reports, so they suit any theme, dark or light, and the accent is
/// its cyan unless the person picked another in Settings.
struct Palette: Sendable, Equatable {
  /// Whether to use colour at all; off for NO_COLOR and dumb terminals.
  var colors: Bool
  /// Tones mixed from the terminal's colours, when it said what they are.
  var tones: Tones?
  var accent: Accent = .terminal

  static let plain = Palette(colors: false)
  static let basic = Palette(colors: true)

  /// The foreground code for an accent: a colour checked against the background when the
  /// terminal reported it, else the nearest of its own palette entries.
  func code(for accent: Accent) -> String {
    tones?.accents[accent] ?? accent.ansi
  }

  /// This palette with another accent, its selection and hover tinted to match.
  func with(accent: Accent) -> Palette {
    var palette = self
    palette.accent = accent
    if let tones {
      palette.tones = Tones(
        text: tones.text, background: tones.background, trueColor: tones.trueColor, accent: accent)
    }
    return palette
  }
}

extension Accent {
  /// The terminal palette entry that comes closest.
  var ansi: String {
    switch self {
    case .terminal: "36"
    case .blue: "34"
    case .violet: "35"
    case .pink: "95"
    }
  }

  /// The colour on a dark background and on a light one; nil for the terminal's own.
  func rgb(onDark: Bool) -> RGB? {
    switch (self, onDark) {
    case (.terminal, _): nil
    case (.blue, true): RGB(hex: 0x7AA2F7)
    case (.blue, false): RGB(hex: 0x2E5BBA)
    case (.violet, true): RGB(hex: 0xBB9AF7)
    case (.violet, false): RGB(hex: 0x7341C9)
    case (.pink, true): RGB(hex: 0xF38BC2)
    case (.pink, false): RGB(hex: 0xB8326F)
    }
  }
}

/// The quiet tones, as SGR parameters.
struct Tones: Sendable, Equatable {
  /// Secondary text.
  var quiet: String
  /// Borders and rules.
  var line: String
  /// The list behind a dialog.
  var faint: String
  /// The background of the selected row.
  var surface: String
  /// The background under the pointer: half way to the selection's.
  var hover: String
  /// A dialog's surface, a text field, the screen behind a dialog and the shadow it casts.
  var raised: String
  var input: String
  var scrim: String
  var shadow: String
  /// Tinted blocks: a chosen option or the profile, a warning, and danger.
  var accentSoft: String
  var warnSoft: String
  var dangerSoft: String
  /// Each chosen accent's foreground, readable on this background. The terminal's own isn't
  /// here: its palette entry is used as it is.
  var accents: [Accent: String]
  let text: RGB
  let background: RGB
  let trueColor: Bool

  init(text: RGB, background: RGB, trueColor: Bool, accent: Accent = .terminal) {
    self.text = text
    self.background = background
    self.trueColor = trueColor
    func foreground(_ amount: Double) -> String {
      background.mixed(with: text, amount).sgr(background: false, trueColor: trueColor)
    }
    quiet = foreground(0.6)
    line = foreground(0.3)
    faint = foreground(0.34)
    let onDark = background.luminance < text.luminance
    var accents: [Accent: String] = [:]
    var readable: [Accent: RGB] = [:]
    for choice in Accent.allCases {
      guard let colour = choice.rgb(onDark: onDark) else { continue }
      let fixed = colour.readable(on: background, towards: text)
      readable[choice] = fixed
      accents[choice] = fixed.sgr(background: false, trueColor: trueColor)
    }
    self.accents = accents
    // The selection and hover lean towards the chosen accent; with the terminal's own, towards
    // the text, since its exact colour isn't known.
    let tint = readable[accent] ?? text
    let amount = readable[accent] == nil ? 0.11 : 0.2
    surface = background.mixed(with: tint, amount).sgr(background: true, trueColor: trueColor)
    hover = background.mixed(with: tint, amount / 2).sgr(background: true, trueColor: trueColor)
    func back(_ colour: RGB, _ amount: Double) -> String {
      background.mixed(with: colour, amount).sgr(background: true, trueColor: trueColor)
    }
    let black = RGB(hex: 0x000000)
    raised = back(text, onDark ? 0.075 : 0.055)
    input = back(text, onDark ? 0.12 : 0.085)
    scrim = back(black, onDark ? 0.45 : 0.1)
    shadow = back(black, onDark ? 0.7 : 0.2)
    accentSoft = back(tint, onDark ? 0.22 : 0.12)
    warnSoft = back(onDark ? RGB(hex: 0xE5B567) : RGB(hex: 0x8A5A00), onDark ? 0.16 : 0.12)
    dangerSoft = back(onDark ? RGB(hex: 0xF7768E) : RGB(hex: 0xC0313F), onDark ? 0.18 : 0.1)
  }
}

/// A colour with channels from 0 to 1.
struct RGB: Sendable, Equatable {
  var red: Double
  var green: Double
  var blue: Double

  init(red: Double, green: Double, blue: Double) {
    self.red = red
    self.green = green
    self.blue = blue
  }

  init(hex: Int) {
    self.init(
      red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255,
      blue: Double(hex & 0xFF) / 255)
  }

  /// Relative luminance, as WCAG defines it.
  var luminance: Double {
    func linear(_ channel: Double) -> Double {
      channel <= 0.04045 ? channel / 12.92 : pow((channel + 0.055) / 1.055, 2.4)
    }
    return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
  }

  /// The WCAG contrast ratio between this colour and `other`, from 1 to 21.
  func contrast(with other: RGB) -> Double {
    let (light, dark) = (max(luminance, other.luminance), min(luminance, other.luminance))
    return (light + 0.05) / (dark + 0.05)
  }

  /// This colour, moved towards `text` until it reads at 4.5:1 on `background`.
  func readable(on background: RGB, towards text: RGB) -> RGB {
    var colour = self
    var step = 0
    while colour.contrast(with: background) < 4.5 && step < 10 {
      step += 1
      colour = mixed(with: text, Double(step) / 10)
    }
    return colour
  }

  /// This colour moved `amount` of the way to `other`.
  func mixed(with other: RGB, _ amount: Double) -> RGB {
    RGB(
      red: red + (other.red - red) * amount, green: green + (other.green - green) * amount,
      blue: blue + (other.blue - blue) * amount)
  }

  /// The SGR parameters that set this colour: 24-bit where the terminal takes it, otherwise
  /// the nearest of the 240 fixed colours every 256-colour terminal has.
  func sgr(background: Bool, trueColor: Bool) -> String {
    let lead = background ? "48" : "38"
    let channels = [red, green, blue].map { Int(($0 * 255).rounded()).clamped(to: 0...255) }
    if trueColor {
      return "\(lead);2;\(channels[0]);\(channels[1]);\(channels[2])"
    }
    return "\(lead);5;\(Self.nearest256(channels))"
  }

  /// The closest colour in the 6×6×6 cube (16–231) or the grey ramp (232–255).
  static func nearest256(_ channels: [Int]) -> Int {
    let levels = [0, 95, 135, 175, 215, 255]
    func distance(_ a: [Int], _ b: [Int]) -> Int {
      zip(a, b).reduce(0) { $0 + ($1.0 - $1.1) * ($1.0 - $1.1) }
    }
    let cube = channels.map { value in
      levels.indices.min { abs(levels[$0] - value) < abs(levels[$1] - value) } ?? 0
    }
    let cubeColour = cube.map { levels[$0] }
    let average = channels.reduce(0, +) / 3
    let grey = ((average - 8) / 10).clamped(to: 0...23)
    let greyLevel = 8 + grey * 10
    let greyColour = [greyLevel, greyLevel, greyLevel]
    if distance(channels, greyColour) < distance(channels, cubeColour) {
      return 232 + grey
    }
    return 16 + 36 * cube[0] + 6 * cube[1] + cube[2]
  }
}

/// The terminal's answers to "what are your text and background colours" (OSC 10 and 11),
/// read from the bytes it sent back.
enum ColorReport {
  /// The questions, then a device-attributes request. Terminals answer in order, and every
  /// terminal answers the last one, so its answer marks the end of the reply.
  static let request = "\u{1B}]10;?\u{1B}\\\u{1B}]11;?\u{1B}\\\u{1B}[c"

  /// Whether the device-attributes answer, ESC [ ? … c, has arrived.
  static func isComplete(_ bytes: [UInt8]) -> Bool {
    let text = String(decoding: bytes, as: UTF8.self)
    guard let start = text.range(of: "\u{1B}[?") else { return false }
    return text[start.upperBound...].contains("c")
  }

  /// The text and background colours, when the terminal reported both.
  static func parse(_ bytes: [UInt8]) -> (text: RGB, background: RGB)? {
    let text = String(decoding: bytes, as: UTF8.self)
    guard let foreground = colour(after: "]10;", in: text),
      let background = colour(after: "]11;", in: text)
    else { return nil }
    return (foreground, background)
  }

  /// Reads "rgb:RRRR/GGGG/BBBB", with one to four hex digits per channel.
  private static func colour(after marker: String, in text: String) -> RGB? {
    guard let start = text.range(of: marker + "rgb:") else { return nil }
    let channels = text[start.upperBound...].prefix { $0.isHexDigit || $0 == "/" }
      .split(separator: "/").prefix(3)
    let values = channels.compactMap { digits -> Double? in
      guard (1...4).contains(digits.count), let value = Int(digits, radix: 16) else { return nil }
      return Double(value) / Double((1 << (4 * digits.count)) - 1)
    }
    guard values.count == 3 else { return nil }
    return RGB(red: values[0], green: values[1], blue: values[2])
  }
}

extension Comparable {
  fileprivate func clamped(to range: ClosedRange<Self>) -> Self {
    min(max(self, range.lowerBound), range.upperBound)
  }
}
