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

      Entries are numbered from the oldest kept, newest last. HOW says how the keys left: \
      run → deploy.sh means keynook run passed them to deploy.sh.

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
    // Numbered oldest first across the whole log, so a number means the same entry whatever
    // the filter.
    var records = try context.accessLog.records().enumerated().map {
      (number: $0.offset + 1, record: $0.element)
    }
    if let filter { records = records.filter { $0.record.keys.contains(filter.rawValue) } }
    if limit > 0 { records = Array(records.suffix(limit)) }

    if json {
      let encoder = AccessLog.encoder()
      encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
      print(String(decoding: try encoder.encode(records.map(\.record)), as: UTF8.self))
      return
    }
    guard !records.isEmpty else {
      Terminal.say(
        filter.map { "Keynook hasn't given out \($0) since the log began." }
          ?? "Nothing yet. Keynook notes here each time it gives out a key.")
      return
    }
    // One fixed, sortable form in local time, whatever the locale: 2026-11-27 23:26:05.
    let time = DateFormatter()
    time.locale = Locale(identifier: "en_US_POSIX")
    time.dateFormat = "yyyy-MM-dd HH:mm:ss"
    let rows = records.map { number, record in
      let keys = filter.map { name in
        record.keys.count == 1 ? name.rawValue : "\(name) and \(record.keys.count - 1) more"
      }
      return [
        String(number), time.string(from: record.time), record.actionSummary,
        keys ?? record.keysSummary, record.askedBySummary,
      ]
    }
    let headers = ["#", "TIME", "HOW", "KEYS", "ASKED BY"]
    let widths = (0..<4).map { column in
      ([headers[column]] + rows.map { $0[column] }).map(\.count).max() ?? 0
    }
    func line(_ cells: [String]) -> String {
      // The number right-aligned, the rest left-aligned, the chain last and unpadded.
      let number = String(repeating: " ", count: widths[0] - cells[0].count) + cells[0]
      let middle = (1..<4).map {
        cells[$0].padding(toLength: widths[$0], withPad: " ", startingAt: 0)
      }
      return ([number] + middle + [cells[4]]).joined(separator: "  ")
    }
    print(Terminal.styled(line(headers), .dim))
    for row in rows { print(line(row)) }
  }
}
