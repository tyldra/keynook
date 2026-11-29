import Foundation
import Testing

@testable import KeynookCore

@Suite struct OutputTests {
  static let tricky = #"it's "quoted" $HOME ${PATH} `id` \n back\slash ключ ✓"#

  @Test(arguments: ["/bin/zsh", "/bin/bash", "/bin/sh"])
  func shExportsRoundTripThroughTheShell(_ shell: String) throws {
    let script = EnvFormat.sh.render([(name("TRICKY"), secret(Self.tricky))])
    let output = try runShell(shell, script + #"printf '%s' "$TRICKY""#)
    #expect(output == Self.tricky)
  }

  @Test func dotenvQuotesValuesWithSingleQuotes() {
    #expect(EnvFormat.dotenv.render([(name("A"), secret("plain $x"))]) == "A='plain $x'\n")
    #expect(EnvFormat.dotenvQuoted(#"it's "x" $y \z"#) == #""it's \"x\" \$y \\z""#)
  }

  @Test func jsonHoldsEveryValue() throws {
    let text = EnvFormat.json.render([(name("B"), secret("2")), (name("A"), secret(Self.tricky))])
    let decoded = try JSONDecoder().decode([String: String].self, from: Data(text.utf8))
    #expect(decoded == ["A": Self.tricky, "B": "2"])
  }

  @Test func keychainQuotingEscapesQuotesAndBackslashes() {
    #expect(KeychainStore.quoted(#"a "b" \c"#) == #""a \"b\" \\c""#)
  }

  @Test func readsPasswordsInBothOfSecuritysFormats() {
    #expect(KeychainStore.password(inFindOutput: #"password: "plain""#) == "plain")
    #expect(KeychainStore.password(inFindOutput: #"password: "trailing """#) == #"trailing ""#)
    #expect(KeychainStore.password(inFindOutput: "password: 0xD0BAD0BBD18ED187") == "ключ")
    #expect(
      KeychainStore.password(inFindOutput: #"password: 0x6974277320227122205C62  "it's "q" \134b""#)
        == #"it's "q" \b"#)
    #expect(KeychainStore.password(inFindOutput: "nothing here") == nil)
  }

  @Test func readsKeynookItemsFromAKeychainDump() {
    let dump = """
      keychain: "/Users/me/Library/Keychains/login.keychain-db"
      class: "genp"
      attributes:
          "acct"<blob>="me"
          "svce"<blob>="keynook.GH_TOKEN"
      keychain: "/Users/me/Library/Keychains/login.keychain-db"
      class: "genp"
      attributes:
          "acct"<blob>="someone-else"
          "svce"<blob>="keynook.OTHER"
      keychain: "/Users/me/Library/Keychains/login.keychain-db"
      class: "genp"
      attributes:
          "acct"<blob>="me"
          "svce"<blob>="keynookish.NOPE"
      keychain: "/Users/me/Library/Keychains/login.keychain-db"
      class: "genp"
      attributes:
          "acct"<blob>="me"
          "svce"<blob>="keynook.EXA_API_KEY"
      """
    #expect(
      KeychainStore.serviceNames(inDump: dump, prefix: "keynook", account: "me")
        == ["GH_TOKEN", "EXA_API_KEY"])
  }

  @Test func loginAgentRunsPublishQuietly() throws {
    let agent = LoginAgent(home: URL(filePath: "/Users/me"))
    let data = try agent.propertyList(executable: "/Users/me/.local/bin/keynook")
    struct Agent: Decodable {
      let label: String
      let programArguments: [String]
      let runAtLoad: Bool

      enum CodingKeys: String, CodingKey {
        case label = "Label"
        case programArguments = "ProgramArguments"
        case runAtLoad = "RunAtLoad"
      }
    }
    let plist = try PropertyListDecoder().decode(Agent.self, from: data)
    #expect(plist.label == "keynook.publish")
    #expect(plist.programArguments == ["/Users/me/.local/bin/keynook", "publish", "--quiet"])
    #expect(plist.runAtLoad)
    #expect(
      agent.plistFile.path(percentEncoded: false)
        == "/Users/me/Library/LaunchAgents/keynook.publish.plist")
  }

