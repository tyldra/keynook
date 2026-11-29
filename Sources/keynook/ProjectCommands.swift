import ArgumentParser
import Foundation
import KeynookCore
import KeynookTUI

/// The profile on in this folder, and the project file that applies here, if it's allowed.
struct ActiveProfile {
  let project: Project?
  let file: ProjectFile?
  let status: ProjectTrust.Status?
  let profile: Profile?
  /// Why this profile is on, in words: "chosen with keynook profile", "the file's default".
  let reason: String
  /// Where it was chosen, as the full-screen view shows it; nil for --profile or none.
  var source: ProfileView.Source? = nil

  /// `chosen` is --profile. With `useProject`, the .keynook here counts once it's allowed; one
  /// that isn't is left out, with a warning when `warn` is set.
  /// `useTerminal` counts the profile `keynook profile --here` gave this terminal.
  static func current(
    _ context: Context, chosen: String?, useProject: Bool, warn: Bool, useTerminal: Bool = true
  ) throws -> ActiveProfile {
    let variables = ProcessInfo.processInfo.environment
    let chosenProfile = try chosen.map(Profile.init)
    // A terminal's own profile, from keynook profile --here or KEYNOOK_PROFILE. It applies in
    // projects only; outside one, only --profile fills names from NAME_PROFILE.
    var fromTerminal: Profile?
    if useTerminal, let raw = variables["KEYNOOK_PROFILE"], !raw.isEmpty {
      fromTerminal = try? Profile(raw)
      if fromTerminal == nil, warn {
        Terminal.warn(
          "KEYNOOK_PROFILE=\(raw) isn't a profile name; this terminal follows the folder's.")
      }
    }
    let global = context.globalProfile
    guard useProject, let project = Project.find(from: currentDirectory) else {
      return ActiveProfile(
        project: nil, file: nil, status: nil, profile: chosenProfile ?? global,
        reason: chosenProfile != nil ? "chosen with --profile" : "on everywhere",
        source: chosenProfile == nil && global != nil ? .everywhere : nil)
    }
    let shown = context.environment.display(project.file)
    let status = context.trust.status(of: project)
    var file: ProjectFile?
    var record: ProjectTrust.Record?
    switch status {
    case .allowed(let allowed):
      record = allowed
      do {
        file = try project.parsed()
      } catch {
        if warn { Terminal.warn(KeynookError.wrapping(error).message + " Its keys didn't load.") }
      }
    case .changed:
      if warn {
        Terminal.warn("\(shown) changed since you allowed it. Read it, then run: keynook allow")
      }
    case .notAllowed:
      if warn { Terminal.warn("\(shown) isn't allowed yet. To load its keys, run: keynook allow") }
    }
    if let terminal = fromTerminal, let file, !file.profiles.isEmpty,
      !file.profiles.contains(terminal)
    {
      if warn {
        Terminal.warn(
          "This terminal's profile \(terminal) isn't in \(shown); it follows the folder's. Run: keynook profile --here --reset"
        )
      }
      fromTerminal = nil
    }
    let profile: Profile?
    let reason: String
    let source: ProfileView.Source?
    if let chosenProfile {
      (profile, reason, source) = (chosenProfile, "chosen with --profile", nil)
    } else if let fromTerminal {
      (profile, reason, source) = (
        fromTerminal, "this terminal only, set with keynook profile --here", .terminal
      )
    } else if let name = record?.profile, let saved = try? Profile(name) {
      (profile, reason, source) = (saved, "this folder, set with keynook profile", .folder)
    } else if let global, file.map({ $0.profiles.isEmpty || $0.profiles.contains(global) }) ?? true
    {
      (profile, reason, source) = (
        global, "on everywhere, set with keynook profile --global", .everywhere
      )
    } else if let file {
      (profile, reason, source) = (file.defaultProfile, "the default", .fileDefault)
    } else {
      (profile, reason, source) = (nil, "", nil)
    }
    if let file, let profile, !file.profiles.isEmpty, !file.profiles.contains(profile) {
      throw KeynookError(
        "\(shown) has no profile \(profile); it has \(file.profiles.map(\.name).joined(separator: ", "))."
      )
    }
    return ActiveProfile(
      project: project, file: file, status: status, profile: profile, reason: reason,
      source: source)
  }

  /// Which key fills each name, or nil when no profile is on.
  func resolution(_ vault: Vault) throws -> Resolution? {
    guard let profile else { return nil }
    return Resolution(profile: profile, project: file, registered: try vault.names())
  }

