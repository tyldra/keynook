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

  @Test func readsThePointersMovement() {
    var decoder = KeyDecoder()
    // Movement with no button (35) and with the main one held (32); a right click (2).
    let keys = decoder.decode(Array("\u{1B}[<35;8;4M\u{1B}[<32;9;4M\u{1B}[<2;9;4M".utf8))
    #expect(
      keys == [
        .mouse(Mouse(.move, button: 3, column: 7, row: 3)),
        .mouse(Mouse(.move, button: 0, column: 8, row: 3)),
        .mouse(Mouse(.press, button: 2, column: 8, row: 3)),
      ])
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

  @Test func ignoresTheTerminalsColourReports() {
    var decoder = KeyDecoder()
    // A late answer to the colour question, ended by BEL, then by ESC \, split across reads.
    #expect(decoder.decode(Array("\u{1B}]11;rgb:1717/1818/1b1b\u{07}j".utf8)) == [.character("j")])
    #expect(decoder.decode(Array("\u{1B}]10;rgb:d4d4/d4".utf8)) == [])
    #expect(decoder.decode(Array("d4/d4d4\u{1B}\\k\u{1B}[?62;22c".utf8)) == [.character("k")])
    // Option and ] is still a key.
    #expect(decoder.decode(Array("\u{1B}]".utf8)) == [.alt("]")])
  }

  @Test func readsOptionKeysAsWordMovesInsteadOfEscape() {
    var decoder = KeyDecoder()
    // Terminal.app sends escape-b and escape-f; iTerm and others send modified arrows.
    let keys = decoder.decode(
      Array("\u{1B}b\u{1B}f\u{1B}[1;3D\u{1B}[1;3C\u{1B}\u{7F}\u{1B}[Z".utf8))
    #expect(keys == [.wordLeft, .wordRight, .wordLeft, .wordRight, .deleteWord, .backTab])
  }

  @Test func readsClicksAndTheScrollWheel() {
    var decoder = KeyDecoder()
    let keys = decoder.decode(
      Array("\u{1B}[<0;5;3M\u{1B}[<0;5;3m\u{1B}[<64;1;1M\u{1B}[<65;1;1M".utf8))
    #expect(
      keys == [
        .mouse(Mouse(.press, column: 4, row: 2)), .mouse(Mouse(.release, column: 4, row: 2)),
        .mouse(Mouse(.wheelUp, column: 0, row: 0)), .mouse(Mouse(.wheelDown, column: 0, row: 0)),
      ])
  }
}

@Suite struct TextInputTests {
  @Test func editsAtTheCaret() {
    var input = TextInput("OPENAI_KEY")
    func apply(_ keys: Key...) -> Bool { keys.allSatisfy { input.apply($0) } }
    let moved = apply(.wordLeft)
    input.insert("API_")
    #expect(moved && input.text == "OPENAI_API_KEY")
    let deleted = apply(.home, .delete)
    #expect(deleted && input.text == "PENAI_API_KEY")
    let deletedWord = apply(.end, .control("w"))
    #expect(deletedWord && input.text == "PENAI_API_")
    let clearedAfter = apply(.wordLeft, .control("k"))
    #expect(clearedAfter && input.text == "PENAI_")
    let cleared = apply(.control("u"))
    #expect(cleared && input.isEmpty)
    let up = apply(.up)
    #expect(!up)
  }

  @Test func aHiddenValueKeepsItsCaretAtTheEnd() {
    var input = TextInput("secret")
    let handled = input.apply(.left, allowMoves: false)
    input.insert("!")
    #expect(handled)
    #expect(input.text == "secret!")
  }

  @Test func showsTheEndOfTextLongerThanTheField() {
    let input = TextInput("ABCDEFGHIJ")
    let shown = input.visible(in: 5)
    #expect(shown.text == "GHIJ")
    #expect(shown.caret == 4)
  }
}

/// The names the screen asked to copy.
final class Copies: Sendable {
  let names = Mutex<[String]>([])
}

/// A clock the tests move by hand.
final class TestClock: Sendable {
  let now = Mutex(Date(timeIntervalSince1970: 1_000_000))
  func advance(_ seconds: TimeInterval) { now.withLock { $0 += seconds } }
}

@Suite struct ScreenTests {
  let directory: TemporaryDirectory
  let vault: Vault
  let session = MemorySession()
  let copied = Copies()
  let clock = TestClock()

  init() throws {
    directory = try TemporaryDirectory()
    vault = Vault(
      registry: Registry(file: directory.url.appending(path: "keys")), store: MemoryStore(),
      session: session)
  }

  /// A screen over the test vault. Copying a key whose name starts with FAIL fails, and a
  /// nil file can't be read.
  func screen(file: String? = "") -> KeynookScreen {
    let copied = copied
    let clock = clock
    var screen = KeynookScreen(
      services: ScreenServices(
        vault: vault,
        copy: { name, _ in
          if name.rawValue.hasPrefix("FAIL") { throw KeynookError("The clipboard is busy.") }
          copied.names.withLock { $0.append(name.rawValue) }
        },
        checks: { [DoctorCheck("Keychain", .ok, "Every key has a value.")] },
        readFile: { path in
          guard let file else { throw KeynookError("Couldn't read \(path).") }
          return file
        }, now: { clock.now.withLock { $0 } }))
    screen.reload()
    return screen
  }

  func frame(_ screen: inout KeynookScreen, width: Int = 100, height: Int = 30) -> Frame {
    screen.prepare(height: height)
    return screen.frame(width: width, height: height)
  }

  func text(_ screen: inout KeynookScreen, width: Int = 100, height: Int = 30) -> String {
    frame(&screen, width: width, height: height).lines.map(\.plain).joined(separator: "\n")
  }

