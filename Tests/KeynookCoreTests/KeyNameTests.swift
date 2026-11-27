import Testing

@testable import KeynookCore

@Suite struct KeyNameTests {
  @Test(arguments: ["GH_TOKEN", "_1", "A", "API_KEY_21ST_DEV", "OPENAI_API_KEY"])
  func acceptsEnvironmentVariableNames(_ raw: String) throws {
    #expect(try KeyName(raw).rawValue == raw)
  }

  @Test func rejectsAnEmptyName() {
    #expect(throws: KeyNameError.empty) { try KeyName("") }
  }

  @Test func suggestsTheNameThatWasMeant() {
    #expect(throws: KeyNameError.invalidCharacters("gh-token", suggestion: "GH_TOKEN")) {
      try KeyName("gh-token")
    }
  }

  @Test func rejectsALeadingDigit() {
    #expect(throws: KeyNameError.startsWithDigit("21ST_KEY")) { try KeyName("21ST_KEY") }
  }

  @Test(arguments: [
    "PATH", "HOME", "DYLD_INSERT_LIBRARIES", "LD_PRELOAD", "LC_ALL", "KEYNOOK_SHELL",
  ])
  func refusesVariablesTheSystemReliesOn(_ raw: String) {
    #expect(throws: KeyNameError.reserved(raw)) { try KeyName(raw) }
  }

  @Test func rejectsNonASCIILetters() {
    #expect(throws: (any Error).self) { try KeyName("CLÉ") }
  }
}

@Suite struct SecretValueTests {
  @Test func neverPrintsItsValue() {
    let value = secret("sk-very-secret-value-1234")
    #expect("\(value)" == "<secret>")
    #expect(String(reflecting: value) == "<secret>")
    #expect("\([value])".contains("very-secret") == false)
  }

  @Test func hintShowsTheEndOnlyForLongValues() {
    #expect(secret("sk-very-secret-value-1234").hint == "…1234, 25 characters")
    #expect(secret("short").hint == "5 characters")
  }

  @Test func rejectsLineBreaksAndEmptyValues() {
    #expect(throws: SecretValueError.controlCharacter) { try SecretValue("a\nb") }
    #expect(throws: SecretValueError.empty) { try SecretValue("") }
  }

  @Test func rejectsOversizedValues() {
    let big = String(repeating: "x", count: SecretValue.maximumBytes + 1)
    #expect(throws: SecretValueError.tooLong(bytes: big.utf8.count)) { try SecretValue(big) }
  }
}