  /// The names to add to a command's environment, each with the key that fills it. Says which
  /// names have no key yet.
  func additions(_ vault: Vault, warn: Bool) throws -> [(variable: KeyName, key: KeyName)] {
    guard let resolution = try resolution(vault) else { return [] }
    var additions: [(variable: KeyName, key: KeyName)] = []
    for entry in resolution.entries {
      if let key = entry.key {
        additions.append((entry.variable, key))
      } else if warn {
        Terminal.warn(
          "\(entry.variable) has no key for \(resolution.profile). Add it with: "
            + addCommand(for: entry, profile: resolution.profile))
      }
    }
    return additions
  }

  static var currentDirectory: URL {
    URL(filePath: FileManager.default.currentDirectoryPath, directoryHint: .isDirectory)
  }
}

/// The command that adds the key an entry is missing.
func addCommand(for entry: Resolution.Entry, profile: Profile) -> String {
  entry.source == .line
    ? "keynook add \(entry.wanted)" : "keynook add \(entry.variable) --profile \(profile)"
}

/// The project here, or an error that says how to start one.
func requireProject(_ context: Context) throws -> Project {
  guard let project = Project.find(from: ActiveProfile.currentDirectory) else {
    throw KeynookError(
      "There's no \(ProjectFile.fileName) in this folder or any folder above it.",
      hint: "Start one here with: keynook project init NAME…")
  }
  return project
}

struct ProjectCommand: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "project",
    abstract: "Show which key fills each name the project here reads.",
    discussion: """
      A project lists the names its programs read in a .keynook file, which holds names only, \
      so you commit it. Once you allow it with keynook allow, every terminal in the folder \
      gets those names, and keynook run passes them too.

      With a profile on, NAME_PROD fills NAME when you have one, else NAME does; a line like \
      DATABASE_URL = NEON_PROD_URL under [prod] fills it from any key. Store a profile's value \
      with keynook add NAME --profile prod, and switch with keynook profile prod.
      """,
    subcommands: [Show.self, InitProject.self],
    defaultSubcommand: Show.self)

  struct Show: ParsableCommand {
    static let configuration = CommandConfiguration(
      abstract: "Show which key fills each name for the profile that's on.")

    @Option(help: "Show another profile instead.")
    var profile: String?

    func run() throws {
      let context = Context.current()
      _ = try requireProject(context)
      try describeProject(context, profile: profile)
    }
  }

  struct InitProject: ParsableCommand {
    static let configuration = CommandConfiguration(
      commandName: "init",
      abstract: "Create a .keynook file in this folder, listing the names given, and allow it.")

    @Argument(help: "The names the project reads, like OPENAI_API_KEY.")
    var names: [String] = []

    @Option(name: .customLong("profile"), help: "Add a profile, like dev. Repeat it for more.")
    var profiles: [String] = []

    @Flag(help: "Replace a .keynook that's already here.")
    var force = false

    func run() throws {
      let context = Context.current()
      let names = try names.map(keyName)
      let profiles = try profiles.map(Profile.init)
      let file = ActiveProfile.currentDirectory.appending(path: ProjectFile.fileName)
      let path = file.path(percentEncoded: false)
      if FileManager.default.fileExists(atPath: path), !force {
        throw KeynookError(
          "\(context.environment.display(file)) already exists.",
          hint: "Edit it, or pass --force to start over.")
      }
      do {
        try Data(ProjectFile.starter(names: names, profiles: profiles).utf8).write(
          to: file, options: [.atomic])
      } catch {
        throw KeynookError("Couldn't write \(path): \(error.localizedDescription)")
      }
      guard let project = Project.find(from: ActiveProfile.currentDirectory) else { return }
      try context.trust.allow(project)
      Terminal.say(
        "Created \(context.environment.display(project.file)) and allowed it. Commit it: it holds names only."
      )
      try describeProject(context, profile: nil)
    }
  }
}

