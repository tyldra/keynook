import ArgumentParser
import Darwin
import Foundation
import KeynookCore

enum Switch: String, ExpressibleByArgument, CaseIterable {
  case on, off
}

struct Update: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Install the newest Keynook, or turn automatic updates on or off.",
    discussion: """
      Installed with Homebrew, Keynook updates with brew upgrade keynook. A copy installed by \
      hand is replaced once the download matches its published checksum, its code signature \
      and its version.

      Keynook looks for a new version at most once an hour, in the background, and says so \
      after a command you type in a terminal, never in a script. The login agent installs \
      new versions at each login unless you turn that off with --auto off. \
      KEYNOOK_NO_UPDATE_CHECK=1 turns checking off.
      """)

  @Flag(help: "Only say whether a newer version is out.")
  var check = false

  @Option(help: "Install new versions at each login: on or off.")
  var auto: Switch?

  func run() throws {
    let context = Context.current()
    let store = UpdateStore(directory: context.environment.configDirectory)
    var state = store.load()
    if let auto {
      state.automatic = auto == .on
      state.automaticChosen = true
      try store.save(state)
      if auto == .off {
        Terminal.say("Automatic updates off. Keynook still tells you when a new version is out.")
      } else if FileManager.default.fileExists(
        atPath: context.agent.plistFile.path(percentEncoded: false))
      {
        Terminal.say("Automatic updates on: the login agent installs new versions at each login.")
      } else {
        Terminal.say(
          "Automatic updates on. They run from the login agent, which isn't installed: keynook agent install"
        )
      }
      return
    }
    let release = try Updates.latest()
    state.checked = Date()
    state.latest = release.version
    try? store.save(state)
    guard Release.isNewer(release.version, than: Keynook.version) else {
      Terminal.say("Keynook \(Keynook.version) is the newest version.")
      return
    }
    if check {
      Terminal.say(
        "Keynook \(release.version) is out; you have \(Keynook.version). Run: keynook update")
      return
    }
    try Updates.install(release, executable: context.executable, quiet: false)
  }
}

/// Prints the maintainers' current messages for this Mac, in full.
struct News: ParsableCommand {
  static let configuration = CommandConfiguration(
    abstract: "Show news from the Keynook maintainers, such as steps after a change.",
    discussion: """
      Keynook reads a signed file from its repository with every update check, and shows a \
      message after a command at most once a day. This shows every message that applies now.
      """)

  func run() throws {
    let (config, context) = Updates.remoteConfig()
    let items = config.items(for: context)
    guard !items.isEmpty else {
      print("No news.")
      return
    }
    for (index, item) in items.enumerated() {
      if index > 0 { print("") }
      for line in item.lines { print(line) }
    }
  }
}

/// Run in the background by keynook itself: asks GitHub for the newest version and remembers it.
struct CheckUpdates: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "__check-updates", shouldDisplay: false)

  func run() throws {
    try Updates.checkNow(install: false)
  }
}

enum Updates {
  /// Background checks wait this long after the last one.
  static let interval: TimeInterval = 60 * 60

  static var isDisabled: Bool {
    let variables = ProcessInfo.processInfo.environment
    return variables["KEYNOOK_NO_UPDATE_CHECK"].map { !$0.isEmpty } == true
      || variables["CI"].map { !$0.isEmpty } == true
  }

  /// The newest release on GitHub.
  static func latest() throws -> Release {
    let data = try fetch(Release.feed, accept: "application/vnd.github+json")
    guard let release = Release.parse(data) else {
      throw KeynookError("GitHub didn't list a Keynook release with its archive and checksum.")
    }
    return release
  }

  /// Asks GitHub now and remembers the answer; with `install` and automatic updates on, installs
  /// a newer version. The login agent runs this from keynook publish at each login.
  static func checkNow(install: Bool) throws {
    let context = Context.current()
    // The remote config changes without a release, so it is read on the same schedule.
    refreshRemoteConfig(directory: context.environment.configDirectory)
    let store = UpdateStore(directory: context.environment.configDirectory)
    var state = store.load()
    let release = try latest()
    state.checked = Date()
    state.latest = release.version
    try store.save(state)
    guard install, state.automatic, Release.isNewer(release.version, than: Keynook.version) else {
      return
    }
    try self.install(release, executable: context.executable, quiet: true)
    Terminal.say("Updated Keynook from \(Keynook.version) to \(release.version).")
  }

