import CryptoKit
import Foundation
import Testing

@testable import KeynookCore

@Suite struct RemoteConfigTests {
  let now = Date(timeIntervalSince1970: 1_800_000_000)

  func context(
    version: String = "0.3.1", taps: Set<String> = [], from: String? = nil, homebrew: Bool = true
  ) -> RemoteConfig.Context {
    RemoteConfig.Context(
      version: version, taps: taps, installedFrom: from, homebrew: homebrew, now: now)
  }

  func item(
    _ id: String, _ placement: RemoteConfig.Item.Placement = .prompt,
    dismissal: RemoteConfig.Item.Dismissal? = nil, when: RemoteConfig.Conditions? = nil,
    until: Date? = nil
  ) -> RemoteConfig.Item {
    RemoteConfig.Item(
      id: id, placement: placement, title: id, body: "", dismissal: dismissal, when: when,
      until: until)
  }

  @Test func showsAMessageOnlyWhereItsConditionsHold() {
    let config = RemoteConfig(items: [
      item("old", when: .init(below: "0.4.0")),
      item("new", when: .init(atLeast: "0.4.0")),
      item("by-hand", when: .init(homebrew: false)),
      item("old-tap", when: .init(installedFrom: "tyldra-org/tools", homebrew: true)),
      item("tapped", when: .init(tapped: "tyldra/tools")),
      item("expired", until: Date(timeIntervalSince1970: 1_700_000_000)),
      item("banner", .banner),
    ])
    #expect(config.items(for: context(), placement: .prompt).map(\.id) == ["old"])
    #expect(
      config.items(for: context(version: "0.4.0", homebrew: false), placement: .prompt).map(\.id)
        == ["new", "by-hand"])
    #expect(
      config.items(
        for: context(taps: ["tyldra/tools"], from: "tyldra-org/tools"), placement: .prompt
      ).map(\.id) == ["old", "old-tap", "tapped"])
    #expect(config.items(for: context()).map(\.id) == ["old", "banner"])
  }

  @Test func showsALaterMessageDailyAndADoneMessageOnce() {
    let later = item("later", dismissal: .later)
    let once = item("once", dismissal: .done)
    var state = UpdateState()
    #expect(state.due([later, once], now: now).map(\.id) == ["later", "once"])
    state.shown = ["later": now, "once": now]
    #expect(state.due([later, once], now: now.addingTimeInterval(60 * 60)).isEmpty)
    #expect(
      state.due([later, once], now: now.addingTimeInterval(25 * 60 * 60)).map(\.id) == ["later"])
  }

  @Test func flagsAndValuesFallBackToTheBuiltInDefault() {
    let config = RemoteConfig(
      items: [],
      flags: ["fast": .init(on: true, when: .init(atLeast: "0.4.0")), "off": .init(on: false)],
      values: ["interval": .init(number: 30)])
    #expect(!config.flag("fast", default: false, context: context()))
    #expect(config.flag("fast", default: false, context: context(version: "0.4.1")))
    #expect(!config.flag("off", default: true, context: context()))
    #expect(config.flag("missing", default: true, context: context()))
    #expect(config.value("interval", default: 5, context: context()) == 30)
    #expect(config.value("missing", default: 5, context: context()) == 5)
  }

  @Test func usesOnlyAFileItsKeySigned() throws {
    let key = Curve25519.Signing.PrivateKey()
    let publicKey = key.publicKey.rawRepresentation.base64EncodedString()
    let data = Data(
      #"{"items": [{"id": "a", "placement": "prompt", "title": "Hi", "body": "There"}]}"#.utf8)
    let signature = Data(try key.signature(for: data).base64EncodedString().utf8)
    #expect(
      RemoteConfigFeed.verify(data, signature: signature, key: publicKey)?.items.first?.id == "a")
    var changed = data
    changed[changed.startIndex] = UInt8(ascii: " ")
    #expect(RemoteConfigFeed.verify(changed, signature: signature, key: publicKey) == nil)
    let other = Curve25519.Signing.PrivateKey().publicKey.rawRepresentation.base64EncodedString()
    #expect(RemoteConfigFeed.verify(data, signature: signature, key: other) == nil)
  }

  @Test func keepsAVerifiedCopyPrivate() throws {
    let directory = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: directory) }
    let key = Curve25519.Signing.PrivateKey()
    let data = Data(#"{"items": []}"#.utf8)
    let signature = Data(try key.signature(for: data).base64EncodedString().utf8)
    try RemoteConfigFeed.save(data, signature: signature, in: directory)
    let file = directory.appending(path: "remote/app.json").path(percentEncoded: false)
    let mode = try FileManager.default.attributesOfItem(atPath: file)[.posixPermissions] as? Int
    #expect(mode == 0o600)
    // Signed with another key than keynook's: not used.
    #expect(RemoteConfigFeed.cached(in: directory) == nil)
  }

  @Test func showsCommandsAndOnlyWebLinks() {
    var message = item("a")
    message.commands = ["brew untap old/tap"]
    message.link = URL(string: "file:///etc/passwd")
    #expect(message.lines == ["a. ", "  brew untap old/tap"])
    message.link = URL(string: "https://github.com/tyldra/keynook")
    #expect(message.lines.last == "  https://github.com/tyldra/keynook")
  }

  @Test func readsTheTapFromAHomebrewReceipt() {
    let receipt = Data(#"{"source": {"tap": "tyldra/tools", "spec": "stable"}}"#.utf8)
    #expect(RemoteConfigFeed.tap(inReceipt: receipt) == "tyldra/tools")
    #expect(RemoteConfigFeed.tap(inReceipt: Data("{}".utf8)) == nil)
  }

  /// Homebrew refuses to bottle a formula whose binary contains its own prefix, so no source
  /// file may write one out.
  @Test func namesNoHomebrewPrefix() throws {
    let root = URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
      .deletingLastPathComponent().appending(path: "Sources")
    let files = FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil)
    var offenders: [String] = []
    while let file = files?.nextObject() as? URL {
      guard file.pathExtension == "swift" else { continue }
      let text = try String(contentsOf: file, encoding: .utf8)
      for prefix in ["/opt/" + "homebrew", "/usr/local/" + "Homebrew", "/usr/local/" + "Cellar"]
      where text.contains(prefix) {
        offenders.append(file.lastPathComponent + ": " + prefix)
      }
    }
    #expect(offenders.isEmpty)
  }

  @Test func readsTapsUnderEitherHomebrewLayout() throws {
    let prefix = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: prefix) }
    for path in ["Library/Taps/tyldra/homebrew-tools", "Homebrew/Library/Taps/old/homebrew-tap"] {
      try FileManager.default.createDirectory(
        at: prefix.appending(path: path), withIntermediateDirectories: true)
    }
    #expect(RemoteConfigFeed.installedTaps(prefix: prefix) == ["tyldra/tools", "old/tap"])
  }

  /// The file keynook downloads is signed with the key it carries, so a change to it can't reach
  /// main unsigned.
  @Test func repositoryFileIsSigned() throws {
    let root = URL(filePath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
      .deletingLastPathComponent()
    let data = try Data(contentsOf: root.appending(path: "feed/app.json"))
    let signature = try Data(contentsOf: root.appending(path: "feed/app.json.sig"))
    #expect(RemoteConfigFeed.verify(data, signature: signature) != nil)
  }
}