  /// The line that shows the key at `index` in the list.
  func rowLine(_ index: Int, in frame: Frame) -> Int? {
    frame.targets.first { $0.click == .row(index) }?.row
  }

  /// The line that shows `text`.
  func line(_ text: String, in frame: Frame) -> Int? {
    frame.lines.firstIndex { $0.plain.contains(text) }
  }

  /// Whether the button labelled `label` shows focused.
  func isFocused(_ label: String, in frame: Frame) -> Bool {
    frame.lines.contains { line in
      line.spans.contains { $0.text == " \(label) " && $0.style.contains(.focused) }
    }
  }

  func press(_ screen: inout KeynookScreen, _ keys: Key...) {
    for key in keys { _ = screen.handle(key) }
  }

  func press(_ screen: inout KeynookScreen, _ keys: [Key]) {
    for key in keys { _ = screen.handle(key) }
  }

  func type(_ screen: inout KeynookScreen, _ text: String) {
    for character in text { _ = screen.handle(.character(character)) }
  }

  func addKeys(_ names: String...) throws {
    for key in names { _ = try vault.add(name(key), value: secret("value-of-\(key)")) }
  }

  @Test func searchSitsAboveTheListAndFiltersIt() throws {
    try addKeys("OPENAI_API_KEY", "GH_TOKEN", "STRIPE_SECRET")
    var screen = screen()
    press(&screen, .character("/"))
    type(&screen, "tok")
    let found = frame(&screen)
    let search = try #require(line("/ tok", in: found))
    let header = try #require(line("Goes to", in: found))
    #expect(search < header)
    // The panel's border and padding, "/ " and what's typed.
    #expect(found.caret == Frame.Caret(row: search, column: 2 + 2 + 3, isVisible: true))
    let shown = found.lines.map(\.plain).joined(separator: "\n")
    #expect(shown.contains("1 of 3 keys") && shown.contains("GH_TOKEN"))
    #expect(!shown.contains("STRIPE_SECRET"))
    press(&screen, .enter, .enter)
    #expect(copied.names.withLock { Array($0) } == ["GH_TOKEN"])
    #expect(text(&screen).contains("Copied GH_TOKEN."))
    press(&screen, .escape)
    #expect(text(&screen).contains("STRIPE_SECRET"))
  }

