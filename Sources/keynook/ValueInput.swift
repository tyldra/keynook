import AppKit
import ArgumentParser
import KeynookCore

/// Where a new value comes from: the clipboard with --paste, a pipe, or a hidden prompt.
struct ValueInput: ParsableArguments {
  @Flag(help: "Read the value from the clipboard instead of asking for it.")
  var paste = false

  /// macOS terminals hand a program at most 1,024 bytes per typed line, so a longer paste into
  /// the prompt arrives cut off.
  private static let terminalLineLimit = 1023

  func read(for name: KeyName) throws -> SecretValue {
    let raw: String
    if paste {
      guard let text = NSPasteboard.general.string(forType: .string) else {
        throw KeynookError("The clipboard has no text.")
      }
      raw = text
    } else if !Terminal.isTerminal(STDIN_FILENO) {
      do {
        raw = String(decoding: try FileHandle.standardInput.readToEnd() ?? Data(), as: UTF8.self)
      } catch {
        throw KeynookError(
          "Couldn't read the value from standard input: \(error.localizedDescription)")
      }
    } else {
      raw = try Terminal.readHidden(prompt: "Value for \(name) (hidden): ")
      if raw.utf8.count >= Self.terminalLineLimit {
        throw KeynookError(
          "The value may have been cut off: the terminal passes at most 1,024 characters per line.",
          hint: "Copy it and run: keynook set \(name) --paste")
      }
    }
    do {
      return try SecretValue(raw.trimmingCharacters(in: .whitespacesAndNewlines))
    } catch {
      throw KeynookError("Nothing saved for \(name). \(error.description)")
    }
  }
}

/// Tells the person what happened to the session after a change was saved.
func reportPublication(_ publication: Publication) {
  switch publication {
  case .published:
    Terminal.say("Apps you open from now on get it. Apps already running keep their old copy.")
  case .keptOutOfApps:
    break
  case .failed(let error):
    Terminal.warn("Saved, but apps won't see it yet: \(error.message)")
    Terminal.say("Retry with: keynook publish")
  }
}