/// The project here, whether it's allowed, the profile on and what fills each name. `reason`
/// replaces why the profile is on, for a profile not saved yet.
func describeProject(
  _ context: Context, profile chosen: String?, reason: String? = nil, useTerminal: Bool = true
) throws {
  var active = try ActiveProfile.current(
    context, chosen: chosen, useProject: true, warn: false, useTerminal: useTerminal)
  if let reason {
    active = ActiveProfile(
      project: active.project, file: active.file, status: active.status, profile: active.profile,
      reason: reason)
  }
  guard let project = active.project else { return }
  let shown = context.environment.display(project.file)
  switch active.status {
  case .allowed: print("\(Terminal.styled(shown, .bold))  \(Terminal.styled("allowed", .green))")
  case .changed:
    print(
      "\(Terminal.styled(shown, .bold))  \(Terminal.styled("changed since you allowed it", .yellow))"
    )
  default: print("\(Terminal.styled(shown, .bold))  \(Terminal.styled("not allowed", .yellow))")
  }
  let file = try active.file ?? project.parsed()
  guard let profile = active.profile ?? Optional(file.defaultProfile) else { return }
  let others =
    file.profiles.isEmpty
    ? "" : "; this file has \(file.profiles.map(\.name).joined(separator: ", "))"
  print(
    "Profile \(Terminal.styled(profile.name, .bold)) (\(active.reason.isEmpty ? "the default" : active.reason)\(others))"
  )
  let resolution = Resolution(
    profile: profile, project: file, registered: try context.vault.names())
  if resolution.entries.isEmpty {
    print(
      Terminal.styled(
        "No names yet. List the names the project reads in the file, one per line.", .dim))
  } else {
    print()
    let width = resolution.entries.map(\.variable.rawValue.count).max() ?? 0
    for entry in resolution.entries {
      let name = entry.variable.rawValue.padding(toLength: width, withPad: " ", startingAt: 0)
      if let key = entry.key {
        let note = entry.source == .line ? Terminal.styled("  [\(profile)]", .dim) : ""
        print("  \(Terminal.styled(name, .bold))  ← \(key)\(note)")
      } else {
        print(
          "  \(Terminal.styled(name, .bold))  \(Terminal.styled("× no key yet: ", .red))"
            + addCommand(for: entry, profile: profile))
      }
    }
  }
  switch active.status {
  case .allowed: break
  case .changed:
    Terminal.say(
      Terminal.styled(
        "Read the file, then run keynook allow to load it again.", .dim, for: STDERR_FILENO))
  default:
    Terminal.say(
      Terminal.styled(
        "Run keynook allow to load these keys in this folder.", .dim, for: STDERR_FILENO))
  }
}

struct Allow: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Let the .keynook here give its names to terminals in this folder and keynook run.",
    discussion: """
      Keynook loads a project only after you allow it, and again after its file changes, so a \
      repository you clone can't ask for your keys by itself. Read the file first.
      """)

  func run() throws {
    let context = Context.current()
    let project = try requireProject(context)
    _ = try project.parsed()
    try context.trust.allow(project)
    Terminal.say(
      "Allowed \(context.environment.display(project.file)). Terminals in this folder get its names from the next command."
    )
    try describeProject(context, profile: nil)
  }
}

struct Deny: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Stop the .keynook here from giving its names to terminals and keynook run.")

  func run() throws {
    let context = Context.current()
    let project = try requireProject(context)
    try context.trust.deny(project)
    Terminal.say(
      "\(context.environment.display(project.file)) won't load until you allow it again.")
  }
}

