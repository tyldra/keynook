public import Foundation

/// Where key values live.
public protocol SecretStore: Sendable {
  func value(for name: KeyName) throws -> SecretValue?
  func setValue(_ value: SecretValue, for name: KeyName) throws
  /// Returns false when there was nothing to remove.
  func removeValue(for name: KeyName) throws -> Bool
  /// Every name this store holds a value for, including ones no registry lists.
  func storedNames() throws -> [String]
}

/// Keeps values as generic passwords in the login Keychain, one item per key, with the service
/// `<prefix>.<NAME>`.
///
/// Keynook drives `/usr/bin/security` instead of calling Security.framework. A Keychain
/// item's access list trusts the program that wrote it, and `security` keeps one identity
/// across macOS updates, so reads never prompt. A self-built, ad hoc-signed binary gets a new
/// identity on every build and would ask for permission again after each one. Values reach
/// `security` on stdin, never in its arguments, so they don't show up in `ps`.
public struct KeychainStore: SecretStore {
  public static let defaultServicePrefix = "keynook"
  static let tool = "/usr/bin/security"
  /// `security` exits with this status when no item matches (errSecItemNotFound).
  static let itemNotFound: Int32 = 44
  static let lockedHint =
    "If the login Keychain is locked (over SSH, for example), unlock it with: security unlock-keychain"

  public let servicePrefix: String
  public let account: String
  private let runner: any CommandRunner

  public init(
    servicePrefix: String = defaultServicePrefix, account: String = NSUserName(),
    runner: any CommandRunner = SystemCommandRunner()
  ) {
    self.servicePrefix = servicePrefix
    self.account = account
    self.runner = runner
  }

  public func service(for name: KeyName) -> String { "\(servicePrefix).\(name.rawValue)" }

  public func value(for name: KeyName) throws -> SecretValue? {
    // -g rather than -w: -w prints any value that isn't plain ASCII as bare hex, which looks
    // the same as a value that is hex. -g marks hex with 0x.
    let result = try runner.run(
      Self.tool, ["find-generic-password", "-a", account, "-s", service(for: name), "-g"],
      input: nil)
    switch result.status {
    case 0:
      guard let text = Self.password(inFindOutput: result.stderrText) else {
        throw KeynookError("Couldn't read \(name) from the Keychain: security printed no value.")
      }
      do {
        return try SecretValue(text)
      } catch {
        throw KeynookError(
          "The Keychain item for \(name) holds a value Keynook can't use: \(error)",
          hint: "Replace it with: keynook set \(name)")
      }
    case Self.itemNotFound:
      return nil
    default:
      throw KeynookError(
        "Couldn't read \(name) from the Keychain: \(result.stderrText)", hint: Self.lockedHint)
    }
  }

  public func setValue(_ value: SecretValue, for name: KeyName) throws {
    let command = [
      "add-generic-password", "-U",
      "-a", Self.quoted(account),
      "-s", Self.quoted(service(for: name)),
      "-l", Self.quoted("Keynook: \(name)"),
      "-w", Self.quoted(value.exposed),
    ].joined(separator: " ")
    let result = try runner.run(Self.tool, ["-i"], input: Data((command + "\n").utf8))
    guard result.status == 0 else {
      throw KeynookError(
        "Couldn't save \(name) to the Keychain: \(result.stderrText)", hint: Self.lockedHint)
    }
    // Interactive mode parses the line itself, so read the item back rather than trust the exit
    // status alone.
    guard try self.value(for: name) == value else {
      throw KeynookError(
        "Saved \(name), but the Keychain returned a different value when read back.",
        hint: "Try again: keynook set \(name)")
    }
  }

  public func removeValue(for name: KeyName) throws -> Bool {
    let result = try runner.run(
      Self.tool, ["delete-generic-password", "-a", account, "-s", service(for: name)], input: nil)
    switch result.status {
    case 0: return true
    case Self.itemNotFound: return false
    default:
      throw KeynookError(
        "Couldn't remove \(name) from the Keychain: \(result.stderrText)", hint: Self.lockedHint)
    }
  }

  public func storedNames() throws -> [String] {
    // Without -d, dump-keychain lists item attributes only, never their values.
    let result = try runner.run(Self.tool, ["dump-keychain"], input: nil)
    guard result.status == 0 else {
      throw KeynookError(
        "Couldn't list Keychain items: \(result.stderrText)", hint: Self.lockedHint)
    }
    return Self.serviceNames(inDump: result.stdoutText, prefix: servicePrefix, account: account)
  }

  /// Quotes one word for `security -i`, which splits its input line like a shell: double
  /// quotes group a word, and a backslash escapes the next character.
  static func quoted(_ word: String) -> String {
    let escaped = word.replacingOccurrences(of: "\\", with: "\\\\")
      .replacingOccurrences(of: "\"", with: "\\\"")
    return "\"\(escaped)\""
  }

  /// The value in `security find-generic-password -g` output: `password: "text"` for
  /// printable ASCII, otherwise `password: 0x<hex>` with an escaped copy after it.
  static func password(inFindOutput output: String) -> String? {
    let marker = "password: "
    guard
      let line = output.split(separator: "\n").last(where: { $0.hasPrefix(marker) })?
        .dropFirst(marker.count)
    else { return nil }
    if line.hasPrefix("0x") {
      let hex = line.dropFirst(2).prefix { $0.isHexDigit }
      guard hex.count.isMultiple(of: 2) else { return nil }
      var bytes: [UInt8] = []
      var index = hex.startIndex
      while index < hex.endIndex {
        let next = hex.index(index, offsetBy: 2)
        guard let byte = UInt8(hex[index..<next], radix: 16) else { return nil }
        bytes.append(byte)
        index = next
      }
      return String(validating: bytes, as: UTF8.self)
    }
    guard line.count >= 2, line.hasPrefix("\""), line.hasSuffix("\"") else { return nil }
    return String(line.dropFirst().dropLast())
  }

  /// The key names in `security dump-keychain` output whose service starts with
  /// `prefix.` and whose account is `account`.
  static func serviceNames(inDump dump: String, prefix: String, account: String) -> [String] {
    var names: [String] = []
    var service: String?
    var itemAccount: String?
    func finishItem() {
      if let service, itemAccount == account, service.hasPrefix(prefix + ".") {
        names.append(String(service.dropFirst(prefix.count + 1)))
      }
      service = nil
      itemAccount = nil
    }
    for line in dump.split(separator: "\n", omittingEmptySubsequences: false) {
      if line.hasPrefix("keychain: ") {
        finishItem()
      } else if let value = attribute("svce", in: line) {
        service = value
      } else if let value = attribute("acct", in: line) {
        itemAccount = value
      }
    }
    finishItem()
    return names
  }

  private static func attribute(_ key: String, in line: Substring) -> String? {
    let marker = "\"\(key)\"<blob>=\""
    let trimmed = line.drop { $0 == " " }
    guard trimmed.hasPrefix(marker), trimmed.hasSuffix("\""), trimmed.count > marker.count else {
      return nil
    }
    return String(trimmed.dropFirst(marker.count).dropLast())
  }
}
