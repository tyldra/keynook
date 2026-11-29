import Foundation
import Testing

@testable import KeynookCore

@Suite struct ProjectTests {
  func name(_ raw: String) throws -> KeyName { try KeyName(raw) }

  @Test func readsNamesProfilesAndLines() throws {
    let file = try ProjectFile.parse(
      """
      # Names this project reads.
      STRIPE_SECRET_KEY
      DATABASE_URL   # the database

      [dev]
      [Prod]
      DATABASE_URL = NEON_PROD_URL
      SENTRY_DSN
      """)
    #expect(file.names == [try name("STRIPE_SECRET_KEY"), try name("DATABASE_URL")])
    #expect(file.profiles.map(\.name) == ["dev", "prod"])
    #expect(file.defaultProfile.name == "dev")
    let prod = try Profile("prod")
    #expect(
      file.lines[prod] == [
        ProjectFile.Line(variable: try name("DATABASE_URL"), key: try name("NEON_PROD_URL")),
        ProjectFile.Line(variable: try name("SENTRY_DSN"), key: nil),
      ])
  }

  @Test func namesTheLineOfAMistake() {
    #expect(throws: KeynookError.self) { try ProjectFile.parse("A_KEY = B_KEY") }
    #expect(throws: KeynookError("Line 2: A_KEY is listed twice.")) {
      try ProjectFile.parse("A_KEY\nA_KEY")
    }
    #expect(throws: KeynookError.self) { try ProjectFile.parse("[dev\n") }
    #expect(throws: KeynookError.self) { try ProjectFile.parse("[dev]\n[dev]") }
    #expect(throws: KeynookError.self) { try ProjectFile.parse("[my-env]") }
    #expect(throws: KeynookError.self) { try ProjectFile.parse("path") }
  }

  @Test func theStarterFileReadsBack() throws {
    let names = [try name("OPENAI_API_KEY")]
    let empty = try ProjectFile.parse(ProjectFile.starter(names: [], profiles: []))
    #expect(empty.names.isEmpty && empty.profiles.isEmpty)
    let file = try ProjectFile.parse(
      ProjectFile.starter(names: names, profiles: [try Profile("dev"), try Profile("prod")]))
    #expect(file.names == names && file.profiles.map(\.name) == ["dev", "prod"])
  }

  @Test func aProfileNamesItsKeysWithASuffix() throws {
    let prod = try Profile("PROD")
    #expect(prod.name == "prod" && prod.suffix == "_PROD")
    #expect(prod.variant(of: try name("API_KEY")) == (try name("API_KEY_PROD")))
    #expect(prod.base(of: try name("API_KEY_PROD")) == (try name("API_KEY")))
    #expect(prod.base(of: try name("API_KEY")) == nil)
    #expect(prod.base(of: try name("_PROD")) == nil)
    #expect(throws: KeynookError.self) { try Profile("1st") }
  }

  @Test func eachNameGetsTheProfilesKeyThenItsOwn() throws {
    let file = try ProjectFile.parse(
      """
      STRIPE_SECRET_KEY
      OPENAI_API_KEY
      SENTRY_DSN
      [dev]
      [prod]
      DATABASE_URL = NEON_PROD_URL
      """)
    let registered = try [
      "STRIPE_SECRET_KEY_DEV", "STRIPE_SECRET_KEY_PROD", "OPENAI_API_KEY", "NEON_PROD_URL",
      "REDIS_URL_PROD",
    ].map(name)
    let prod = Resolution(profile: try Profile("prod"), project: file, registered: registered)
    let found = Dictionary(uniqueKeysWithValues: prod.entries.map { ($0.variable.rawValue, $0) })
    #expect(found["STRIPE_SECRET_KEY"]?.key == (try name("STRIPE_SECRET_KEY_PROD")))
    #expect(found["OPENAI_API_KEY"]?.key == (try name("OPENAI_API_KEY")))
    #expect(found["DATABASE_URL"]?.key == (try name("NEON_PROD_URL")))
    #expect(found["DATABASE_URL"]?.source == .line)
    // A key named for the profile fills its name even when the file doesn't list it.
    #expect(found["REDIS_URL"]?.key == (try name("REDIS_URL_PROD")))
    // A name with no key says which one to add.
    #expect(found["SENTRY_DSN"]?.key == nil)
    #expect(found["SENTRY_DSN"]?.wanted == (try name("SENTRY_DSN_PROD")))
    let dev = Resolution(profile: .dev, project: file, registered: registered)
    #expect(
      dev.entries.first { $0.variable.rawValue == "STRIPE_SECRET_KEY" }?.key?.rawValue
        == "STRIPE_SECRET_KEY_DEV")
    #expect(!dev.entries.contains { $0.variable.rawValue == "DATABASE_URL" })
    // Without a project, only keys named for the profile count.
    let bare = Resolution(profile: try Profile("prod"), project: nil, registered: registered)
    #expect(bare.entries.map(\.variable.rawValue).sorted() == ["REDIS_URL", "STRIPE_SECRET_KEY"])
  }

  @Test func findsTheNearestProjectFileAbove() throws {
    let directory = try TemporaryDirectory()
    let inner = directory.url.appending(path: "app/src")
    try FileManager.default.createDirectory(at: inner, withIntermediateDirectories: true)
    #expect(Project.find(from: inner)?.file.deletingLastPathComponent().lastPathComponent != "app")
    try Data("A_KEY\n".utf8).write(to: directory.url.appending(path: "app/.keynook"))
    let found = try #require(Project.find(from: inner))
    #expect(found.file.deletingLastPathComponent().lastPathComponent == "app")
    #expect(found.digest.count == 64)
  }

  @Test func aProjectLoadsOnlyAsAllowed() throws {
    let directory = try TemporaryDirectory()
    let trust = ProjectTrust(directory: directory.url.appending(path: "config"))
    let file = directory.url.appending(path: ".keynook")
    try Data("A_KEY\n".utf8).write(to: file)
    var project = try #require(Project.find(from: directory.url))
    #expect(trust.status(of: project) == .notAllowed)
    try trust.allow(project)
    try trust.choose(try Profile("prod"), for: project)
    guard case .allowed(let record) = trust.status(of: project) else {
      Issue.record("Not allowed")
      return
    }
    #expect(record.profile == "prod")
    let mode =
      try FileManager.default.attributesOfItem(atPath: trust.file.path(percentEncoded: false))[
        .posixPermissions] as? Int
    #expect(mode == 0o600)
    // A changed file needs allowing again, and keeps the profile chosen.
    try Data("A_KEY\nB_KEY\n".utf8).write(to: file)
    project = try #require(Project.find(from: directory.url))
    #expect(trust.status(of: project) == .changed)
    try trust.allow(project)
    guard case .allowed(let again) = trust.status(of: project) else {
      Issue.record("Not allowed again")
      return
    }
    #expect(again.profile == "prod")
    try trust.deny(project)
    #expect(trust.status(of: project) == .notAllowed)
  }
}
