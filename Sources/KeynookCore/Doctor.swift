import Foundation

/// One finding from `keynook doctor`.
public struct DoctorCheck: Sendable, Equatable {
  public enum Level: Sendable, Equatable, Comparable {
    case ok
    case warning
    case failure
  }

  public let title: String
  public let level: Level
  public let summary: String
  public let fix: String?

  public init(_ title: String, _ level: Level, _ summary: String, fix: String? = nil) {
    self.title = title
    self.level = level
    self.summary = summary
    self.fix = fix
  }
}

/// Checks each place a key passes through, from the registry to the shell, and names the
/// command that fixes what it finds. It never reads out a value.
public struct Doctor: Sendable {
  public let vault: Vault
  public let agent: LoginAgent
  public let environment: KeynookEnvironment
  /// The path this `keynook` runs from.
  public let executable: String
  /// `KEYNOOK_SHELL` from the shell that ran `doctor`, set by the shell integration.
  public let shell: String?
  /// The shell startup files to search for keys written in plain text.
  public let plainText: PlainTextScan

  public init(
    vault: Vault, agent: LoginAgent, environment: KeynookEnvironment, executable: String,
    shell: String?, plainText: PlainTextScan
  ) {
    self.vault = vault
    self.agent = agent
    self.environment = environment
    self.executable = executable
    self.shell = shell
    self.plainText = plainText
  }

  public func run() -> [DoctorCheck] {
    let contents: Registry.Contents
    do {
      contents = try vault.registry.load()
    } catch {
      return [DoctorCheck("Registry", .failure, KeynookError.wrapping(error).message)]
    }
    let statuses = vault.status(of: contents.entries)
    return [
      registry(contents),
      keychain(statuses),
      session(statuses),
      loginAgent(),
      shellIntegration(),
      installation(),
      plainTextCopies(Set(contents.names)),
    ]
  }

  private func registry(_ contents: Registry.Contents) -> DoctorCheck {
    let place = environment.display(vault.registry.file)
    if !contents.problems.isEmpty {
      let lines = contents.problems.map(\.description).joined(separator: "; ")
      return DoctorCheck(
        "Registry", .failure, "\(place) has lines Keynook can't read: \(lines)",
        fix: "Edit \(place) and fix or delete those lines.")
    }
    if contents.names.isEmpty {
      return DoctorCheck(
        "Registry", .warning, "No keys in \(place) yet.", fix: "keynook add NAME")
    }
    return DoctorCheck("Registry", .ok, "\(count(contents.names.count)) in \(place)")
  }

  private func keychain(_ statuses: [KeyStatus]) -> DoctorCheck {
    let missing = statuses.filter { $0.stored == .missing }.map(\.name)
    let unreadable = statuses.compactMap { status -> (KeyName, KeynookError)? in
      if case .failed(let error) = status.stored { return (status.name, error) }
      return nil
    }
    if let (name, error) = unreadable.first {
      return DoctorCheck(
        "Keychain", .failure,
        "Couldn't read \(names(unreadable.map(\.0))): \(error.message)",
        fix: error.hint ?? "keynook get \(name) --reveal")
    }
    if let first = missing.first {
      return DoctorCheck(
        "Keychain", .failure, "No value stored for \(names(missing)).", fix: "keynook set \(first)")
    }
    let registered = Set(statuses.map(\.name.rawValue))
    let untracked: [String]
    do {
      untracked = try vault.store.storedNames().filter { !registered.contains($0) }.sorted()
    } catch {
      return DoctorCheck(
        "Keychain", .warning,
        "Couldn't list Keychain items: \(KeynookError.wrapping(error).message)")
    }
    if let first = untracked.first {
      return DoctorCheck(
        "Keychain", .warning,
        "Keychain items with no entry in the registry: \(untracked.joined(separator: ", ")).",
        fix: "Add one back with keynook add \(first), or delete it in Keychain Access.")
    }
    return DoctorCheck("Keychain", .ok, "Every key has a value.")
  }

