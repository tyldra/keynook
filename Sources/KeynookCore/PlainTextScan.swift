public import Foundation

/// Finds keys written out in plain text in shell startup files, where every program that
/// reads the file, every backup and every dotfiles repository gets a copy.
public struct PlainTextScan: Sendable {
  /// A line that sets a key to a literal value.
  public struct Finding: Sendable, Equatable {
    public let file: URL
    public let line: Int
    public let name: String
    /// Whether Keynook already holds this key, so the line is only a stale copy.
    public let inKeynook: Bool
  }

  /// Name endings that usually mean a secret.
  static let secretSuffixes = ["_KEY", "_TOKEN", "_SECRET", "_PASSWORD", "_PAT"]

  public let files: [URL]

  public init(files: [URL]) {
    self.files = files
  }

  /// The shell startup files of zsh and bash under `home`, using `ZDOTDIR` for zsh when it
  /// is set.
  public static func startupFiles(home: URL, variables: [String: String]) -> [URL] {
    let zsh = variables["ZDOTDIR"].map { URL(filePath: $0, directoryHint: .isDirectory) } ?? home
    return [".zshenv", ".zprofile", ".zshrc", ".zlogin"].map { zsh.appending(path: $0) }
      + [".bash_profile", ".bashrc", ".profile"].map { home.appending(path: $0) }
  }

  /// Lines that set a registered key, or a variable whose name looks like a secret, to a
  /// literal value. Lines that take the value from a command, such as
  /// `export X=$(keynook get X)`, hold no secret and aren't reported.
  public func findings(registered: Set<KeyName>) -> [Finding] {
    var findings: [Finding] = []
    for file in files {
      guard let text = try? String(contentsOf: file, encoding: .utf8) else { continue }
      for line in Dotenv.parse(text) {
        guard let name = line.name, case .value = line.content else { continue }
        let key = try? KeyName(name)
        let inKeynook = key.map(registered.contains) ?? false
        guard inKeynook || Self.looksSecret(name) else { continue }
        findings.append(Finding(file: file, line: line.number, name: name, inKeynook: inKeynook))
      }
    }
    return findings
  }

  static func looksSecret(_ name: String) -> Bool {
    let upper = name.uppercased()
    return secretSuffixes.contains { upper.hasSuffix($0) }
  }
}
