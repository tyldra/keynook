import Foundation

/// How the screen turns styles into terminal codes. The colours stay the terminal's own: the
/// accent and status colours are its palette entries, and the quieter tones are mixed from
/// the text and background colours it reports, so they suit any theme, dark or light.
struct Palette: Sendable, Equatable {
  /// Whether to use colour at all; off for NO_COLOR and dumb terminals.
  var colors: Bool
  /// Tones mixed from the terminal's colours, when it said what they are.
  var tones: Tones?

  static let plain = Palette(colors: false)
  static let basic = Palette(colors: true)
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

  init(text: RGB, background: RGB, trueColor: Bool) {
    func foreground(_ amount: Double) -> String {
      background.mixed(with: text, amount).sgr(background: false, trueColor: trueColor)
    }
    quiet = foreground(0.6)
    line = foreground(0.3)
    faint = foreground(0.34)
    surface = background.mixed(with: text, 0.11).sgr(background: true, trueColor: trueColor)
  }
}

/// A colour with channels from 0 to 1.
struct RGB: Sendable, Equatable {
  var red: Double
  var green: Double
  var blue: Double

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