  private func session(_ statuses: [KeyStatus]) -> DoctorCheck {
    var stale: [KeyName] = []
    var absent: [KeyName] = []
    var lingering: [KeyName] = []
    for status in statuses where status.needsPublish {
      if case .unknown(let error) = status.session {
        return DoctorCheck("Apps", .warning, "Couldn't read the login session: \(error.message)")
      }
      if !status.scope.reachesApps {
        lingering.append(status.name)
      } else if status.session == .absent {
        absent.append(status.name)
      } else {
        stale.append(status.name)
      }
    }
    if !lingering.isEmpty {
      return DoctorCheck(
        "Apps", .warning,
        "Apps opened now still get \(names(lingering)), which their scope keeps out of apps.",
        fix: "keynook publish")
    }
    if !stale.isEmpty || !absent.isEmpty {
      var parts: [String] = []
      if !stale.isEmpty { parts.append("out of date: \(names(stale))") }
      if !absent.isEmpty { parts.append("not published: \(names(absent))") }
      return DoctorCheck(
        "Apps", .warning, "Apps opened now would miss keys (\(parts.joined(separator: "; "))).",
        fix: "keynook publish")
    }
    let forApps = statuses.filter(\.scope.reachesApps).count
    if forApps == statuses.count {
      return DoctorCheck("Apps", .ok, "Apps opened now get every key.")
    }
    return DoctorCheck(
      "Apps", .ok,
      "Apps opened now get \(count(forApps)); scope keeps \(count(statuses.count - forApps)) out of apps."
    )
  }

  private func loginAgent() -> DoctorCheck {
    switch agent.status() {
    case .notInstalled:
      return DoctorCheck(
        "Login agent", .warning, "Not installed, so apps won't get keys after you log in again.",
        fix: "keynook agent install")
    case .installed(let program, let loaded):
      guard let program, FileManager.default.isExecutableFile(atPath: program) else {
        return DoctorCheck(
          "Login agent", .failure,
          "It runs a keynook that no longer exists (\(program ?? "none")).",
          fix: "keynook agent install")
      }
      if program != executable {
        return DoctorCheck(
          "Login agent", .warning, "It runs \(program), not this keynook (\(executable)).",
          fix: "\(executable) agent install")
      }
      if !loaded {
        return DoctorCheck(
          "Login agent", .warning, "Installed but not loaded.", fix: "keynook agent install")
      }
      return DoctorCheck("Login agent", .ok, "Publishes keys at each login.")
    }
  }

  private func shellIntegration() -> DoctorCheck {
    guard let shell else {
      return DoctorCheck(
        "Shell", .warning, "This shell didn't load Keynook, so it may hold old values.",
        fix: "Add eval \"$(keynook init zsh)\" to ~/.zshrc and open a new terminal.")
    }
    return DoctorCheck("Shell", .ok, "Loaded in this \(shell) shell.")
  }

  private func installation() -> DoctorCheck {
    let buildFolders = ["/.build/", "/DerivedData/"]
    if buildFolders.contains(where: executable.contains) {
      return DoctorCheck(
        "Install", .warning,
        "This keynook is a build output (\(executable)); rebuilding replaces it.",
        fix: "Install it with ./scripts/install.sh and use that copy.")
    }
    return DoctorCheck("Install", .ok, environment.display(URL(filePath: executable)))
  }

  private func plainTextCopies(_ registered: Set<KeyName>) -> DoctorCheck {
    let findings = plainText.findings(registered: registered)
    guard !findings.isEmpty else {
      return DoctorCheck("Plain text", .ok, "No keys written out in your shell startup files.")
    }
    let places = findings.map { "\(environment.display($0.file)) line \($0.line) (\($0.name))" }
    let outside = findings.filter { !$0.inKeynook }
    var fixes: [String] = []
    let byFile = Dictionary(grouping: outside, by: \.file)
    for file in plainText.files {
      guard let found = byFile[file] else { continue }
      let only = found.map { "--only \($0.name)" }.joined(separator: " ")
      fixes.append("keynook import \(environment.display(file)) \(only)")
    }
    let fix =
      fixes.isEmpty
      ? "Delete those lines: Keynook already gives these keys to your shells."
      : "Move them into Keynook with \(fixes.joined(separator: "; ")), then delete the lines."
    return DoctorCheck(
      "Plain text", .warning, "Keys written out in plain text: \(places.joined(separator: ", ")).",
      fix: fix)
  }

  private func count(_ number: Int) -> String { number == 1 ? "1 key" : "\(number) keys" }

  private func names(_ names: [KeyName]) -> String {
    names.map(\.rawValue).joined(separator: ", ")
  }
}
