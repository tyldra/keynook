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
      appear on the screen.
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
        context.recordAccess(.copy, keys: [name])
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
      published: { context.recordAccess(.publish, keys: $0) },
      settings: settingsAccess(context),
      export: { path in try Lifecycle.export(context, to: path) },
      plainTextKeys: { plainTextKeys(context) })
    Updates.checkInBackground(executable: context.executable)
    // The first time, offer to connect terminals and apps, unless something already is.
    let preferences = PreferenceStore(directory: context.environment.configDirectory).load()
    let connected =
      Lifecycle.shells(context).contains(where: \.isInstalled)
      || { if case .installed = context.agent.status() { true } else { false } }()
    let exit = try KeynookUI.run(
      services: services, announcement: Updates.announcement(),
      offerSetup: !preferences.setupOffered && !connected)
    if exit == .uninstall {
      Lifecycle.report(Lifecycle.uninstall(context))
      // Ends here, so no update check writes Keynook's files back.
      throw ExitCode.success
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
          keyCount: (try? context.vault.names().count) ?? 0)
      },
      apply: { change in
        switch change {
        case .terminals(let on): try Lifecycle.setTerminals(on, context)
        case .setupOffered:
          var saved = preferences.load()
          saved.setupOffered = true
          try preferences.save(saved)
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
          try updates.save(state)
        case .clipboardSeconds(let seconds):
          var saved = preferences.load()
          saved.clipboardSeconds = seconds
          try preferences.save(saved)
        }
      })
  }
}
