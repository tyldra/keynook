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
}