struct ProfileCommand: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "profile",
    abstract: "Show or switch the profile, like dev or prod, for the project here.",
    discussion: """
      With prod on, NAME_PROD fills NAME when you have one, else NAME does. Terminals in the \
      folder switch at their next command.

      --here switches only the terminal you type it in, so two terminals in one project can \
      run dev and prod side by side; --here --reset hands it back to the folder's profile. \
      For one command, use keynook run --profile prod -- …
      """)

  @Argument(help: "The profile to switch to. Leave it out to show the one that's on.")
  var name: String?

  @Flag(help: "Go back to the file's default profile, or with --here, to the folder's.")
  var reset = false

  @Flag(help: "Switch only this terminal, not every terminal in the folder.")
  var here = false

  @Flag(
    help:
      "Switch everywhere: every terminal, and the apps you open, unless a project or terminal chose its own."
  )
  var global = false

  func validate() throws {
    if here && global { throw ValidationError("Choose --here or --global, not both.") }
  }

  func run() throws {
    let context = Context.current()
    if global {
      try switchEverywhere(context)
      return
    }
    guard let project = Project.find(from: ActiveProfile.currentDirectory) else {
      guard name != nil || reset || here else {
        try switchEverywhere(context)
        return
      }
      throw KeynookError(
        "There's no \(ProjectFile.fileName) in this folder or any folder above it.",
        hint:
          "Switch every terminal and app with: keynook profile \(name ?? "prod") --global, or start a project here: keynook project init NAME…"
      )
    }
    guard name != nil || reset else {
      try describeProject(context, profile: nil)
      return
    }
    if here {
      try switchThisTerminal(context, project)
      return
    }
    guard case .allowed = context.trust.status(of: project) else {
      throw KeynookError(
        "\(context.environment.display(project.file)) isn't allowed.",
        hint: "Read it, then run: keynook allow")
    }
    let file = try project.parsed()
    let profile = reset ? nil : try name.map(Profile.init)
    if let profile, !file.profiles.isEmpty, !file.profiles.contains(profile) {
      throw KeynookError(
        "This project has no profile \(profile); it has \(file.profiles.map(\.name).joined(separator: ", ")).",
        hint: "Add [\(profile)] to \(context.environment.display(project.file)) first.")
    }
    try context.trust.choose(profile, for: project)
    Terminal.say(
      "Profile \(profile ?? file.defaultProfile) is on here. Terminals in this folder switch at their next command."
    )
    if let terminal = ProcessInfo.processInfo.environment["KEYNOOK_PROFILE"], !terminal.isEmpty {
      Terminal.say(
        Terminal.styled(
          "This terminal stays on \(terminal), set with --here. To follow the folder: keynook profile --here --reset",
          .dim, for: STDERR_FILENO))
    }
    try describeProject(context, profile: nil)
  }

  /// Saves the profile for every terminal and app, gives apps its values now, and tells open
  /// terminals to load their keys again.
  private func switchEverywhere(_ context: Context) throws {
    let store = PreferenceStore(directory: context.environment.configDirectory)
    var preferences = store.load()
    guard name != nil || reset else {
      if let profile = preferences.globalProfile {
        print("Profile \(profile) is on everywhere.")
        _ = printOverrides(context, profile)
      } else {
        print("No profile is on everywhere: every key goes by its own name.")
      }
      return
    }
    let profile = reset ? nil : try name.map(Profile.init)
    preferences.profile = profile?.name
    try store.save(preferences)
    let results = try context.vault.publishAll()
    context.keysChanged()
    if let profile {
      Terminal.say(
        "Profile \(profile) is on everywhere. Terminals switch at their next command; apps you open from now on get its values, so quit and reopen the ones that are open."
      )
      if !printOverrides(context, profile) {
        Terminal.say(
          Terminal.styled(
            "No key ends in \(profile.suffix) yet. Add one with: keynook add NAME --profile \(profile)",
            .dim, for: STDERR_FILENO))
      }
    } else {
      Terminal.say(
        "No profile is on everywhere now. Terminals switch at their next command; reopen apps to give them the plain keys."
      )
    }
    for result in results {
      if case .failed(let error) = result.outcome {
        Terminal.warn("\(result.name): \(error.message)")
      }
    }
    if let project = Project.find(from: ActiveProfile.currentDirectory),
      let saved = context.trust.load()[
        project.file.standardizedFileURL.path(percentEncoded: false)]?
        .profile
    {
      Terminal.say(
        Terminal.styled(
          "This folder keeps its own profile, \(saved). To follow the global one: keynook profile --reset",
          .dim, for: STDERR_FILENO))
    }
  }

  /// Which names the global profile fills, from which key, and whether apps get them too.
  /// Returns false when no key belongs to the profile.
  private func printOverrides(_ context: Context, _ profile: Profile) -> Bool {
    let entries = (try? context.vault.entries()) ?? []
    let forApps = context.vault.appOverrides(entries)
    let filled = entries.compactMap { entry in profile.base(of: entry.name).map { ($0, entry.name) }
    }
    let width = filled.map(\.0.rawValue.count).max() ?? 0
    for (base, key) in filled.sorted(by: { $0.0 < $1.0 }) {
      let shown = base.rawValue.padding(toLength: width, withPad: " ", startingAt: 0)
      let reach =
        forApps[base] == nil
        ? Terminal.styled("  terminals only: \(base) is kept out of apps", .dim) : ""
      print("  \(Terminal.styled(shown, .bold))  ← \(key)\(reach)")
    }
    return !filled.isEmpty
  }

  /// Only the shell function can change the terminal's own environment: it exports
  /// KEYNOOK_PROFILE after this succeeds and loads the keys again. This checks the profile and
  /// shows what it fills.
  private func switchThisTerminal(_ context: Context, _ project: Project) throws {
    guard ProcessInfo.processInfo.environment["KEYNOOK_SHELL"] != nil else {
      throw KeynookError(
        "--here switches the terminal you type it in, which needs Keynook connected to it.",
        hint:
          "Turn Terminals on in Settings, or set it yourself: export KEYNOOK_PROFILE=\(name ?? "prod")"
      )
    }
    guard case .allowed = context.trust.status(of: project) else {
      throw KeynookError(
        "\(context.environment.display(project.file)) isn't allowed.",
        hint: "Read it, then run: keynook allow")
    }
    if reset {
      Terminal.say("This terminal follows the folder's profile again.")
      try describeProject(context, profile: nil, useTerminal: false)
      return
    }
    let file = try project.parsed()
    guard let profile = try name.map(Profile.init) else { return }
    if !file.profiles.isEmpty, !file.profiles.contains(profile) {
      throw KeynookError(
        "This project has no profile \(profile); it has \(file.profiles.map(\.name).joined(separator: ", ")).",
        hint: "Add [\(profile)] to \(context.environment.display(project.file)) first.")
    }
    Terminal.say(
      "Profile \(profile) is on in this terminal only. Other terminals in the folder keep theirs.")
    try describeProject(
      context, profile: profile.name,
      reason: "this terminal only, set with keynook profile --here")
  }
}
