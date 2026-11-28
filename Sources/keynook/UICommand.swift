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
      settings: settingsAccess(context))
    Updates.checkInBackground(executable: context.executable)
    try KeynookUI.run(services: services, announcement: Updates.announcement())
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
        return SettingsState(
          openAtLogin: installed, automaticUpdates: state.automatic,
          clipboardSeconds: preferences.load().clipboardSeconds,
          shellReady: ProcessInfo.processInfo.environment["KEYNOOK_SHELL"] != nil,
          version: Keynook.version, newerVersion: newer)
      },
      apply: { change in
        switch change {
        case .openAtLogin(true): try context.agent.install(executable: context.executable)
        case .openAtLogin(false): _ = try context.agent.uninstall()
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
