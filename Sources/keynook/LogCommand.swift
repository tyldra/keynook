import ArgumentParser
import Foundation
import KeynookCore

struct Log: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Show when Keynook gave out your keys, and which programs asked.",
    discussion: """
      Keynook notes each time a value leaves it, through get, copy, run, env (which is how \
      shells load keys), publish and the screen, with the program that started keynook and \
      the ones that started that: zsh ← login ← Terminal, for example. It never notes a value.

      It can't see programs that read a key from their environment after a shell or app got \
      it; give a key the on-demand scope to make keynook run --only the only way to it.
      """)

  @Argument(help: "Show only this key.", completion: .custom(completeKeyNames))
  var name: String?

  @Option(help: "How many of the latest entries to show; 0 shows all.")
  var limit = 25

  @Flag(help: "Print the entries as JSON.")
  var json = false

  @Flag(help: "Delete the log.")
  var clear = false

  func validate() throws {
    guard limit >= 0 else { throw ValidationError("--limit can't be negative.") }
  }

  func run() throws {
    let context = Context.current()
    if clear {
      try context.accessLog.clear()
      Terminal.say("Cleared the access log.")
      return
    }
    let filter = try name.map(keyName)
    var records = try context.accessLog.records()
    if let filter { records = records.filter { $0.keys.contains(filter.rawValue) } }
    if limit > 0 { records = Array(records.suffix(limit)) }

    if json {
      let encoder = JSONEncoder()
      encoder.dateEncodingStrategy = .iso8601
      encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
      print(String(decoding: try encoder.encode(records), as: UTF8.self))
      return
    }
    guard !records.isEmpty else {
      Terminal.say(
        filter.map { "Keynook hasn't given out \($0) since the log began." }
          ?? "Nothing yet. Keynook notes here each time it gives out a key.")
      return
    }
    // One fixed, sortable form in local time, whatever the locale: 2026-11-27 23:26.
    let time = DateFormatter()
    time.locale = Locale(identifier: "en_US_POSIX")
    time.dateFormat = "yyyy-MM-dd HH:mm"
    let rows = records.map { record in
      let keys = filter.map { name in
        record.keys.count == 1 ? name.rawValue : "\(name) and \(record.keys.count - 1) more"
      }
      return [
        time.string(from: record.time), record.actionSummary, keys ?? record.keysSummary,
        record.askedBySummary,
      ]
    }
    let headers = ["TIME", "GAVE", "KEYS", "ASKED BY"]
    let widths = (0..<3).map { column in
      ([headers[column]] + rows.map { $0[column] }).map(\.count).max() ?? 0
    }
    func line(_ cells: [String]) -> String {
      (0..<3).map { cells[$0].padding(toLength: widths[$0], withPad: " ", startingAt: 0) }
        .joined(separator: "  ") + "  " + cells[3]
    }
    print(Terminal.styled(line(headers), .dim))
    for row in rows { print(line(row)) }
  }
}
