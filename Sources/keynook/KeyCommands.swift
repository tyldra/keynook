// Public because Keynook adds ExpressibleByArgument conformances to public KeynookCore types.
public import ArgumentParser
import Foundation
import KeynookCore

extension KeyScope: ExpressibleByArgument {}

struct List: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "list",
    abstract: "Show each key, a hint to recognise its value, and where it goes.",
    aliases: ["ls"])

  @Flag(help: "Print JSON. It never includes values.")
  var json = false

  @Flag(
    help: ArgumentHelp(
      "Show each full value instead of a hint.",
      discussion: "The values stay in the terminal's scrollback."))
  var show = false

  func validate() throws {
    if json && show {
      throw ValidationError(
        "--json never includes values. For values as JSON, use: keynook env --format json")
    }
  }

  func run() throws {
    let context = Context.current()
    let statuses = try context.vault.status()
    if json {
      try printJSON(statuses)
      return
    }
    guard !statuses.isEmpty else {
      Terminal.say("No keys yet. Add one with: keynook add NAME")
      return
    }
    let nameWidth = statuses.map(\.name.rawValue.count).max() ?? 0
    var stored = statuses.map(Self.storedText)
    if show {
      // Read the values only now, and only for keys that have one.
      let present = statuses.filter { if case .found = $0.stored { true } else { false } }
      var values: [KeyName: String] = [:]
      for lookup in context.vault.lookUp(present.map(\.name)) {
        if case .found(let value) = lookup.result { values[lookup.name] = value.exposed }
      }
      stored = zip(statuses, stored).map { status, hint in
        values[status.name].map { ($0, Terminal.Style.bold) } ?? hint
      }
    }
    let storedWidth = stored.map(\.text.count).max() ?? 0
    for (status, value) in zip(statuses, stored) {
      let name = status.name.rawValue.padding(toLength: nameWidth, withPad: " ", startingAt: 0)
      let valueText = value.text.padding(toLength: storedWidth, withPad: " ", startingAt: 0)
      let session = Self.placeText(status)
      print(
        "\(Terminal.styled(name, .bold))  \(Terminal.styled(valueText, value.style))  "
          + Terminal.styled(session.text, session.style))
    }
    if statuses.contains(where: \.needsPublish) {
      Terminal.say(
        Terminal.styled(
          "Run keynook publish so apps you open get exactly the keys they should.", .dim,
          for: STDERR_FILENO))
    }
  }

  private static func storedText(_ status: KeyStatus) -> (text: String, style: Terminal.Style) {
    switch status.stored {
    case .found(let hint): (hint.text, .dim)
    case .missing: ("no value", .red)
    case .failed: ("unreadable", .red)
    }
  }

  /// Where the key goes, and whether the login session matches.
  private static func placeText(_ status: KeyStatus) -> (text: String, style: Terminal.Style) {
    if case .unknown = status.session { return ("apps unknown", .yellow) }
    switch status.scope {
    case .everywhere:
      switch status.session {
      case .current: return ("shells and apps", .green)
      case .stale: return ("out of date in apps", .yellow)
      default: return ("not in apps yet", .yellow)
      }
    case .shells:
      return status.needsPublish ? ("shells only, still in apps", .yellow) : ("shells only", .dim)
    case .onDemand:
      return status.needsPublish ? ("on demand, still in apps", .yellow) : ("on demand", .dim)
    }
  }

  private struct Entry: Encodable {
    let name: String
    let scope: String
    let stored: String
    let length: Int?
    let apps: String
  }

  private func printJSON(_ statuses: [KeyStatus]) throws {
    let entries = statuses.map { status in
      let (stored, length): (String, Int?) =
        switch status.stored {
        case .found(let hint): ("present", hint.length)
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
      return Entry(
        name: status.name.rawValue, scope: status.scope.rawValue, stored: stored, length: length,
        apps: apps)
    }
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
    print(String(decoding: try encoder.encode(entries), as: UTF8.self))
  }
}

struct Add: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Store a new key in the Keychain and give it to your shells and apps.",
    discussion: """
      Keynook asks for the value with your typing hidden. You can also pipe it in \
      (pbpaste | keynook add NAME) or take it from the clipboard with --paste.

      --scope shells keeps the key out of apps; --scope on-demand gives it only to commands \
      that name it, like keynook run --only NAME.

      --profile prod stores the prod value of NAME as NAME_PROD, kept to commands that name it \
      unless --scope says otherwise. Programs still read NAME: with prod on in a project, or \
      with keynook run --profile prod, NAME_PROD fills it.
      """)

  @Argument(
    help: "The environment variable to set, like OPENAI_API_KEY.",
    completion: .custom(completeKeyNames))
  var name: String

  @Option(
    help:
      "Where the key goes: everywhere (the default), shells, or on-demand (the default with --profile)."
  )
  var scope: KeyScope?

  @Option(help: "Store the value for this profile, like prod, as NAME_PROD.")
  var profile: String?

  @OptionGroup var input: ValueInput

  func run() throws {
    let name = try profiledName(name, profile)
    let scope = scope ?? (profile == nil ? .everywhere : .onDemand)
    let vault = Context.current().vault
    // Check before asking, so nobody pastes a key only to hear the name is taken.
    try vault.requireUnregistered(name)
    let value = try input.read(for: name)
    let publication = try vault.add(name, value: value, scope: scope)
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

  @Option(help: "Change the value for this profile, like prod: NAME_PROD.")
  var profile: String?

  @OptionGroup var input: ValueInput

  func run() throws {
    let name = try profiledName(name, profile)
    let vault = Context.current().vault
    try vault.requireRegistered(name)
    let value = try input.read(for: name)
    let publication = try vault.update(name, value: value)
    Terminal.say("Updated \(name) (\(value.hint)).")
    reportPublication(publication)
  }
}

struct Scope: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Show or change where a key goes.",
    discussion: """
      everywhere  every shell, and every app opened from now on (the default)
      shells      shells only; the key never enters the login session, so apps don't get it
      on-demand   only commands that name it: keynook run --only NAME, get, copy, \
      env --only NAME
      """)

  @Argument(help: "The key.", completion: .custom(completeKeyNames))
  var name: String

  @Argument(help: "everywhere, shells or on-demand. Leave it out to show the current scope.")
  var scope: KeyScope?

  func run() throws {
    let name = try keyName(name)
    let vault = Context.current().vault
    guard let scope else {
      print(try vault.scope(of: name).rawValue)
      return
    }
    let publication = try vault.setScope(scope, for: name)
    switch scope {
    case .everywhere: Terminal.say("\(name) now goes to every shell and app.")
    case .shells: Terminal.say("\(name) now goes to shells only.")
    case .onDemand: Terminal.say("\(name) now goes only to commands that name it.")
    }
    switch publication {
    case .published, .keptOutOfApps:
      if !scope.reachesApps {
        Terminal.say(
          "Apps already running keep the copy they started with; restart them to drop it.")
      } else {
        reportPublication(publication)
      }
    case .failed: reportPublication(publication)
    }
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