  @Test func environmentPicksTheConfigFolder() {
    let home = URL(filePath: "/Users/me")
    #expect(
      KeynookEnvironment(variables: [:], home: home).registryFile.path(percentEncoded: false)
        == "/Users/me/.config/keynook/keys")
    #expect(
      KeynookEnvironment(variables: ["XDG_CONFIG_HOME": "/x"], home: home).registryFile.path(
        percentEncoded: false)
        == "/x/keynook/keys")
    let custom = KeynookEnvironment(
      variables: ["KEYNOOK_CONFIG_DIR": "/tmp/k", "KEYNOOK_SERVICE_PREFIX": "test"], home: home)
    #expect(custom.registryFile.path(percentEncoded: false) == "/tmp/k/keys")
    #expect(custom.servicePrefix == "test")
    #expect(
      custom.display(home.appending(path: ".config/keynook/keys")) == "~/.config/keynook/keys")
    // The real home folder comes as a folder URL, whose path ends in "/".
    let folderHome = URL(filePath: "/Users/me", directoryHint: .isDirectory)
    #expect(
      KeynookEnvironment(variables: [:], home: folderHome).display(
        folderHome.appending(path: ".config/keynook/keys")) == "~/.config/keynook/keys")
  }
}

@Suite struct ShellIntegrationTests {
  /// A stand-in keynook that prints one export for `env` and records each call.
  func fakeKeynook(in directory: URL) throws -> String {
    let path = directory.appending(path: "keynook").path(percentEncoded: false)
    let script = """
      #!/bin/sh
      echo call >> '\(directory.path(percentEncoded: false))/calls'
      [ "$1" = env ] && printf '%s\\n' "export FAKE_KEY='loaded value'"
      exit 0
      """
    try script.write(toFile: path, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: path)
    return path
  }

  @Test(arguments: Shell.allCases)
  func isValidShellSyntax(_ shell: Shell) throws {
    let script = shell.integration(executable: "/opt/it's here/keynook")
    _ = try runShell("/bin/\(shell.rawValue)", "set -n\n" + script)
  }

  @Test func zshLoadsKeysOnceBeforeTheFirstCommand() throws {
    let directory = try TemporaryDirectory()
    let fake = try fakeKeynook(in: directory.url)
    let output = try runShell(
      "/bin/zsh",
      Shell.zsh.integration(executable: fake) + """
        print -r -- "before:${FAKE_KEY-unset}"
        _keynook_load; _keynook_load
        print -r -- "after:$FAKE_KEY"
        """)
    #expect(output == "before:unset\nafter:loaded value\n")
    let calls = try String(contentsOf: directory.url.appending(path: "calls"), encoding: .utf8)
    #expect(calls == "call\n")
  }

  @Test(arguments: Shell.allCases)
  func removeUnsetsTheKeyInTheShell(_ shell: Shell) throws {
    let directory = try TemporaryDirectory()
    let fake = try fakeKeynook(in: directory.url)
    let output = try runShell(
      "/bin/\(shell.rawValue)",
      shell.integration(executable: fake) + """
        export GONE_KEY=still-here
        keynook remove --yes GONE_KEY
        echo "gone:${GONE_KEY-unset} fake:$FAKE_KEY"
        """)
    #expect(output == "gone:unset fake:loaded value\n")
  }
  @Test(arguments: Shell.allCases)
  func narrowingTheScopeUnsetsTheKeyInTheShell(_ shell: Shell) throws {
    let directory = try TemporaryDirectory()
    let fake = try fakeKeynook(in: directory.url)
    let output = try runShell(
      "/bin/\(shell.rawValue)",
      shell.integration(executable: fake) + """
        export NARROW_KEY=still-here
        keynook scope NARROW_KEY on-demand
        echo "narrow:${NARROW_KEY-unset} fake:$FAKE_KEY"
        """)
    #expect(output == "narrow:unset fake:loaded value\n")
  }
  @Test(arguments: Shell.allCases)
  func enteringAndLeavingAProjectLoadsItsNames(_ shell: Shell) throws {
    let directory = try TemporaryDirectory()
    let folder = directory.url.path(percentEncoded: false)
    let path = directory.url.appending(path: "keynook").path(percentEncoded: false)
    // A stand-in keynook whose env adds PROJECT_KEY in a folder with a .keynook.
    try """
    #!/bin/sh
    echo call >> '\(folder)/calls'
    if [ "$1" = env ]; then
      echo "export SHELL_KEY='s'"
      [ -f .keynook ] && echo "export PROJECT_KEY='p'"
    fi
    exit 0
    """.write(toFile: path, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: path)
    try FileManager.default.createDirectory(
      at: directory.url.appending(path: "app/src"), withIntermediateDirectories: true)
    try Data("PROJECT_KEY\n".utf8).write(to: directory.url.appending(path: "app/.keynook"))
    // zsh reloads on the directory change; bash before its next prompt.
    let prompt = shell == .bash ? "_keynook_prompt" : ":"
    let output = try runShell(
      "/bin/\(shell.rawValue)",
      shell.integration(executable: path) + """
        cd '\(folder)'; _keynook_loaded=0; _keynook_load
        cd app; \(prompt)
        echo "in:${PROJECT_KEY-unset}"
        cd src; \(prompt)
        cd ../..; \(prompt)
        echo "out:${PROJECT_KEY-unset} shell:$SHELL_KEY"
        """)
    #expect(output.hasSuffix("in:p\nout:unset shell:s\n"))
    // Moving inside the project loaded nothing again.
    let calls = try String(contentsOf: directory.url.appending(path: "calls"), encoding: .utf8)
    #expect(calls.split(separator: "\n").count == (shell == .bash ? 4 : 3))
  }

