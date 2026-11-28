import Foundation
import Testing

@testable import KeynookCore

@Suite struct DotenvTests {
  func values(_ text: String) -> [String: Dotenv.Line.Content] {
    Dictionary(Dotenv.parse(text).compactMap { line in line.name.map { ($0, line.content) } }) {
      _, last in last
    }
  }

  @Test func readsTheUsualForms() {
    let parsed = values(
      #"""
      # comment
      PLAIN=abc123
      export EXPORTED=xyz
      SINGLE='it is $literal "here"'
      DOUBLE="say \"hi\" \$5 \\ \`"
      TRAILING=value   # a comment
      JOINED='a'"b"c
      """# + "\nCRLF=windows\r\n")
    #expect(parsed["PLAIN"] == .value("abc123"))
    #expect(parsed["EXPORTED"] == .value("xyz"))
    #expect(parsed["SINGLE"] == .value(#"it is $literal "here""#))
    #expect(parsed["DOUBLE"] == .value(#"say "hi" $5 \ `"#))
    #expect(parsed["TRAILING"] == .value("value"))
    #expect(parsed["JOINED"] == .value("abc"))
    #expect(parsed["CRLF"] == .value("windows"))
  }

  @Test func reportsWhatOnlyAShellCouldWorkOut() {
    let parsed = values(
      #"""
      FROM_HOME=$HOME/x
      COMMAND="$(keynook get X)"
      TICKS=`id`
      OPEN='never closed
      EMPTY=
      TWO=words here
      CHAINED=a;b
      """#)
    for name in ["FROM_HOME", "COMMAND", "TICKS", "OPEN", "EMPTY", "TWO", "CHAINED"] {
      guard case .unreadable = parsed[name] else {
        Issue.record("\(name) should be unreadable, got \(String(describing: parsed[name]))")
        continue
      }
    }
  }

  @Test func otherShellLinesHaveNoName() {
    let lines = Dotenv.parse("alias ll='ls -l'\nif true; then\nfi\n")
    #expect(lines.map(\.number) == [1, 2, 3])
    #expect(lines.allSatisfy { $0.name == nil })
  }

  @Test func reasonsNeverQuoteTheValue() {
    for line in Dotenv.parse("A=\"open-secret\nB='sk-secret\nC=sk two\nD=$SECRET_X\n") {
      guard case .unreadable(let reason) = line.content else { continue }
      #expect(!reason.contains("secret"))
    }
  }

  @Test func readsWhatEnvWrites() {
    let tricky = #"it's "quoted" $HOME \back ✓"#
    let text = EnvFormat.dotenv.render([(name("TRICKY"), secret(tricky)), (name("B"), secret("b"))])
    #expect(values(text) == ["TRICKY": .value(tricky), "B": .value("b")])
    let shell = EnvFormat.sh.render([(name("TRICKY"), secret(tricky))])
    #expect(values(shell) == ["TRICKY": .value(tricky)])
  }

  @Test func aSourcedDotenvFileRunsNothing() throws {
    let value = "ab'`touch pwned`$(touch pwned)"
    let text = EnvFormat.dotenv.render([(name("TRICKY"), secret(value))])
    #expect(text.contains("\\`touch pwned\\`") && text.contains("\\$(touch"))
    #expect(values(text) == ["TRICKY": .value(value)])
    // A shell that sources the file gets the value back, and runs no command.
    let directory = try TemporaryDirectory()
    let file = directory.url.appending(path: ".env")
    try text.write(to: file, atomically: true, encoding: .utf8)
    let shell = Process()
    shell.executableURL = URL(filePath: "/bin/sh")
    shell.currentDirectoryURL = directory.url
    shell.arguments = ["-c", "set -a; . ./.env; printf %s \"$TRICKY\""]
    let output = Pipe()
    shell.standardOutput = output
    try shell.run()
    shell.waitUntilExit()
    let printed = String(
      decoding: try output.fileHandleForReading.readToEnd() ?? Data(), as: UTF8.self)
    #expect(printed == value)
    #expect(
      !FileManager.default.fileExists(
        atPath: directory.url.appending(path: "pwned").path(percentEncoded: false)))
  }
}

@Suite struct PlainTextScanTests {
  @Test func findsLiteralKeysButNotCommands() throws {
    let directory = try TemporaryDirectory()
    let rc = directory.url.appending(path: ".zshrc")
    try """
    export PATH="$HOME/bin:$PATH"
    export GH_TOKEN=ghp_plain
    export OPENAI_API_KEY="$(keynook get OPENAI_API_KEY)"
    export STRIPE_SECRET='sk_live_x'
    export EDITOR=vim
    """.write(to: rc, atomically: true, encoding: .utf8)
    let scan = PlainTextScan(files: [rc, directory.url.appending(path: ".missing")])
    let findings = scan.findings(registered: [name("GH_TOKEN"), name("OPENAI_API_KEY")])
    #expect(findings.map(\.line) == [2, 4])
    #expect(findings.map(\.name) == ["GH_TOKEN", "STRIPE_SECRET"])
    #expect(findings.map(\.inKeynook) == [true, false])
  }

  @Test func zshFilesFollowZdotdir() {
    let home = URL(filePath: "/Users/me")
    let files = PlainTextScan.startupFiles(home: home, variables: ["ZDOTDIR": "/Users/me/.zsh"])
      .map { $0.path(percentEncoded: false) }
    #expect(files.contains("/Users/me/.zsh/.zshrc"))
    #expect(files.contains("/Users/me/.bashrc"))
    #expect(!files.contains("/Users/me/.zshrc"))
  }
}
