import Foundation
import Testing

@testable import KeynookCore

@Suite struct ShellSetupTests {
  let directory: TemporaryDirectory
  let setup: ShellSetup

  init() throws {
    directory = try TemporaryDirectory()
    setup =
      ShellSetup.all(
        home: directory.url, configDirectory: directory.url.appending(path: ".config/keynook"),
        variables: [:])[0]
  }

  func read(_ url: URL) throws -> String { try String(contentsOf: url, encoding: .utf8) }

  @Test func addsOneMarkedLineThatLoadsKeynooksOwnFile() throws {
    let original = "export PATH=/usr/bin\nalias ll='ls -l'\n"
    try original.write(to: setup.file, atomically: true, encoding: .utf8)
    try setup.install(executable: "/opt/homebrew/bin/keynook", version: "1.0.0")
    try setup.install(executable: "/opt/homebrew/bin/keynook", version: "1.0.0")
    let text = try read(setup.file)
    #expect(text.components(separatedBy: ShellSetup.begin).count == 2)
    #expect(
      text.contains("[ -r ~/.config/keynook/shell.zsh ] && source ~/.config/keynook/shell.zsh"))
    #expect(setup.isInstalled)
    let script = try read(setup.script)
    #expect(script.hasPrefix("# Keynook 1.0.0 for zsh."))
    #expect(script.contains("/opt/homebrew/bin/keynook"))
    try setup.uninstall()
    #expect(try read(setup.file) == original)
    #expect(!FileManager.default.fileExists(atPath: setup.script.path(percentEncoded: false)))
    #expect(!setup.isInstalled)
  }

  @Test func writesThroughASymlinkAndKeepsPermissions() throws {
    let real = directory.url.appending(path: "dotfiles/zshrc")
    try FileManager.default.createDirectory(
      at: real.deletingLastPathComponent(), withIntermediateDirectories: true)
    try "# mine\n".write(to: real, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes(
      [.posixPermissions: 0o640], ofItemAtPath: real.path(percentEncoded: false))
    try FileManager.default.createSymbolicLink(at: setup.file, withDestinationURL: real)
    try setup.install(executable: "/usr/local/bin/keynook", version: "1.0.0")
    let link = try FileManager.default.destinationOfSymbolicLink(
      atPath: setup.file.path(percentEncoded: false))
    #expect(link == real.path(percentEncoded: false))
    #expect(try read(real).contains(ShellSetup.begin))
    let mode =
      try FileManager.default.attributesOfItem(atPath: real.path(percentEncoded: false))[
        .posixPermissions] as? Int
    #expect(mode == 0o640)
  }

  @Test func refreshesItsFileAfterAnUpgradeOnly() throws {
    try setup.install(executable: "/opt/homebrew/bin/keynook", version: "1.0.0")
    setup.refresh(executable: "/opt/homebrew/bin/keynook", version: "1.1.0")
    #expect(try read(setup.script).hasPrefix("# Keynook 1.1.0 for zsh."))
    try setup.uninstall()
    setup.refresh(executable: "/opt/homebrew/bin/keynook", version: "1.2.0")
    #expect(!FileManager.default.fileExists(atPath: setup.script.path(percentEncoded: false)))
  }

  @Test func seesAHandWrittenLineAndRemovesOnlyTheDocumentedOne() throws {
    try "eval \"$(keynook init zsh)\"\n".write(to: setup.file, atomically: true, encoding: .utf8)
    #expect(setup.isInstalled)
    try setup.install(executable: "/opt/homebrew/bin/keynook", version: "1.0.0")
    #expect(!(try read(setup.file)).contains(ShellSetup.begin))
    #expect(try setup.uninstall())
    #expect(!setup.isInstalled)
    try "eval \"$(/opt/keynook init zsh)\" # mine\n".write(
      to: setup.file, atomically: true, encoding: .utf8)
    #expect(try !setup.uninstall())
    #expect(ShellSetup.handWrittenLines(in: try read(setup.file)).count == 1)
  }

  @Test func startsAMissingStartupFile() throws {
    try setup.install(executable: "/opt/homebrew/bin/keynook", version: "1.0.0")
    #expect(try read(setup.file).hasPrefix(ShellSetup.begin))
  }
}

@Suite struct KeyFileTests {
  let entries = [
    (name: name("PLAIN_KEY"), value: secret("sk-123")),
    (name: name("ODD_KEY"), value: secret("a,b \"c\" #not-a-comment $HOME 'x'")),
  ]

  @Test func picksTheFormatFromTheExtension() {
    #expect(KeyFileFormat.of(path: "keys.JSON") == .json)
    #expect(KeyFileFormat.of(path: "~/Desktop/keys.csv") == .csv)
    #expect(KeyFileFormat.of(path: ".env.local") == .dotenv)
    #expect(KeyFileFormat.of(path: "~/.zshrc") == .dotenv)
  }

  @Test(arguments: KeyFileFormat.allCases)
  func readsBackWhatItWrites(_ format: KeyFileFormat) {
    let lines = format.parse(format.render(entries))
    let read = Dictionary(
      lines.compactMap { line -> (String, String)? in
        guard let name = line.name, case .value(let value) = line.content else { return nil }
        return (name, value)
      }, uniquingKeysWith: { first, _ in first })
    #expect(read == ["PLAIN_KEY": "sk-123", "ODD_KEY": "a,b \"c\" #not-a-comment $HOME 'x'"])
  }

  @Test func readsTheJSONShapesToolsWrite() {
    let list = KeyFileFormat.json.parse(
      #"[{"key": "A_KEY", "value": "1"}, {"name": "B_KEY", "value": 2}]"#)
    #expect(list.first == Dotenv.Line(number: 1, name: "A_KEY", content: .value("1")))
    #expect(list.last?.content == .unreadable("no text value"))
    let wrapped = KeyFileFormat.json.parse(#"{"keys": [{"name": "C_KEY", "value": "3"}]}"#)
    #expect(wrapped == [Dotenv.Line(number: 1, name: "C_KEY", content: .value("3"))])
    #expect(KeyFileFormat.json.parse("not json").first?.content == .unreadable("not valid JSON"))
  }

  @Test func readsCSVWithOrWithoutAHeader() {
    let headed = KeyFileFormat.csv.parse("Title,Value,Name\r\nGitHub,\"gh,1\",GH_TOKEN\r\n")
    #expect(headed == [Dotenv.Line(number: 2, name: "GH_TOKEN", content: .value("gh,1"))])
    let bare = KeyFileFormat.csv.parse("A_KEY,1\nB_KEY\n")
    #expect(bare.first == Dotenv.Line(number: 1, name: "A_KEY", content: .value("1")))
    #expect(bare.last?.content == .unreadable("no value column"))
  }
}
