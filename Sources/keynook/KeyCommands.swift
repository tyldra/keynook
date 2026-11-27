import ArgumentParser
import Foundation
import KeynookCore

struct List: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "list",
    abstract: "Show each key, whether it has a value, and whether apps get it.",
    aliases: ["ls"])

  @Flag(help: "Print JSON. It never includes values.")
  var json = false

  func run() throws {
    let context = Context.current()
    let statuses = context.vault.status(of: try context.vault.names())
    if json {
      try printJSON(statuses)
      return
    }
    guard !statuses.isEmpty else {
      Terminal.say("No keys yet. Add one with: keynook add NAME")
      return
    }
    let nameWidth = statuses.map(\.name.rawValue.count).max() ?? 0
    let stored = statuses.map(Self.storedText)
    let storedWidth = stored.map(\.text.count).max() ?? 0
    for (status, value) in zip(statuses, stored) {
      let name = status.name.rawValue.padding(toLength: nameWidth, withPad: " ", startingAt: 0)
      let valueText = value.text.padding(toLength: storedWidth, withPad: " ", startingAt: 0)
      let session = Self.sessionText(status.session)
      print(
        "\(Terminal.styled(name, .bold))  \(Terminal.styled(valueText, value.style))  "
          + Terminal.styled(session.text, session.style))
    }
    if statuses.contains(where: { $0.session != .current }) {
      Terminal.say(
        Terminal.styled(
          "Run keynook publish so apps you open get every key.", .dim, for: STDERR_FILENO))
    }
  }

  private static func storedText(_ status: KeyStatus) -> (text: String, style: Terminal.Style) {
    switch status.stored {
    case .found(let value): (value.hint, .dim)
    case .missing: ("no value", .red)
    case .failed: ("unreadable", .red)
    }
  }

  private static func sessionText(_ state: KeyStatus.SessionState) -> (
    text: String, style: Terminal.Style
  ) {
    switch state {
    case .current: ("in apps", .green)
    case .stale: ("out of date in apps", .yellow)
    case .absent: ("not in apps", .yellow)
    case .unknown: ("apps unknown", .yellow)
    }
  }

  private struct Entry: Encodable {
    let name: String
    let stored: String
    let length: Int?
    let apps: String
  }

  private func printJSON(_ statuses: [KeyStatus]) throws {
    let entries = statuses.map { status in
      let (stored, length): (String, Int?) =
        switch status.stored {
        case .found(let value): ("present", value.exposed.count)
        case .missing: ("missing", nil)
        case .failed: ("unreadable", nil)
        }
      let apps =
        switch status.session {
        case .current: "current"
        case .stale: "stale"
        case .absent: "absent"
        case .unknown: "unknown"
        }
      return Entry(name: status.name.rawValue, stored: stored, length: length, apps: apps)
    }
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    print(String(decoding: try encoder.encode(entries), as: UTF8.self))
  }
}

struct Add: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Store a new key in the Keychain and give it to apps.",
    discussion: """
      Keynook asks for the value with your typing hidden. You can also pipe it in \
      (pbpaste | keynook add NAME) or take it from the clipboard with --paste.
      """)

  @Argument(
    help: "The environment variable to set, like OPENAI_API_KEY.",
    completion: .custom(completeKeyNames))
  var name: String

  @OptionGroup var input: ValueInput

  func run() throws {
    let name = try keyName(name)
    let vault = Context.current().vault
    // Check before asking, so nobody pastes a key only to hear the name is taken.
    try vault.requireUnregistered(name)
    let value = try input.read(for: name)
    let publication = try vault.add(name, value: value)
    Terminal.say("Added \(name) (\(value.hint)).")
    reportPublication(publication)
  }
}

struct SetValue: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "set",
    abstract: "Replace a key's value.",
    discussion: "Takes the value the same ways as add: a hidden prompt, a pipe or --paste.",
    aliases: ["edit"])

  @Argument(help: "The key to change.", completion: .custom(completeKeyNames))
  var name: String

  @OptionGroup var input: ValueInput

  func run() throws {
    let name = try keyName(name)
    let vault = Context.current().vault
    try vault.requireRegistered(name)
    let value = try input.read(for: name)
    let publication = try vault.update(name, value: value)
    Terminal.say("Updated \(name) (\(value.hint)).")
    reportPublication(publication)
  }
}

struct Rename: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Give a key a new name, keeping its value.")

  @Argument(help: "The current name.", completion: .custom(completeKeyNames))
  var old: String

  @Argument(help: "The new name.")
  var new: String

  func run() throws {
    let old = try keyName(old)
    let new = try keyName(new)
    let publication = try Context.current().vault.rename(old, to: new)
    Terminal.say("Renamed \(old) to \(new).")
    reportPublication(publication)
  }
}

struct Remove: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Delete a key from the Keychain and from apps.",
    aliases: ["rm", "delete"])

  @Argument(help: "The key to delete.", completion: .custom(completeKeyNames))
  var name: String

  @Flag(name: .shortAndLong, help: "Don't ask for confirmation.")
  var yes = false

  func run() throws {
    let name = try keyName(name)
    let vault = Context.current().vault
    try vault.requireRegistered(name)
    if !yes {
      guard Terminal.isTerminal(STDIN_FILENO) else {
        throw ValidationError("Pass --yes to remove \(name) without a prompt.")
      }
      guard Terminal.confirm("Delete \(name) from the Keychain? This can't be undone.") else {
        Terminal.say("Kept \(name).")
        return
      }
    }
    let removal = try vault.remove(name)
    Terminal.say(removal.hadValue ? "Removed \(name)." : "Removed \(name); it had no value stored.")
    if case .failed(let error) = removal.session {
      Terminal.warn("Apps may still get the old value: \(error.message)")
    }
  }
}
