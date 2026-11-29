import Foundation
import Testing

@testable import KeynookCore

@Suite struct UpdateTests {
  func payload(tag: String, assets: [String], prerelease: Bool = false) -> Data {
    let list = assets.map {
      #"{"name": "\#($0)", "browser_download_url": "https://github.com/tyldra/keynook/releases/download/\#(tag)/\#($0)"}"#
    }.joined(separator: ",")
    return Data(
      #"{"tag_name": "\#(tag)", "draft": false, "prerelease": \#(prerelease), "assets": [\#(list)]}"#
        .utf8)
  }

  @Test func readsTheLatestReleaseAndItsAssets() throws {
    let release = try #require(
      Release.parse(
        payload(
          tag: "v0.3.0",
          assets: ["keynook-0.3.0-macos.tar.gz", "keynook-0.3.0-macos.tar.gz.sha256", "keynook.rb"])
      ))
    #expect(release.version == "0.3.0")
    #expect(release.archive.lastPathComponent == "keynook-0.3.0-macos.tar.gz")
    #expect(release.checksum.lastPathComponent == "keynook-0.3.0-macos.tar.gz.sha256")
  }

  @Test func ignoresReleasesItCantInstall() {
    #expect(Release.parse(payload(tag: "v0.3.0", assets: ["keynook-0.3.0-macos.tar.gz"])) == nil)
    #expect(Release.parse(payload(tag: "v0.3.0-beta.1", assets: [])) == nil)
    #expect(
      Release.parse(
        payload(
          tag: "v0.3.0",
          assets: ["keynook-0.3.0-macos.tar.gz", "keynook-0.3.0-macos.tar.gz.sha256"],
          prerelease: true)) == nil)
    #expect(Release.parse(Data("not json".utf8)) == nil)
    let elsewhere = Data(
      #"{"tag_name": "v0.3.0", "assets": [{"name": "keynook-0.3.0-macos.tar.gz", "browser_download_url": "https://example.com/a"}, {"name": "keynook-0.3.0-macos.tar.gz.sha256", "browser_download_url": "https://example.com/b"}]}"#
        .utf8)
    #expect(Release.parse(elsewhere) == nil)
  }

  @Test func comparesVersionsPartByPart() {
    #expect(Release.isNewer("0.10.0", than: "0.9.9"))
    #expect(Release.isNewer("1.0.0", than: "0.99.0"))
    #expect(!Release.isNewer("0.2.0", than: "0.2.0"))
    #expect(!Release.isNewer("0.1.9", than: "0.2.0"))
    #expect(!Release.isNewer("0.3", than: "0.2.0"))
  }

  @Test func tellsHomebrewFromAHandInstall() throws {
    let directory = try TemporaryDirectory()
    let cellar = directory.url.appending(path: "Cellar/keynook/0.2.0/bin")
    try FileManager.default.createDirectory(at: cellar, withIntermediateDirectories: true)
    try Data().write(to: cellar.appending(path: "keynook"))
    let bin = directory.url.appending(path: "bin")
    try FileManager.default.createDirectory(at: bin, withIntermediateDirectories: true)
    try FileManager.default.createSymbolicLink(
      at: bin.appending(path: "keynook"), withDestinationURL: cellar.appending(path: "keynook"))
    // The temporary folder sits under a symbolic link (/var), so compare its own name only.
    guard case .homebrew(let brew) = Installation.of(executable: bin.appending(path: "keynook"))
    else {
      Issue.record("Not recognised as a Homebrew install")
      return
    }
    #expect(brew.hasSuffix(directory.url.lastPathComponent + "/bin/brew"))
    let manual = directory.url.appending(path: "local/keynook")
    #expect(Installation.of(executable: manual) == .manual(manual.resolvingSymlinksInPath()))
  }

  @Test func remembersItsStateAndReadsOlderFiles() throws {
    let directory = try TemporaryDirectory()
    let store = UpdateStore(directory: directory.url)
    #expect(store.load() == UpdateState())
    let state = UpdateState(
      checked: Date(timeIntervalSince1970: 1_800_000_000), latest: "0.3.0", automatic: true,
      offered: "0.3.0")
    try store.save(state)
    #expect(store.load() == state)
    let mode =
      try FileManager.default.attributesOfItem(atPath: store.file.path(percentEncoded: false))[
        .posixPermissions] as? Int
    #expect(mode == 0o600)
    try Data(#"{"latest": "0.4.0"}"#.utf8).write(to: store.file)
    #expect(store.load() == UpdateState(latest: "0.4.0"))
  }

  /// Automatic updates are on unless someone chose off; files from before 0.4.1 saved off
  /// without anyone choosing it.
  @Test func automaticUpdatesAreOnUnlessChosenOff() throws {
    let directory = try TemporaryDirectory()
    let store = UpdateStore(directory: directory.url)
    #expect(store.load().automatic)
    try Data(#"{"automatic": false}"#.utf8).write(to: store.file)
    #expect(store.load().automatic)
    try store.save(UpdateState(automatic: false, automaticChosen: true))
    #expect(!store.load().automatic)
  }
}
