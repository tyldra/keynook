import KeynookCore
import Testing

@testable import KeynookTUI

@Suite struct PaletteTests {
  @Test func readsTheColoursATerminalReports() throws {
    let reply = Array(
      "\u{1B}]10;rgb:d4d4/d4d4/d4d4\u{1B}\\\u{1B}]11;rgb:17/18/1b\u{07}\u{1B}[?62;22c".utf8)
    #expect(ColorReport.isComplete(reply))
    let colours = try #require(ColorReport.parse(reply))
    #expect(abs(colours.text.red - 0xd4d4 / 65535.0) < 0.0001)
    #expect(abs(colours.background.blue - 0x1b / 255.0) < 0.0001)
  }

  @Test func aTerminalThatOnlyAnswersTheLastQuestionHasNoColours() {
    let reply = Array("\u{1B}[?1;2c".utf8)
    #expect(ColorReport.isComplete(reply))
    #expect(ColorReport.parse(reply) == nil)
    #expect(!ColorReport.isComplete(Array("\u{1B}]10;rgb:d4d4/d4d4/d4d4\u{07}".utf8)))
  }

  @Test func tonesSitBetweenTheBackgroundAndTheText() {
    let black = RGB(red: 0, green: 0, blue: 0)
    let white = RGB(red: 1, green: 1, blue: 1)
    let dark = Tones(text: white, background: black, trueColor: true)
    #expect(dark.surface == "48;2;28;28;28")
    #expect(dark.quiet == "38;2;153;153;153")
    // A light theme mixes toward its dark text instead.
    let light = Tones(text: black, background: white, trueColor: true)
    #expect(light.surface == "48;2;227;227;227")
    // Without 24-bit colour, the nearest fixed colour: greys use the grey ramp.
    #expect(Tones(text: white, background: black, trueColor: false).surface == "48;5;234")
    #expect(RGB.nearest256([255, 0, 0]) == 196)
  }

  @Test func theSameLineDrawsForEachKindOfTerminal() {
    var line = Line("NAME", [.strong, .selected])
    line.add("●", .good)
    #expect(line.ansi(.plain) == "\u{1B}[1;7mNAME\u{1B}[0m●")
    #expect(line.ansi(.basic) == "\u{1B}[1;7;36mNAME\u{1B}[0m\u{1B}[32m●\u{1B}[0m")
    var toned = Palette.basic
    toned.tones = Tones(
      text: RGB(red: 1, green: 1, blue: 1), background: RGB(red: 0, green: 0, blue: 0),
      trueColor: true)
    #expect(line.ansi(toned) == "\u{1B}[1;48;2;28;28;28mNAME\u{1B}[0m\u{1B}[32m●\u{1B}[0m")
  }

  @Test func everyAccentReadsOnDarkAndLightBackgrounds() {
    let backgrounds = [
      (RGB(hex: 0x1E1E2E), RGB(hex: 0xCDD6F4)), (RGB(hex: 0xFFFFFF), RGB(hex: 0x222222)),
      (RGB(hex: 0x3A3A3A), RGB(hex: 0xE0E0E0)), (RGB(hex: 0xF5F0E6), RGB(hex: 0x3B3B3B)),
    ]
    for (background, text) in backgrounds {
      let onDark = background.luminance < text.luminance
      for accent in Accent.allCases {
        guard let colour = accent.rgb(onDark: onDark) else { continue }
        #expect(colour.readable(on: background, towards: text).contrast(with: background) >= 4.5)
      }
    }
  }

  @Test func aChosenAccentTintsTheSelectionAndColoursTheAccent() {
    let palette = Palette(
      colors: true,
      tones: Tones(text: RGB(hex: 0xD4D4D4), background: RGB(hex: 0x17181B), trueColor: true))
    let blue = palette.with(accent: .blue)
    #expect(blue.code(for: .blue).hasPrefix("38;2;"))
    #expect(blue.tones?.surface != palette.tones?.surface)
    #expect(Style.accent.codes(blue) == [blue.code(for: .blue)])
    // The terminal's own accent stays its palette entry.
    #expect(Style.accent.codes(palette) == ["36"])
    // Without reported colours, each accent is the nearest palette entry.
    #expect(Style.accent.codes(Palette.basic.with(accent: .violet)) == ["35"])
  }
}