  @Test(arguments: Shell.allCases)
  func aChangeMadeElsewhereReloadsAtTheNextCommand(_ shell: Shell) throws {
    let directory = try TemporaryDirectory()
    let folder = directory.url.path(percentEncoded: false)
    let path = directory.url.appending(path: "keynook").path(percentEncoded: false)
    try """
    #!/bin/sh
    [ "$1" = env ] && cat '\(folder)/env'
    exit 0
    """.write(toFile: path, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: path)
    // zsh loads before a command; bash before a prompt.
    let next = shell == .bash ? "_keynook_prompt" : "_keynook_load"
    let output = try runShell(
      "/bin/\(shell.rawValue)",
      "export KEYNOOK_CONFIG_DIR='\(folder)'\n" + shell.integration(executable: path) + """
        echo "export SOME_KEY='dev'" > '\(folder)/env'
        _keynook_loaded=0; _keynook_load
        echo "a:$SOME_KEY"
        echo "export SOME_KEY='prod'" > '\(folder)/env'
        \(next)
        echo "b:$SOME_KEY"
        echo one > '\(folder)/changed'
        \(next)
        echo "c:$SOME_KEY"
        """)
    #expect(output == "a:dev\nb:dev\nc:prod\n")
  }

  @Test(arguments: Shell.allCases)
  func profileHereSwitchesOnlyThisTerminal(_ shell: Shell) throws {
    let directory = try TemporaryDirectory()
    let path = directory.url.appending(path: "keynook").path(percentEncoded: false)
    // A stand-in keynook whose env says which profile it was given.
    try """
    #!/bin/sh
    [ "$1" = env ] && echo "export WHICH='${KEYNOOK_PROFILE-folder}'"
    exit 0
    """.write(toFile: path, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: path)
    let output = try runShell(
      "/bin/\(shell.rawValue)",
      shell.integration(executable: path) + """
        _keynook_loaded=0; _keynook_load
        echo "a:$WHICH"
        keynook profile prod --here
        echo "b:$WHICH:${KEYNOOK_PROFILE-unset}"
        keynook profile dev
        echo "c:$WHICH:${KEYNOOK_PROFILE-unset}"
        keynook profile --here --reset
        echo "d:$WHICH:${KEYNOOK_PROFILE-unset}"
        """)
    #expect(output == "a:folder\nb:prod:prod\nc:prod:prod\nd:folder:unset\n")
  }

  @Test(arguments: Shell.allCases)
  func keysRemovedInTheScreenLeaveTheShell(_ shell: Shell) throws {
    let directory = try TemporaryDirectory()
    let folder = directory.url.path(percentEncoded: false)
    let path = directory.url.appending(path: "keynook").path(percentEncoded: false)
    // A stand-in keynook whose env prints whatever the file "env" holds.
    try """
    #!/bin/sh
    [ "$1" = env ] && cat '\(folder)/env'
    exit 0
    """.write(toFile: path, atomically: true, encoding: .utf8)
    try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: path)
    let output = try runShell(
      "/bin/\(shell.rawValue)",
      shell.integration(executable: path) + """
        printf '%s\\n' "export KEPT_KEY='a'" "export GONE_KEY='b'" > '\(folder)/env'
        _keynook_loaded=0; _keynook_load
        printf '%s\\n' "export KEPT_KEY='a'" > '\(folder)/env'
        keynook
        echo "kept:${KEPT_KEY-unset} gone:${GONE_KEY-unset}"
        """)
    #expect(output == "kept:a gone:unset\n")
  }
}