  /// Starts a background check when the last one is over an hour old, so a command never waits
  /// for the network.
  static func checkInBackground(executable: String) {
    guard !isDisabled else { return }
    let state = UpdateStore(directory: Context.current().environment.configDirectory).load()
    if let checked = state.checked, Date().timeIntervalSince(checked) < interval { return }
    let process = Process()
    process.executableURL = URL(filePath: executable)
    process.arguments = ["__check-updates"]
    process.standardInput = FileHandle.nullDevice
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice
    try? process.run()
  }

  /// Downloads the remote config and keeps it when its signature checks out. Offline, the copy
  /// on disk stays.
  static func refreshRemoteConfig(directory: URL) {
    guard let data = try? fetch(RemoteConfigFeed.url),
      let signature = try? fetch(RemoteConfigFeed.signatureURL),
      RemoteConfigFeed.verify(data, signature: signature) != nil
    else { return }
    try? RemoteConfigFeed.save(data, signature: signature, in: directory)
  }

  /// The remote config in use: the last verified copy on disk.
  static func remoteConfig() -> (RemoteConfig, RemoteConfig.Context) {
    let context = Context.current()
    let config = RemoteConfigFeed.cached(in: context.environment.configDirectory) ?? .empty
    return (
      config,
      .current(version: Keynook.version, executable: URL(filePath: context.executable))
    )
  }

  /// The remote messages due now for `placement`, marked as shown.
  static func dueMessages(_ placement: RemoteConfig.Item.Placement?) -> [RemoteConfig.Item] {
    guard !isDisabled else { return [] }
    let (config, remote) = remoteConfig()
    let items = config.items(for: remote, placement: placement)
    guard !items.isEmpty else { return [] }
    let store = UpdateStore(directory: Context.current().environment.configDirectory)
    var state = store.load()
    let due = state.due(items, now: remote.now)
    for item in due { state.shown[item.id] = remote.now }
    if !due.isEmpty { try? store.save(state) }
    return due
  }

  /// What the full-screen view shows in its status line at start: a newer version first, else
  /// a remote message.
  static func announcement() -> String? {
    if let notice = notice() { return notice }
    guard let item = dueMessages(nil).first else { return nil }
    return item.commands?.isEmpty == false
      ? "\(item.title). See the steps with keynook news" : "\(item.title). \(item.body)"
  }

  /// The line that says a newer version is out, once a day at most; nil when there is nothing
  /// to say. Marks it as said.
  static func notice() -> String? {
    guard !isDisabled else { return nil }
    let store = UpdateStore(directory: Context.current().environment.configDirectory)
    var state = store.load()
    guard let latest = state.latest, Release.isNewer(latest, than: Keynook.version) else {
      return nil
    }
    if let told = state.told, Date().timeIntervalSince(told) < 24 * 60 * 60 { return nil }
    state.told = Date()
    try? store.save(state)
    return "Keynook \(latest) is out; you have \(Keynook.version). Run: keynook update"
  }

  /// After a command typed in a terminal: start a background check if one is due, and say once
  /// a day when a newer version is out. Never in a pipe or a script.
  static func afterCommand(_ command: any ParsableCommand) {
    guard Terminal.isTerminal(STDOUT_FILENO), Terminal.isTerminal(STDERR_FILENO) else { return }
    if command is Update || command is CheckUpdates || command is UI || command is Init
      || command is News
    {
      return
    }
    let executable = Context.current().executable
    checkInBackground(executable: executable)
    if let notice = notice() {
      Terminal.say(Terminal.styled(notice, .dim, for: STDERR_FILENO))
    }
    for item in dueMessages(.prompt) {
      for line in item.lines { Terminal.say(Terminal.styled(line, .dim, for: STDERR_FILENO)) }
    }
  }

  static func install(_ release: Release, executable: String, quiet: Bool) throws {
    switch Installation.of(executable: URL(filePath: executable)) {
    case .homebrew(let brew):
      if !quiet { Terminal.say("Updating Keynook to \(release.version) with Homebrew…") }
      // brew upgrade only sees a new version once the tap is up to date.
      try run(brew, ["update", "--quiet"], quiet: quiet)
      try run(brew, ["upgrade", "--formula", "keynook"], quiet: quiet)
    case .manual(let binary):
      try replace(binary, with: release)
      if !quiet { Terminal.say("Updated Keynook to \(release.version).") }
    }
  }