  @Test func theSelectionIsABarThatNeedsNoColour() throws {
    try addKeys("A_KEY", "B_KEY")
    var screen = screen()
    press(&screen, .down)
    let shown = frame(&screen)
    let row = try #require(rowLine(1, in: shown))
    // Everything inside the panel's border is part of the bar, which draws as reverse video
    // when the terminal's colours are unknown.
    let inside = shown.lines[row].spans.filter { $0.style.contains(.selected) }
    #expect(inside.map(\.text).joined().contains("B_KEY"))
    #expect(
      shown.lines[row].spans.filter { $0.text.contains("KEY") || $0.text.contains("everywhere") }
        .allSatisfy { $0.style.contains(.selected) })
    let other = try #require(rowLine(0, in: shown))
    #expect(!shown.lines[other].spans.contains { $0.style.contains(.selected) })
    let bar = Line(spans: inside).ansi(.plain)
    #expect(bar.contains("\u{1B}[7m") || bar.contains(";7m") || bar.contains("[7;"))
  }

  @Test func withTheTerminalsColoursTheSelectionIsASurfaceWithAMarker() throws {
    try addKeys("A_KEY", "B_KEY")
    session.values.withLock { $0["B_KEY"] = "old" }
    var screen = screen()
    screen.drawsSurfaces = true
    press(&screen, .down)
    let shown = frame(&screen)
    let row = try #require(rowLine(1, in: shown))
    let spans = shown.lines[row].spans.filter { $0.style.contains(.selected) }
    #expect(spans.first?.text == "▎" && spans.first?.style.contains(.accent) == true)
    #expect(spans.contains { $0.text == "B_KEY" && $0.style.contains(.strong) })
    // The status keeps its colour on the selected row.
    #expect(spans.contains { $0.text == "●" && $0.style.contains(.warn) })
    #expect(!spans.contains { $0.style.contains(.focused) })
    // A name split by a search match is bold all the way through.
    press(&screen, .character("/"))
    type(&screen, "b_k")
    press(&screen, .enter)
    let selected = frame(&screen).lines.flatMap(\.spans).filter { $0.style.contains(.selected) }
    let bold = selected.filter { $0.style.contains(.strong) }.map(\.text).joined()
    #expect(bold == "B_KEY")
  }

  @Test func addsAKeyInOneDialogAndNeverShowsTheValue() throws {
    try addKeys("FIRST_KEY")
    var screen = screen()
    press(&screen, .character("a"))
    type(&screen, "gpt-key")
    var shown = frame(&screen)
    #expect(line("Add a key", in: shown) != nil)
    let field = try #require(line("GPT_KEY", in: shown))
    #expect(shown.caret?.row == field && shown.caret?.isVisible == true)
    press(&screen, .enter, .paste("sk-test-very-secret-1234"))
    let typing = text(&screen)
    #expect(typing.contains("24 characters"))
    #expect(!typing.contains("secret"))
    press(&screen, .enter, .right, .enter, .enter)
    // Enter on the options moves on, to Add key after the profile; only the button adds.
    #expect(try vault.names() == [name("FIRST_KEY")])
    #expect(isFocused("Add key", in: frame(&screen)))
    press(&screen, .enter)
    #expect(try vault.scope(of: name("GPT_KEY")) == .shells)
    #expect(try vault.value(of: name("GPT_KEY")) == secret("sk-test-very-secret-1234"))
    shown = frame(&screen)
    let added = shown.lines.map(\.plain).joined(separator: "\n")
    #expect(added.contains("Added GPT_KEY.") && added.contains("••••1234"))
    #expect(!added.contains("secret") && !added.contains("Add a key"))
    #expect(screen.selected?.name == name("GPT_KEY"))
    #expect(try session.value(of: name("GPT_KEY")) == nil)
  }

  @Test func tabMovesThroughTheDialogAndControlSSaves() throws {
    var screen = screen()
    press(&screen, .character("a"))
    type(&screen, "NEW_KEY")
    press(&screen, .tab, .paste("value"), .control("s"))
    #expect(try vault.scope(of: name("NEW_KEY")) == .everywhere)
  }

  @Test func theArrowsReachTheButtonsAndEnterPressesTheFocusedOne() throws {
    var screen = screen()
    press(&screen, .character("a"))
    type(&screen, "ARROW_KEY")
    press(&screen, .down, .paste("value"), .down, .right, .right, .down, .down)
    // On Add key; left moves to Cancel and enter there cancels.
    #expect(isFocused("Add key", in: frame(&screen)))
    press(&screen, .left)
    let shown = frame(&screen)
    #expect(isFocused("Cancel", in: shown) && !isFocused("Add key", in: shown))
    press(&screen, .enter)
    #expect(try vault.names().isEmpty)
    #expect(!text(&screen).contains("─ Add a key "))
    // Up from the buttons goes back to the options without adding.
    press(&screen, .character("a"))
    type(&screen, "ARROW_KEY")
    press(&screen, .tab, .paste("value"), .tab, .tab, .tab, .up, .up, .left)
    #expect(try vault.names().isEmpty)
    #expect(!isFocused("Add key", in: frame(&screen)))
    // Left on the options chose the one before "everywhere": "on demand".
    press(&screen, .tab, .tab, .enter)
    #expect(try vault.scope(of: name("ARROW_KEY")) == .onDemand)
  }

  /// Settings over a state kept in memory; turning automatic updates on fails, as a stand-in
  /// for any change that can't be made.
  final class SavedSettings: Sendable {
    let state = Mutex(
      SettingsState(
        terminals: false, openAtLogin: false, automaticUpdates: false, clipboardSeconds: 45,
        shellReady: false, version: "0.3.2", newerVersion: "0.3.3", keyCount: 2))
    let changes = Mutex<[SettingsChange]>([])
    let exported = Mutex<[String]>([])
    /// What checking for updates finds.
    let available = Mutex<String?>(nil)
  }

  func screen(settings saved: SavedSettings) -> KeynookScreen {
    var screen = KeynookScreen(
      services: ScreenServices(
        vault: vault, copy: { _, _ in }, checks: { [] }, readFile: { _ in "" },
        settings: SettingsAccess(
          load: { saved.state.withLock { $0 } },
          apply: { change in
            saved.changes.withLock { $0.append(change) }
            try saved.state.withLock { state in
              switch change {
              case .terminals(let on): state.terminals = on
              case .openAtLogin(let on): state.openAtLogin = on
              case .automaticUpdates(let on):
                if on { throw KeynookError("Updates are off for this test.") }
              case .clipboardSeconds(let seconds): state.clipboardSeconds = seconds
              case .accent(let accent): state.accent = accent
              case .profile(let profile): state.profile = profile
              case .setupOffered, .updateOffered: break
              }
            }
          },
          checkForUpdate: { saved.available.withLock { $0 } }),
        export: { path in
          saved.exported.withLock { $0.append(path) }
          return 2
        }))
    screen.reload()
    return screen
  }

  @Test func settingsChangeAtOnceWithTheArrowsAndClicks() throws {
    let saved = SavedSettings()
    var screen = screen(settings: saved)
    saved.state.withLock { $0.openAtLogin = true }
    press(&screen, .character(","))
    var shown = text(&screen, height: 44)
    #expect(shown.contains("Terminals") && shown.contains("Clear clipboard after"))
    #expect(shown.contains("~/.zshrc is untouched."))
    saved.state.withLock { $0.openAtLogin = false }
    #expect(shown.contains("0.3.3 is out") && shown.contains("Update to 0.3.3…"))
    #expect(shown.contains("Uninstall Keynook…"))
    press(&screen, .left)
    #expect(saved.state.withLock { $0.terminals })
    #expect(text(&screen, height: 44).contains("Terminals on."))
    press(&screen, .down, .left)
    #expect(saved.state.withLock { $0.openAtLogin })
    // Profile everywhere, the clipboard and the accent sit between it and automatic updates.
    press(&screen, .down, .down, .down, .down, .left)
    shown = text(&screen, height: 44)
    #expect(shown.contains("Updates are off for this test."))
    #expect(shown.contains("Settings"))
    press(&screen, .up, .up, .right)
    #expect(saved.state.withLock { $0.clipboardSeconds } == 90)
    let drawn = frame(&screen, height: 44)
    let row = try #require(line("15 s", in: drawn))
    let column = try #require(drawn.lines[row].plain.range(of: "15 s")).lowerBound
    _ = screen.respond(
      to: .mouse(
        Mouse(
          .press,
          column: drawn.lines[row].plain.distance(
            from: drawn.lines[row].plain.startIndex, to: column), row: row)),
      on: drawn)
    #expect(saved.state.withLock { $0.clipboardSeconds } == 15)
    press(&screen, .escape)
    #expect(!text(&screen).contains("Clear clipboard after"))
  }

  @Test func settingsChecksForUpdatesAndOffersToInstallOne() throws {
    let saved = SavedSettings()
    saved.state.withLock { $0.newerVersion = nil }
    var screen = screen(settings: saved)
    // Up from the first row wraps to Uninstall; once more is Check for updates.
    press(&screen, .character(","), .up, .up)
    #expect(text(&screen, height: 44).contains("Asks GitHub whether"))
    press(&screen, .enter)
    #expect(text(&screen, height: 44).contains("Keynook 0.3.2 is the newest version."))
    saved.available.withLock { $0 = "0.4.0" }
    press(&screen, .enter)
    let offered = frame(&screen, height: 40)
    let shown = offered.lines.map(\.plain).joined(separator: "\n")
    #expect(
      shown.contains("Update available") && shown.contains("Keynook 0.4.0 is out. You have 0.3.2."))
    #expect(isFocused("Update now", in: offered))
    // Later goes back to settings.
    press(&screen, .left, .enter)
    #expect(text(&screen, height: 44).contains("Clear clipboard after"))
    press(&screen, .enter)
    let stillOpen = screen.handle(.enter)
    #expect(!stillOpen)
    #expect(screen.exit == .update("0.4.0"))
  }

  @Test func whatThePointerIsOverLightsUpAndTakesTheHand() throws {
    try addKeys("A_KEY", "B_KEY")
    var screen = screen()
    var shown = frame(&screen)
    let row = try #require(line("B_KEY", in: shown))
    _ = screen.respond(to: .mouse(Mouse(.move, column: 10, row: row)), on: shown)
    shown = frame(&screen)
    #expect(shown.pointer == .pointer)
    #expect(
      shown.lines[row].spans.contains { $0.text.contains("B_KEY") && $0.style.contains(.hovered) })
    #expect(
      !shown.lines.enumerated().contains {
        $0.offset != row && $0.element.spans.contains { $0.style.contains(.hovered) }
      })
    // The search box takes a text cursor; empty space, the plain pointer.
    let search = try #require(line("Search keys", in: shown))
    _ = screen.respond(to: .mouse(Mouse(.move, column: 6, row: search)), on: shown)
    #expect(frame(&screen).pointer == .text)
    _ = screen.respond(to: .mouse(Mouse(.move, column: 0, row: 0)), on: shown)
    shown = frame(&screen)
    #expect(shown.pointer == .default)
    #expect(!shown.lines.contains { $0.spans.contains { $0.style.contains(.hovered) } })
    // Moving never selects or copies.
    #expect(screen.selected?.name.rawValue == "A_KEY")
    #expect(copied.names.withLock { $0.isEmpty })
  }

  @Test func spaceOrARightClickOpensTheActionsOfAKey() throws {
    try addKeys("A_KEY", "B_KEY")
    var screen = screen()
    press(&screen, .character(" "))
    var shown = text(&screen)
    #expect(shown.contains("Copy the value") && shown.contains("Choose where it goes"))
    press(&screen, .down, .down, .enter)
    #expect(text(&screen).contains("A new value for A_KEY"))
    press(&screen, .escape)
    // A right click on B_KEY selects it and opens its actions; r renames.
    let drawn = frame(&screen)
    let row = try #require(line("B_KEY", in: drawn))
    _ = screen.respond(to: .mouse(Mouse(.press, button: 2, column: 10, row: row)), on: drawn)
    shown = text(&screen)
    #expect(shown.contains("╭─ B_KEY") && shown.contains("Rename it"))
    press(&screen, .character("r"))
    #expect(text(&screen).contains("New name for B_KEY"))
    press(&screen, .escape)
    // Clicking an action runs it.
    press(&screen, .character(" "))
    let menu = frame(&screen)
    let copy = try #require(line("Copy the value", in: menu))
    _ = screen.respond(to: .mouse(Mouse(.press, column: 40, row: copy)), on: menu)
    #expect(copied.names.withLock { Array($0) } == ["B_KEY"])
  }

  @Test func theWheelMovesThroughSettings() {
    let saved = SavedSettings()
    var screen = screen(settings: saved)
    press(&screen, .character(","))
    let shown = frame(&screen, height: 50)
    // Five rows down from Terminals is Automatic updates.
    for _ in 0..<5 {
      _ = screen.respond(to: .mouse(Mouse(.wheelDown, column: 40, row: 10)), on: shown)
    }
    press(&screen, .left)
    #expect(saved.state.withLock { $0.automaticUpdates } == false)
    #expect(text(&screen, height: 50).contains("Updates are off for this test."))
  }

  @Test func theAccentColourChangesAtOnceAndShowsItsChoices() throws {
    let saved = SavedSettings()
    var screen = screen(settings: saved)
    // Up from Terminals: Uninstall, Check for updates, Automatic updates, Accent colour.
    press(&screen, .character(","), .up, .up, .up, .up)
    let shown = frame(&screen, height: 50)
    let options = try #require(line("terminal", in: shown))
    #expect(shown.lines[options].spans.contains { $0.style.contains(.swatchViolet) })
    press(&screen, .right)
    #expect(saved.state.withLock { $0.accent } == .blue)
    #expect(screen.accent == .blue)
    #expect(text(&screen, height: 50).contains("Accent colour: blue."))
  }

  @Test func aProfileEverywhereIsOneSettingAndEverySettingFitsA24LineWindow() throws {
    let saved = SavedSettings()
    var screen = screen(settings: saved)
    press(&screen, .character(","))
    let shown = text(&screen, width: 80, height: 24)
    for title in ["Terminals", "Clear clipboard after", "Profile everywhere", "Accent colour"] {
      #expect(shown.contains(title))
    }
    #expect(shown.contains("Check for updates") || shown.contains("Update to"))
    #expect(shown.contains("Uninstall Keynook…"))
    press(&screen, .down, .down, .right, .right)
    #expect(saved.state.withLock { $0.profile } == "prod")
    let after = text(&screen, height: 44)
    #expect(after.contains("Profile prod on everywhere.") && after.contains("NAME_PROD"))
    press(&screen, .left, .left)
    #expect(saved.state.withLock { $0.profile } == nil)
  }

  @Test func aNewVersionOpensItsDialogOnceWhenTheScreenOpens() {
    let saved = SavedSettings()
    var screen = screen(settings: saved)
    screen.offerUpdate("0.3.3")
    #expect(saved.changes.withLock { $0 } == [.updateOffered("0.3.3")])
    #expect(text(&screen, height: 40).contains("Update available"))
    press(&screen, .escape)
    let shown = text(&screen)
    #expect(!shown.contains("Update available") && shown.contains("keynook update"))
    #expect(screen.exit == .quit)
  }

  @Test func theFirstOpenOffersToConnectTerminalsAndApps() {
    let saved = SavedSettings()
    var screen = screen(settings: saved)
    screen.offerSetup()
    let shown = text(&screen, height: 40)
    #expect(shown.contains("Set up Keynook") && shown.contains("[x] Terminals"))
    #expect(isFocused("Set up", in: frame(&screen, height: 40)))
    // Untick apps, then enter on Set up.
    press(&screen, .down, .down, .character(" "), .down, .down, .enter)
    #expect(saved.changes.withLock { $0 } == [.setupOffered, .terminals(true)])
    #expect(text(&screen).contains("New terminals get your keys."))

    // Unticking Terminals says what terminals still get through Apps.
    var unticked = self.screen(settings: SavedSettings())
    unticked.offerSetup()
    press(&unticked, .up, .up, .up, .character(" "))
    let explained = text(&unticked, height: 44)
    #expect(explained.contains("[ ] Terminals") && explained.contains("Leaves ~/.zshrc alone."))
    #expect(explained.contains("Terminal apps you open"))

    let later = SavedSettings()
    var declined = self.screen(settings: later)
    declined.offerSetup()
    press(&declined, .escape)
    #expect(later.changes.withLock { $0 } == [.setupOffered])
  }

  @Test func withNoKeysTheStarterOffersToImportThoseFoundInAStartupFile() throws {
    var screen = KeynookScreen(
      services: ScreenServices(
        vault: vault, copy: { _, _ in }, checks: { [] },
        readFile: { path in
          #expect(path == "/home/.zshrc")
          return "export OPENAI_API_KEY=sk-found-1234\nalias ll='ls -l'\n"
        },
        settings: SettingsAccess(
          load: { SavedSettings().state.withLock { $0 } }, apply: { _ in }),
        plainTextKeys: { [FoundKeys(file: "~/.zshrc", path: "/home/.zshrc", count: 1)] }))
    screen.reload()
    screen.offerSetup()
    press(&screen, .enter)
    // With no keys, the list itself offers the ways in, the keys found first.
    let shown = text(&screen, height: 40)
    #expect(shown.contains("No keys yet"))
    #expect(shown.contains("› Import the key in ~/.zshrc"))
    #expect(shown.contains("Import a .env, .json or .csv file") && shown.contains("Add a key"))
    press(&screen, .enter)
    #expect(try vault.names() == [name("OPENAI_API_KEY")])
    #expect(text(&screen).contains("Imported 1 key"))
    #expect(!text(&screen).contains("sk-found"))
  }

  @Test func uninstallAsksWithKeepFocusedAndOffersToExportFirst() {
    let saved = SavedSettings()
    var screen = screen(settings: saved)
    press(&screen, .character(","), .up, .enter)
    var shown = text(&screen, height: 40)
    #expect(shown.contains("Uninstall Keynook") && shown.contains("your 2 keys"))
    #expect(isFocused("Keep Keynook", in: frame(&screen, height: 40)))
    // Enter on Keep Keynook goes back to Settings.
    let kept = screen.handle(.enter)
    #expect(kept)
    #expect(text(&screen, height: 44).contains("Clear clipboard after"))
    press(&screen, .enter, .right, .enter)
    shown = text(&screen, height: 40)
    #expect(shown.contains("Export keys"))
    type(&screen, "~/keys.json")
    press(&screen, .enter)
    #expect(saved.exported.withLock { $0 } == ["~/keys.json"])
    #expect(isFocused("Uninstall", in: frame(&screen, height: 40)))
    let stillOpen = screen.handle(.enter)
    #expect(!stillOpen)
    #expect(screen.exit == .uninstall)
  }

  @Test func refusesABadOrTakenNameUnderItsField() throws {
    try addKeys("TAKEN_KEY")
    var screen = screen()
    press(&screen, .character("a"))
    type(&screen, "taken_key")
    press(&screen, .enter)
    var shown = frame(&screen)
    let error = try #require(line("× TAKEN_KEY is already in Keynook.", in: shown))
    #expect(try #require(line("Value", in: shown)) > error)
    press(&screen, .control("u"))
    type(&screen, "PATH")
    press(&screen, .control("s"))
    shown = frame(&screen)
    #expect(line("reserved", in: shown) != nil)
    press(&screen, .escape)
    #expect(try vault.names() == [name("TAKEN_KEY")])
    #expect(!text(&screen).contains("Add a key"))
  }

  @Test func renamesInADialog() throws {
    try addKeys("A_KEY", "OLD_KEY")
    var screen = screen()
    press(&screen, .down, .character("r"))
    let shown = frame(&screen)
    #expect(line("New name for OLD_KEY", in: shown) != nil)
    press(&screen, .wordLeft, .control("u"))
    type(&screen, "a-")
    press(&screen, .enter)
    #expect(text(&screen).contains("A_KEY is already in Keynook."))
    press(&screen, .control("u"))
    type(&screen, "new-")
    press(&screen, .enter)
    #expect(try vault.names() == [name("A_KEY"), name("NEW_KEY")])
    #expect(text(&screen).contains("Renamed OLD_KEY to NEW_KEY."))
  }

  @Test func givesAKeyANewValueWithoutShowingIt() throws {
    try addKeys("A_KEY")
    var screen = screen()
    press(&screen, .character("e"), .paste("new-value"))
    let shown = text(&screen)
    #expect(shown.contains("A new value for A_KEY") && shown.contains("•••••••••  9 characters"))
    #expect(!shown.contains("new-value"))
    press(&screen, .enter)
    #expect(try vault.value(of: name("A_KEY")) == secret("new-value"))
  }

  @Test func tabShowsValuesUntilPressedAgainAndAReopenedScreenHidesThem() throws {
    try addKeys("A_KEY", "B_KEY")
    var screen = screen()
    #expect(!text(&screen).contains("value-of"))
    press(&screen, .tab)
    let shown = text(&screen)
    #expect(shown.contains("value-of-A_KEY") && shown.contains("value-of-B_KEY"))
    #expect(shown.contains("tab hide values"))
    // A new value shows as soon as it's saved.
    press(&screen, .character("e"), .paste("changed"), .enter)
    #expect(text(&screen).contains("changed"))
    press(&screen, .tab)
    let hidden = text(&screen)
    #expect(!hidden.contains("value-of") && !hidden.contains("changed"))
    #expect(hidden.contains("tab show values"))
    press(&screen, .tab)
    var reopened = self.screen()
    #expect(!text(&reopened).contains("value-of"))
  }

  @Test func choosesTheScopeAndMarksTheCurrentOne() throws {
    try addKeys("A_KEY")
    var screen = screen()
    press(&screen, .character("s"))
    let shown = text(&screen)
    #expect(shown.contains("Where should A_KEY go?") && shown.contains("everywhere  now"))
    press(&screen, .character("3"), .enter)
    #expect(try vault.scope(of: name("A_KEY")) == .onDemand)
    #expect(text(&screen).contains("on demand"))
  }

  @Test func asksBeforeDeletingWithKeepFocused() throws {
    try addKeys("A_KEY")
    var screen = screen()
    press(&screen, .character("d"), .character("n"))
    #expect(try vault.names() == [name("A_KEY")])
    press(&screen, .character("d"))
    let shown = frame(&screen)
    #expect(line("Delete A_KEY?", in: shown) != nil)
    #expect(
      shown.lines.contains {
        $0.spans.contains { $0.text == " Keep it " && $0.style.contains(.focused) }
      })
    press(&screen, .enter)
    #expect(try vault.names() == [name("A_KEY")])
    press(&screen, .character("d"), .right, .enter)
    #expect(try vault.names().isEmpty)
    #expect(text(&screen).contains("Deleted A_KEY."))
  }

  @Test func clicksSelectAndADoubleClickCopies() throws {
    try addKeys("A_KEY", "B_KEY")
    var screen = screen()
    var shown = frame(&screen)
    let row = try #require(line("B_KEY", in: shown))
    let press = Key.mouse(Mouse(.press, column: 8, row: row))
    _ = screen.respond(to: press, on: shown)
    #expect(screen.selected?.name == name("B_KEY"))
    #expect(copied.names.withLock { $0.isEmpty })
    clock.advance(0.2)
    _ = screen.respond(to: press, on: shown)
    #expect(copied.names.withLock { Array($0) } == ["B_KEY"])
    // A slow second click only selects.
    clock.advance(5)
    shown = frame(&screen)
    _ = screen.respond(to: press, on: shown)
    clock.advance(1)
    _ = screen.respond(to: press, on: shown)
    #expect(copied.names.withLock { $0.count } == 1)
    // A click on the search box starts a search.
    let search = try #require(line("Search keys", in: shown))
    _ = screen.respond(to: .mouse(Mouse(.press, column: 6, row: search)), on: shown)
    type(&screen, "A_")
    #expect(text(&screen).contains("1 of 2 keys"))
  }

  @Test func hintsAndButtonsCanBeClickedAndAClickOutsideClosesADialog() throws {
    try addKeys("A_KEY")
    var screen = screen()
    // Wide enough that the footer keeps the where-it-goes hint.
    var shown = frame(&screen, width: 140)
    // The hints run along the bottom, under the panels' border.
    let hintRow = try #require(line("s where", in: shown))
    #expect(hintRow == 29)
    #expect(shown.lines[hintRow - 1].plain.hasPrefix("╰"))
    #expect(shown.lines[hintRow].plain.hasPrefix(" ⏎ copy"))
    let footer = shown.lines[hintRow].plain
    let scope = try #require(footer.range(of: "s where"))
    let column = footer.distance(from: footer.startIndex, to: scope.lowerBound)
    _ = screen.respond(to: .mouse(Mouse(.press, column: column, row: hintRow)), on: shown)
    shown = frame(&screen, width: 140)
    let option = try #require(line("on demand", in: shown))
    let optionColumn = try #require(shown.lines[option].plain.range(of: "on demand")).lowerBound
    _ = screen.respond(
      to: .mouse(
        Mouse(
          .press,
          column: shown.lines[option].plain.distance(
            from: shown.lines[option].plain.startIndex, to: optionColumn), row: option)),
      on: shown)
    shown = frame(&screen, width: 140)
    let save = try #require(line(" Save ", in: shown))
    let saveColumn = try #require(shown.lines[save].plain.range(of: " Save ")).lowerBound
    _ = screen.respond(
      to: .mouse(
        Mouse(
          .press,
          column: shown.lines[save].plain.distance(
            from: shown.lines[save].plain.startIndex, to: saveColumn) + 1, row: save)),
      on: shown)
    #expect(try vault.scope(of: name("A_KEY")) == .onDemand)
    press(&screen, .character("s"))
    shown = frame(&screen, width: 140)
    _ = screen.respond(to: .mouse(Mouse(.press, column: 0, row: 0)), on: shown)
    #expect(!text(&screen).contains("Where should"))
  }

  @Test func escapeNeverQuitsButQAndControlCDo() {
    var screen = screen()
    let afterEscape = screen.handle(.escape)
    let afterSecondEscape = screen.handle(.escape)
    let afterQ = screen.handle(.character("q"))
    let afterControlC = screen.handle(.control("c"))
    #expect(afterEscape && afterSecondEscape)
    #expect(!afterQ && !afterControlC)
  }

  @Test func newsFadesButAProblemStaysUntilTheNextKey() throws {
    try addKeys("A_KEY", "FAIL_KEY")
    var screen = screen()
    press(&screen, .enter)
    #expect(text(&screen).contains("Copied A_KEY."))
    clock.advance(6)
    #expect(!text(&screen).contains("Copied A_KEY."))
    press(&screen, .down, .enter)
    clock.advance(600)
    #expect(text(&screen).contains("× The clipboard is busy."))
    press(&screen, .up)
    #expect(!text(&screen).contains("clipboard is busy"))
  }

  @Test func importsAFileAndShowsTheChecks() throws {
    var screen = screen(file: "ONE_KEY=one\nTWO_KEY='two'\nHOME_DIR=$HOME\n")
    press(&screen, .character("i"))
    type(&screen, ".env")
    #expect(text(&screen).contains("Import keys"))
    press(&screen, .enter)
    #expect(try vault.names() == [name("ONE_KEY"), name("TWO_KEY")])
    #expect(text(&screen).contains("Imported 2 keys, 1 skipped"))
    press(&screen, .character("c"))
    #expect(text(&screen).contains("Every key has a value."))
    press(&screen, .escape)
    #expect(text(&screen).contains("ONE_KEY"))
  }

  @Test func aFileThatCantBeReadIsExplainedInTheDialog() throws {
    var screen = screen(file: nil)
    press(&screen, .character("i"))
    type(&screen, "missing.env")
    press(&screen, .enter)
    let shown = text(&screen)
    #expect(shown.contains("Import keys") && shown.contains("× Couldn't read missing.env."))
  }

  @Test(arguments: [(30, 8), (60, 14), (80, 24), (120, 40)])
  func neverDrawsWiderOrTallerThanTheWindow(_ size: (Int, Int)) throws {
    for index in 0..<30 {
      _ = try vault.add(
        name("A_VERY_LONG_KEY_NAME_FOR_TESTING_\(index)"),
        value: secret(String(repeating: "v", count: 40)))
    }
    var screen = screen()
    for keys in [
      [Key.end], [.character("s")], [.escape, .character("d")], [.escape, .character("a")],
      [.escape, .character("?")],
    ] {
      press(&screen, keys)
      let shown = frame(&screen, width: size.0, height: size.1)
      #expect(shown.lines.count == size.1)
      #expect(shown.lines.allSatisfy { $0.width <= size.0 })
    }
    press(&screen, .escape, .end)
    let shown = frame(&screen, width: size.0, height: size.1)
    // The selection, on the last key, stays on screen.
    #expect(shown.lines.contains { $0.spans.contains { $0.style.contains(.selected) } })
  }

  /// A screen in a project with dev and prod, the profile chosen for its folder, recording the
  /// switches the profile dialog asks for.
  final class Switches: Sendable {
    let made = Mutex<[String]>([])
  }

  func screen(profile: ProfileView, switches: Switches = Switches()) -> KeynookScreen {
    var screen = KeynookScreen(
      services: ScreenServices(
        vault: vault, copy: { name, _ in self.copied.names.withLock { $0.append(name.rawValue) } },
        checks: { [] }, readFile: { _ in "" },
        profile: { profile },
        switchProfile: { chosen, reach in
          switches.made.withLock { $0.append("\(chosen?.name ?? "none") \(reach)") }
          return "Switched."
        },
        importSuggestions: { typed in [".env", ".env.local"].filter { $0.hasPrefix(typed) } }))
    screen.reload()
    return screen
  }

  let demoShop = ProfileView(
    profile: .dev, source: .folder, project: "demo-shop", profiles: [.dev, .prod],
    uses: [name("DATABASE_URL")])

  @Test func profileKeysSitUnderTheirNameWithTheOneInUseMarked() throws {
    try addKeys(
      "STRIPE_KEY", "STRIPE_KEY_DEV", "STRIPE_KEY_PROD", "DATABASE_URL_DEV", "DATABASE_URL_PROD")
    var screen = screen(profile: demoShop)
    let shown = text(&screen)
    let lines = shown.split(separator: "\n").map(String.init)
    let stripe = try #require(lines.firstIndex { $0.contains("▾STRIPE_KEY ") })
    #expect(lines[stripe + 1].contains("├─  dev  _DEV") && lines[stripe + 1].contains("◆ in use"))
    #expect(lines[stripe + 2].contains("└─  prod  _PROD") && !lines[stripe + 2].contains("in use"))
    // A name with only profile keys still heads them.
    #expect(lines.contains { $0.contains("▾DATABASE_URL ") && $0.contains("2 profiles") })
    // Left folds a name's profile keys away; right brings them back. (80 columns: no detail.)
    func devLines() -> Int {
      text(&screen, width: 80).split(separator: "\n").filter { $0.contains("dev  _DEV") }.count
    }
    press(&screen, .left)
    #expect(devLines() == 1)
    #expect(text(&screen, width: 80).contains("▸STRIPE_KEY"))
    press(&screen, .right)
    #expect(devLines() == 2)
    // On a name without a key of its own, enter folds too.
    press(&screen, .down, .down, .down, .enter)
    #expect(text(&screen, width: 80).contains("▸DATABASE_URL") && devLines() == 1)
  }

  @Test func theHeaderNamesTheProfileAndProdTintsIt() throws {
    try addKeys("A_KEY")
    var screen = screen(profile: demoShop)
    var header = frame(&screen).lines[0]
    #expect(header.plain.contains("keynook") && header.plain.contains("◆ dev"))
    #expect(header.plain.contains("this folder") && header.plain.contains("in demo-shop"))
    #expect(!header.spans.contains { $0.style.contains(.prodBar) })
    screen = self.screen(
      profile: ProfileView(profile: .prod, source: .everywhere, profiles: [.dev, .prod]))
    header = frame(&screen).lines[0]
    #expect(header.plain.contains("◆ PROD") && header.plain.contains("everywhere"))
    #expect(header.spans.contains { $0.style.contains(.prodBar) })
  }

  @Test func theProfileDialogSwitchesTheFolderOrEverywhere() throws {
    try addKeys("STRIPE_KEY_DEV", "STRIPE_KEY_PROD")
    let switches = Switches()
    var screen = screen(profile: demoShop, switches: switches)
    press(&screen, .character("P"))
    var shown = text(&screen)
    #expect(
      shown.contains("Profile") && shown.contains("this folder") && shown.contains("everywhere"))
    // On dev now; right picks prod, and the dialog says which names change.
    press(&screen, .right)
    shown = text(&screen)
    #expect(shown.contains("STRIPE_KEY") && shown.contains("_DEV → _PROD"))
    #expect(shown.contains("Switch to prod"))
    press(&screen, .enter)
    #expect(switches.made.withLock { $0 } == ["prod folder"])
    #expect(text(&screen).contains("Switched."))
    // Down to Where, right to everywhere, left on the profile to none.
    press(&screen, .character("P"), .down, .right, .up, .left, .enter)
    #expect(switches.made.withLock { $0 } == ["prod folder", "none everywhere"])
  }

  @Test func commandsFindActionsAndKeysByName() throws {
    try addKeys("OPENAI_API_KEY", "GH_TOKEN")
    var screen = screen(profile: ProfileView())
    press(&screen, .control("k"))
    #expect(text(&screen).contains("Commands") && text(&screen).contains("Add a key"))
    type(&screen, "gh_t")
    let shown = text(&screen)
    #expect(shown.contains("Copy GH_TOKEN") && !shown.contains("Add a key"))
    press(&screen, .enter)
    #expect(copied.names.withLock { Array($0) } == ["GH_TOKEN"])
    press(&screen, .control("k"))
    type(&screen, "import")
    press(&screen, .enter)
    #expect(text(&screen).contains("Import keys"))
  }

  @Test func addingForAProfileSavesItsKey() throws {
    var screen = screen(profile: demoShop)
    press(&screen, .character("a"))
    type(&screen, "api-key")
    press(&screen, .tab, .paste("value"), .tab, .tab)
    #expect(text(&screen).contains("Saved as API_KEY."))
    press(&screen, .right, .right)
    #expect(text(&screen).contains("Saved as API_KEY_PROD: fills API_KEY when prod is on."))
    press(&screen, .control("s"))
    #expect(try vault.names() == [name("API_KEY_PROD")])
  }

  @Test func aWideScreenShowsTheKeyBesideTheListUnlessValuesShow() throws {
    try addKeys("DATABASE_URL_DEV", "DATABASE_URL_PROD")
    var screen = screen(profile: demoShop)
    var shown = text(&screen, width: 160)
    #expect(shown.contains("╭─ DATABASE_URL ") && shown.contains("Profiles"))
    #expect(shown.contains("DATABASE_URL gets the dev value in this folder."))
    #expect(shown.contains("Used by") && shown.contains("demo-shop"))
    // Narrow, the panel goes; values shown, the list takes the width.
    #expect(!text(&screen, width: 90).contains("Used by"))
    press(&screen, .tab)
    shown = text(&screen, width: 120)
    #expect(!shown.contains("Used by") && shown.contains("values shown"))
  }

  @Test func aDialogDimsTheScreenAndCastsAShadow() throws {
    try addKeys("A_KEY")
    var screen = screen()
    press(&screen, .character("d"))
    let shown = frame(&screen)
    let title = try #require(line("Delete A_KEY?", in: shown))
    #expect(shown.lines[title].spans.contains { $0.style.contains(.raised) })
    #expect(shown.lines[0].spans.allSatisfy { $0.style.contains(.scrim) })
    #expect(shown.lines.contains { $0.spans.contains { $0.style.contains(.shadow) } })
    // The hints still work and aren't dimmed.
    #expect(!shown.lines[29].spans.contains { $0.style.contains(.scrim) })
  }

  @Test func tabCompletesTheFileToImport() {
    var screen = screen(profile: ProfileView())
    press(&screen, .character("i"))
    type(&screen, ".env.")
    #expect(text(&screen).contains(".env.local"))
    press(&screen, .tab)
    #expect(text(&screen).contains(" .env.local "))
  }

  @Test func theAddDialogKeepsItsButtonsInAShortWindow() {
    var screen = screen()
    press(&screen, .character("a"))
    #expect(text(&screen, width: 80, height: 24).contains("Add key"))
  }
}
