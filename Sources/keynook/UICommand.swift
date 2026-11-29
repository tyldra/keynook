import ArgumentParser
import Foundation
import KeynookCore
import KeynookTUI

/// The full-screen key manager. Plain keynook opens it in a terminal and lists the keys
/// anywhere else, so scripts that run keynook on its own keep getting the list.
struct UI: ParsableCommand {
  static let configuration = CommandConfiguration(
    commandName: "ui",
    abstract: "Open the full-screen key manager. Plain keynook opens it too.",
    discussion: """
      Move with the arrow keys, press enter to copy a value, and ? for every key. Values never \
      appear on the screen until you press tab.
      """)

  func run() throws {
    guard KeynookUI.isAvailable else {
      let list = try List.parse([])
      try list.run()
      return
    }
    let context = Context.current()
    let services = ScreenServices(
      vault: context.vault,
      copy: { name, value in
        let changeCount = Clipboard.copyConcealed(value.exposed)
        try Clipboard.scheduleClear(
          executable: context.executable, changeCount: changeCount,
          after: PreferenceStore(directory: context.environment.configDirectory).load()
            .clipboardSeconds)
      },
      checks: { makeDoctor(context).run() },
      readFile: { path in
        let url = URL(filePath: (path as NSString).expandingTildeInPath)
        do {
          return try String(contentsOf: url, encoding: .utf8)
        } catch {
          throw KeynookError("Couldn't read \(path): \(error.localizedDescription)")
        }
      },
      settings: settingsAccess(context),
      export: { path in try Lifecycle.export(context, to: path) },
      plainTextKeys: { plainTextKeys(context) })
    Updates.checkInBackground(executable: context.executable)
    // The first time, offer to connect terminals and apps, unless something already is.
    let preferences = PreferenceStore(directory: context.environment.configDirectory).load()
    let connected =
      Lifecycle.shells(context).contains(where: \.isInstalled)
      || { if case .installed = context.agent.status() { true } else { false } }()
    let offerSetup = !preferences.setupOffered && !connected
    // A newer version opens its own dialog once; after that the status line mentions it.
    let updates = UpdateStore(directory: context.environment.configDirectory).load()
    let newer = updates.latest.flatMap { Release.isNewer($0, than: Keynook.version) ? $0 : nil }
    let offerUpdate = offerSetup || updates.offered == newer ? nil : newer
    let exit = try KeynookUI.run(
      services: services, announcement: offerUpdate == nil ? Updates.announcement() : nil,
      offerSetup: offerSetup, offerUpdate: offerUpdate)
    switch exit {
    case .quit: break
    case .uninstall:
      Lifecycle.report(Lifecycle.uninstall(context))
      // Ends here, so no update check writes Keynook's files back.
      throw ExitCode.success
    case .update:
      try Lifecycle.requireReal(context, "the program")
      let release = try Updates.latest()
      try Updates.install(release, executable: context.executable, quiet: false)
      Terminal.say("Opening Keynook \(release.version)…")
      // SAFETY: the strdup copy stays alive until execv replaces the process; when execv fails
      // the copy leaks for the few moments before this process exits.
      let argv = unsafe [strdup(context.executable), nil]
      ProcessHardening.restore()
      _ = unsafe execv(context.executable, argv)
      Terminal.say("Updated. Run keynook to open the new version.")
    }
  }

  /// Startup files that set keys in plain text, counted by file; names only, never values.
  private func plainTextKeys(_ context: Context) -> [FoundKeys] {
    let scan = PlainTextScan(
      files: PlainTextScan.startupFiles(
        home: context.environment.home, variables: ProcessInfo.processInfo.environment))
    let registered = Set((try? context.vault.names()) ?? [])
    let byFile = Dictionary(grouping: scan.findings(registered: registered), by: \.file)
    let shell = Lifecycle.shell(context)
    return byFile.keys.sorted { $0.path(percentEncoded: false) < $1.path(percentEncoded: false) }
      .map { file in
        FoundKeys(
          file: shell.display(file), path: file.path(percentEncoded: false),
          count: Set(byFile[file, default: []].map(\.name)).count)
      }
  }

  /// Settings in the screen: the login agent, automatic updates and the clipboard timer, each
  /// stored where the matching command keeps it.
  private func settingsAccess(_ context: Context) -> SettingsAccess {
    let directory = context.environment.configDirectory
    let updates = UpdateStore(directory: directory)
    let preferences = PreferenceStore(directory: directory)
    return SettingsAccess(
      load: {
        let state = updates.load()
        let newer = state.latest.flatMap {
          Release.isNewer($0, than: Keynook.version) ? $0 : nil
        }
        let installed =
          if case .installed = context.agent.status() { true } else { false }
        let shell = Lifecycle.shell(context)
        let preview = context.environment.isPreview
        return SettingsState(
          terminals: !preview && shell.isInstalled, shellFile: shell.display(shell.file),
          openAtLogin: !preview && installed, automaticUpdates: state.automatic,
          clipboardSeconds: preferences.load().clipboardSeconds,
          shellReady: ProcessInfo.processInfo.environment["KEYNOOK_SHELL"] != nil,
          version: Keynook.version, newerVersion: newer,
          keyCount: (try? context.vault.names().count) ?? 0, accent: preferences.load().accent,
          profile: preferences.load().profile)
      },
      apply: { change in
        switch change {
        case .terminals(let on): try Lifecycle.setTerminals(on, context)
        case .setupOffered:
          var saved = preferences.load()
          saved.setupOffered = true
          try preferences.save(saved)
        case .updateOffered(let version):
          var state = updates.load()
          state.offered = version
          try updates.save(state)
        case .openAtLogin(let on):
          try Lifecycle.requireReal(context, "the login item")
          if on {
            try context.agent.install(executable: context.executable)
          } else {
            _ = try context.agent.uninstall()
          }
        case .automaticUpdates(let on):
          var state = updates.load()
          state.automatic = on
          state.automaticChosen = true
          try updates.save(state)
        case .clipboardSeconds(let seconds):
          var saved = preferences.load()
          saved.clipboardSeconds = seconds
          try preferences.save(saved)
        case .accent(let accent):
          var saved = preferences.load()
          saved.accent = accent
          try preferences.save(saved)
        case .profile(let profile):
          var saved = preferences.load()
          saved.profile = try profile.map { try Profile($0).name }
          try preferences.save(saved)
          _ = try context.vault.publishAll()
          context.keysChanged()
        }
      },
      checkForUpdate: {
        let release = try Updates.latest()
        var state = updates.load()
        state.checked = Date()
        state.latest = release.version
        try? updates.save(state)
        return Release.isNewer(release.version, than: Keynook.version) ? release.version : nil
      })
  }
}