  /// Downloads the release, checks it against its published SHA-256, its code signature,
  /// identifier and version, and moves it over the installed copy in one step.
  private static func replace(_ binary: URL, with release: Release) throws {
    let folder = binary.deletingLastPathComponent()
    guard FileManager.default.isWritableFile(atPath: folder.path(percentEncoded: false)) else {
      throw KeynookError(
        "Can't replace \(binary.path(percentEncoded: false)): the folder isn't writable.",
        hint:
          "Download keynook-\(release.version)-macos.tar.gz from the release page and install it by hand."
      )
    }
    let staging = try FileManager.default.url(
      for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: folder, create: true)
    defer { try? FileManager.default.removeItem(at: staging) }
    let archive = staging.appending(path: "keynook.tar.gz")
    try fetch(release.archive).write(to: archive)
    let expected = String(decoding: try fetch(release.checksum), as: UTF8.self)
      .split(separator: " ").first.map(String.init)?.lowercased()
    let actual = try output("/usr/bin/shasum", ["-a", "256", archive.path(percentEncoded: false)])
      .split(separator: " ").first.map(String.init)
    guard let expected, expected.count == 64, actual == expected else {
      throw KeynookError("The download doesn't match its published checksum; nothing was changed.")
    }
    try run(
      "/usr/bin/tar",
      [
        "-xzf", archive.path(percentEncoded: false), "-C", staging.path(percentEncoded: false),
        "keynook",
      ], quiet: true)
    let new = staging.appending(path: "keynook").path(percentEncoded: false)
    try run("/usr/bin/codesign", ["--verify", "--strict", new], quiet: true)
    let signature = try output("/usr/bin/codesign", ["-d", "--verbose=2", new])
    guard signature.contains("Identifier=com.tyldra.keynook") else {
      throw KeynookError("The download isn't signed as Keynook; nothing was changed.")
    }
    guard
      try output(new, ["--version"]).trimmingCharacters(in: .whitespacesAndNewlines)
        == release.version
    else {
      throw KeynookError("The download isn't Keynook \(release.version); nothing was changed.")
    }
    _ = try FileManager.default.replaceItemAt(binary, withItemAt: URL(filePath: new))
  }

  /// HTTPS from GitHub only, failing on an HTTP error, within a minute.
  private static func fetch(_ url: URL, accept: String? = nil) throws -> Data {
    guard url.scheme == "https", let host = url.host(),
      host == "github.com" || host.hasSuffix(".github.com") || host == "raw.githubusercontent.com"
    else {
      throw KeynookError("Refusing to download from \(url.absoluteString).")
    }
    var arguments = [
      "--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--max-time", "60",
    ]
    if let accept { arguments += ["--header", "Accept: \(accept)"] }
    arguments.append(url.absoluteString)
    let process = Process()
    process.executableURL = URL(filePath: "/usr/bin/curl")
    process.arguments = arguments
    let pipe = Pipe()
    process.standardOutput = pipe
    process.standardError = FileHandle.nullDevice
    try process.run()
    let data = (try? pipe.fileHandleForReading.readToEnd()) ?? Data()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else {
      throw KeynookError(
        "Couldn't reach GitHub to check for updates (curl exit \(process.terminationStatus)).")
    }
    return data
  }

  private static func run(_ tool: String, _ arguments: [String], quiet: Bool) throws {
    let process = Process()
    process.executableURL = URL(filePath: tool)
    process.arguments = arguments
    if quiet {
      process.standardOutput = FileHandle.nullDevice
      process.standardError = FileHandle.nullDevice
    }
    try process.run()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else {
      throw KeynookError(
        "\((tool as NSString).lastPathComponent) \(arguments.first ?? "") failed (exit \(process.terminationStatus))."
      )
    }
  }

  /// A tool's stdout and stderr together.
  private static func output(_ tool: String, _ arguments: [String]) throws -> String {
    let process = Process()
    process.executableURL = URL(filePath: tool)
    process.arguments = arguments
    let pipe = Pipe()
    process.standardOutput = pipe
    process.standardError = pipe
    try process.run()
    let data = (try? pipe.fileHandleForReading.readToEnd()) ?? Data()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else {
      throw KeynookError(
        "\((tool as NSString).lastPathComponent) failed (exit \(process.terminationStatus)).")
    }
    return String(decoding: data, as: UTF8.self)
  }
}
