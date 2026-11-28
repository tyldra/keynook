import Foundation
import Testing

@testable import KeynookCore

@Suite struct RegistryTests {
  @Test func aMissingFileIsAnEmptyRegistry() throws {
    let directory = try TemporaryDirectory()
    let registry = Registry(file: directory.url.appending(path: "keys"))
    #expect(try registry.load() == Registry.Contents(entries: [], problems: []))
  }

  @Test func parseSkipsCommentsAndDuplicatesAndReportsBadLines() {
    let contents = Registry.parse("# header\n\nGH_TOKEN\n  EXA_API_KEY \nGH_TOKEN\ngh-token\n")
    #expect(contents.names == [name("GH_TOKEN"), name("EXA_API_KEY")])
    #expect(contents.problems.map(\.line) == [6])
  }

  @Test func updateSavesInOrderAndCreatesTheFolderPrivately() throws {
    let directory = try TemporaryDirectory()
    let file = directory.url.appending(path: "config/keys")
    let registry = Registry(file: file)
    try registry.update { $0 += [Registry.Entry(name("B_KEY")), Registry.Entry(name("A_KEY"))] }
    #expect(try registry.load().names == [name("B_KEY"), name("A_KEY")])
    let manager = FileManager.default
    let folder = try manager.attributesOfItem(
      atPath: file.deletingLastPathComponent().path(percentEncoded: false))
    let saved = try manager.attributesOfItem(atPath: file.path(percentEncoded: false))
    #expect(folder[.posixPermissions] as? Int == 0o700)
    #expect(saved[.posixPermissions] as? Int == 0o600)
  }

  @Test func updateTightensAFolderOthersCanRead() throws {
    let directory = try TemporaryDirectory()
    let folder = directory.url.appending(path: "config")
    let manager = FileManager.default
    try manager.createDirectory(
      at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o755])
    try Registry(file: folder.appending(path: "keys")).update {
      $0 += [Registry.Entry(name("A_KEY"))]
    }
    let mode =
      try manager.attributesOfItem(atPath: folder.path(percentEncoded: false))[.posixPermissions]
      as? Int
    #expect(mode == 0o700)
  }

  @Test func updateRefusesToRewriteAFileWithBadLines() throws {
    let directory = try TemporaryDirectory()
    let file = directory.url.appending(path: "keys")
    try "GH_TOKEN\nnot valid\n".write(to: file, atomically: true, encoding: .utf8)
    #expect(throws: KeynookError.self) {
      try Registry(file: file).update { $0.append(Registry.Entry(name("NEW_KEY"))) }
    }
    #expect(try String(contentsOf: file, encoding: .utf8) == "GH_TOKEN\nnot valid\n")
  }
  @Test func scopesFollowTheNameAndRoundTrip() throws {
    let contents = Registry.parse(
      "A_KEY\nB_KEY shells\nC_KEY\ton-demand\nD_KEY nowhere\nE_KEY shells extra\n")
    #expect(
      contents.entries == [
        Registry.Entry(name("A_KEY")), Registry.Entry(name("B_KEY"), scope: .shells),
        Registry.Entry(name("C_KEY"), scope: .onDemand),
      ])
    #expect(contents.problems.map(\.line) == [4, 5])
    #expect(Registry.parse(Registry.render(contents.entries)).entries == contents.entries)
    #expect(Registry.render(contents.entries).hasSuffix("A_KEY\nB_KEY shells\nC_KEY on-demand\n"))
  }
}
