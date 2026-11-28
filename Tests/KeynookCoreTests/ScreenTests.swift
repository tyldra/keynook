import Foundation
import Synchronization
import Testing

@testable import KeynookCore
@testable import KeynookTUI

@Suite struct KeyDecoderTests {
  @Test func readsArrowsEnterAndText() {
    var decoder = KeyDecoder()
    let keys = decoder.decode(Array("\u{1B}[A\u{1B}[Bx\r\u{7F}é".utf8))
    #expect(keys == [.up, .down, .character("x"), .enter, .backspace, .character("é")])
  }

  @Test func aLoneEscapeIsEscape() {
    var decoder = KeyDecoder()
    #expect(decoder.decode([0x1B]) == [.escape])
    #expect(decoder.decode([0x03]) == [.control("c")])
  }

  @Test func holdsASequenceSplitAcrossReads() {
    var decoder = KeyDecoder()
    #expect(decoder.decode(Array("\u{1B}[".utf8)) == [])
    #expect(decoder.decode(Array("6~".utf8)) == [.pageDown])
  }

  @Test func readsABracketedPasteAcrossReads() {
    var decoder = KeyDecoder()
    #expect(decoder.decode(Array("\u{1B}[200~sk-abc".utf8)) == [])
    #expect(decoder.decode(Array("def\u{1B}[20".utf8)) == [])
    #expect(decoder.decode(Array("1~q".utf8)) == [.paste("sk-abcdef"), .character("q")])
  }
}

/// The names the screen asked to copy.
final class Copies: Sendable {
  let names = Mutex<[String]>([])
}

@Suite struct ScreenTests {
  let directory: TemporaryDirectory
  let vault: Vault
  let session = MemorySession()
  let copied = Copies()

  init() throws {
    directory = try TemporaryDirectory()
    vault = Vault(
      registry: Registry(file: directory.url.appending(path: "keys")), store: MemoryStore(),
      session: session)
  }

  func screen(file: String = "") -> KeynookScreen {
    let copied = copied
    var screen = KeynookScreen(
      services: ScreenServices(
        vault: vault, copy: { name, _ in copied.names.withLock { $0.append(name.rawValue) } },
        checks: { [DoctorCheck("Keychain", .ok, "Every key has a value.")] },
        readFile: { _ in file }))
    screen.reload()
    return screen
  }

  func text(_ screen: inout KeynookScreen, width: Int = 100, height: Int = 20) -> String {
    screen.prepare(height: height)
    return screen.lines(width: width, height: height).map(\.plain).joined(separator: "\n")
  }

  func press(_ screen: inout KeynookScreen, _ keys: Key...) {
    for key in keys { _ = screen.handle(key) }
  }

  func type(_ screen: inout KeynookScreen, _ text: String) {
    for character in text { _ = screen.handle(.character(character)) }
  }

  @Test func addsAKeyWithItsScopeAndNeverShowsTheValue() throws {
    var screen = screen()
    #expect(text(&screen).contains("No keys yet."))
    press(&screen, .character("a"))
    type(&screen, "gpt-key")
    #expect(text(&screen).contains("New key  GPT_KEY"))
    press(&screen, .enter, .paste("sk-test-very-secret-1234"))
    let typing = text(&screen)
    #expect(typing.contains("24 characters"))
    #expect(!typing.contains("secret"))
    press(&screen, .enter, .right, .enter)
    #expect(try vault.scope(of: name("GPT_KEY")) == .shells)
    #expect(try vault.value(of: name("GPT_KEY")) == secret("sk-test-very-secret-1234"))
    let shown = text(&screen)
    #expect(shown.contains("GPT_KEY") && shown.contains("…1234") && shown.contains("shells only"))
    #expect(!shown.contains("secret"))
    #expect(try session.value(of: name("GPT_KEY")) == nil)
  }

