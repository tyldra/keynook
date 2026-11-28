import Foundation
import Testing

@testable import KeynookCore

@Suite struct AccessLogTests {
  let directory: TemporaryDirectory

  init() throws { directory = try TemporaryDirectory() }

  func record(_ action: AccessRecord.Action, _ keys: String..., at seconds: Double = 0)
    throws -> AccessRecord
  {
    AccessRecord(
      time: Date(timeIntervalSince1970: 1_800_000_000 + seconds), action: action,
      keys: try keys.map { try KeyName($0) },
      askedBy: [
        Program(path: "/bin/zsh"),
        Program(path: "/Applications/Ghostty.app/Contents/MacOS/ghostty"),
      ])
  }

  @Test func keepsRecordsInOrderInAPrivateFile() throws {
    let log = AccessLog(directory: directory.url.appending(path: "new folder"))
    try log.record(try record(.copy, "OPENAI_API_KEY"))
    try log.record(try record(.env, "A_KEY", "B_KEY", at: 60))
    let records = try log.records()
    #expect(records.map(\.action) == [.copy, .env])
    #expect(records[1].keys == ["A_KEY", "B_KEY"])
    #expect(records[0].askedBySummary == "zsh ← Ghostty")
    let permissions =
      try FileManager.default.attributesOfItem(
        atPath: log.file.path(percentEncoded: false))[.posixPermissions] as? Int
    #expect(permissions == 0o600)
  }

  @Test func movesAFullLogAsideAndStillReadsIt() throws {
    let log = AccessLog(directory: directory.url, limit: 400)
    for second in 0..<12 { try log.record(try record(.get, "KEY_\(second)", at: Double(second))) }
    #expect(FileManager.default.fileExists(atPath: log.previous.path(percentEncoded: false)))
    let keys = try log.records().flatMap(\.keys)
    // Oldest first, ending with the newest, and never more than two files' worth.
    #expect(
      keys.last == "KEY_11"
        && keys == keys.sorted { $0.count < $1.count || ($0.count == $1.count && $0 < $1) })
    #expect(keys.count < 12)
  }

  @Test func skipsDamagedLinesAndClears() throws {
    let log = AccessLog(directory: directory.url)
    try log.record(try record(.run, "A_KEY"))
    let handle = try FileHandle(forWritingTo: log.file)
    try handle.seekToEnd()
    try handle.write(contentsOf: Data("{\"time\": \"cut sho".utf8))
    try handle.close()
    try log.record(try record(.publish, "B_KEY"))
    #expect(try log.records().map(\.action) == [.run, .publish])
    try log.clear()
    #expect(try log.records().isEmpty)
    try log.clear()
  }

  @Test func keepsTimesToTheMillisecondAndReadsOlderWholeSeconds() throws {
    let log = AccessLog(directory: directory.url)
    try log.record(try record(.get, "A_KEY", at: 0.25))
    try log.record(try record(.get, "B_KEY", at: 0.75))
    let times = try log.records().map(\.time.timeIntervalSince1970)
    #expect(times == [1_800_000_000.25, 1_800_000_000.75])
    // A line from before times had milliseconds.
    let older = #"{"action":"get","askedBy":[],"keys":["C_KEY"],"time":"2027-01-15T08:00:00Z"}"#
    try Data(("\n" + older + "\n").utf8).write(to: log.previous)
    #expect(try log.records().first?.keys == ["C_KEY"])
  }

  @Test func namesProgramsTheWayPeopleDo() {
    #expect(Program(path: "/bin/zsh").name == "zsh")
    #expect(
      Program(
        path:
          "/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper"
      ).name == "Code Helper (Visual Studio Code)")
    #expect(
      Program(
        path:
          "/Applications/Xcode.app/Contents/Developer/Library/Frameworks/Python3.framework/Versions/3.9/Resources/Python.app/Contents/MacOS/Python"
      ).name == "Python (Xcode)")
    #expect(
      Program(path: "/Applications/Xcode.app/Contents/Developer/usr/bin/git").name == "git (Xcode)")
    #expect(Program(path: "/Applications/Ghostty.app/Contents/MacOS/ghostty").name == "Ghostty")
    #expect(
      Program(path: "/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal").name
        == "Terminal")
  }

  @Test func summarisesKeysAndCommands() throws {
    #expect(try record(.env, "A_KEY").keysSummary == "A_KEY")
    #expect(try record(.env, "A_KEY", "B_KEY").keysSummary == "A_KEY and B_KEY")
    #expect(try record(.env, "A_KEY", "B_KEY", "C_KEY").keysSummary == "A_KEY and 2 more")
    var run = try record(.run, "A_KEY")
    run.command = "deploy.sh"
    #expect(run.actionSummary == "run → deploy.sh")
  }

  @Test func findsTheProgramsThatStartedThisOne() {
    let callers = ProcessAncestry.callers()
    #expect(!callers.isEmpty)
    #expect(callers.allSatisfy { $0.path.hasPrefix("/") && !$0.name.isEmpty })
  }
}