  @Test func refusesABadOrTakenNameInPlace() throws {
    _ = try vault.add(name("TAKEN_KEY"), value: secret("x"))
    var screen = screen()
    press(&screen, .character("a"))
    type(&screen, "taken_key")
    press(&screen, .enter)
    #expect(text(&screen).contains("TAKEN_KEY is already in Keynook."))
    press(&screen, .control("u"))
    type(&screen, "PATH")
    press(&screen, .enter)
    #expect(text(&screen).contains("reserved"))
    press(&screen, .escape)
    #expect(try vault.names() == [name("TAKEN_KEY")])
  }

  @Test func deletesOnlyAfterYes() throws {
    _ = try vault.add(name("A_KEY"), value: secret("a"))
    var screen = screen()
    press(&screen, .character("d"), .character("n"))
    #expect(try vault.names() == [name("A_KEY")])
    press(&screen, .character("d"))
    #expect(text(&screen).contains("Delete A_KEY?"))
    press(&screen, .character("y"))
    #expect(try vault.names().isEmpty)
    #expect(text(&screen).contains("Deleted A_KEY."))
  }

  @Test func findsKeysAndCopiesTheSelectedOne() throws {
    for key in ["OPENAI_API_KEY", "GH_TOKEN", "STRIPE_SECRET"] {
      _ = try vault.add(name(key), value: secret("value-\(key)"))
    }
    var screen = screen()
    press(&screen, .character("/"))
    type(&screen, "tok")
    let found = text(&screen)
    #expect(found.contains("1 of 3 keys") && found.contains("GH_TOKEN"))
    #expect(!found.contains("STRIPE_SECRET"))
    press(&screen, .enter, .enter)
    let names = copied.names.withLock { Array($0) }
    #expect(names == ["GH_TOKEN"])
    #expect(text(&screen).contains("Copied GH_TOKEN."))
    press(&screen, .escape)
    #expect(text(&screen).contains("STRIPE_SECRET"))
  }

  @Test func renamesEditsAndChangesTheScope() throws {
    _ = try vault.add(name("OLD_KEY"), value: secret("old-value"))
    var screen = screen()
    press(&screen, .character("r"), .control("u"))
    type(&screen, "new-key")
    press(&screen, .enter)
    #expect(try vault.names() == [name("NEW_KEY")])
    press(&screen, .character("e"), .paste("new-value"), .enter)
    #expect(try vault.value(of: name("NEW_KEY")) == secret("new-value"))
    press(&screen, .character("s"), .character("3"), .enter)
    #expect(try vault.scope(of: name("NEW_KEY")) == .onDemand)
    #expect(text(&screen).contains("on demand"))
  }

  @Test func importsAFileAndShowsTheChecks() throws {
    var screen = screen(file: "ONE_KEY=one\nTWO_KEY='two'\nHOME_DIR=$HOME\n")
    press(&screen, .character("i"))
    type(&screen, ".env")
    press(&screen, .enter)
    #expect(try vault.names() == [name("ONE_KEY"), name("TWO_KEY")])
    #expect(text(&screen).contains("Imported 2 keys, 1 skipped"))
    press(&screen, .character("c"))
    #expect(text(&screen).contains("Every key has a value."))
    press(&screen, .escape)
    #expect(text(&screen).contains("ONE_KEY"))
  }

  @Test func quitsOnQAndEscape() {
    var screen = screen()
    let quitWithQ = screen.handle(.character("q"))
    let quitWithEscape = screen.handle(.escape)
    #expect(!quitWithQ)
    #expect(!quitWithEscape)
  }

  @Test(arguments: [(30, 8), (60, 14), (120, 40)])
  func neverDrawsWiderOrTallerThanTheWindow(_ size: (Int, Int)) throws {
    for index in 0..<30 {
      _ = try vault.add(
        name("A_VERY_LONG_KEY_NAME_FOR_TESTING_\(index)"),
        value: secret(String(repeating: "v", count: 40)))
    }
    var screen = screen()
    press(&screen, .end)
    screen.prepare(height: size.1)
    let lines = screen.lines(width: size.0, height: size.1)
    #expect(lines.count == size.1)
    #expect(lines.allSatisfy { $0.width <= size.0 })
    // The selection, on the last key, stays on screen.
    #expect(lines.contains { $0.plain.hasPrefix("  ›") })
  }
}
