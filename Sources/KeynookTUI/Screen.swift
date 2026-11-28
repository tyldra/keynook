public import Foundation
public import KeynookCore

/// What the screen needs from the rest of Keynook. The command-line target supplies the
/// clipboard, the checks and file reading; tests supply stand-ins.
public struct ScreenServices {
  public let vault: Vault
  public let copy: (KeyName, SecretValue) throws -> Void
  public let checks: () -> [DoctorCheck]
  public let readFile: (String) throws -> String
  public let now: () -> Date

  public init(
    vault: Vault, copy: @escaping (KeyName, SecretValue) throws -> Void,
    checks: @escaping () -> [DoctorCheck], readFile: @escaping (String) throws -> String,
    now: @escaping () -> Date = Date.init
  ) {
    self.vault = vault
    self.copy = copy
    self.checks = checks
    self.readFile = readFile
    self.now = now
  }
}

/// The full-screen key manager: its state, what each key does, and what it draws.
/// It never draws a value, and holds one only between reading it and saving it.
public struct KeynookScreen {
  enum Mode {
    case browse
    case find
    case field(Field)
    case scope(ScopeChoice)
    case confirmDelete(KeyName)
    case checks([DoctorCheck])
    case help
  }

  struct Field {
    enum Purpose {
      case addName
      case addValue(KeyName)
      case editValue(KeyName)
      case rename(KeyName)
      case importPath
    }

    var purpose: Purpose
    var text = ""
    var error: String?

    var isSecret: Bool {
      switch purpose {
      case .addValue, .editValue: true
      default: false
      }
    }

    var isName: Bool {
      switch purpose {
      case .addName, .rename: true
      default: false
      }
    }

    var label: String {
      switch purpose {
      case .addName: "New key"
      case .addValue(let name): "Value for \(name)"
      case .editValue(let name): "New value for \(name)"
      case .rename(let name): "Rename \(name) to"
      case .importPath: "Import from"
      }
    }

    var placeholder: String {
      switch purpose {
      case .addName: "OPENAI_API_KEY"
      case .addValue, .editValue: "paste or type it; it stays hidden"
      case .rename: ""
      case .importPath: ".env, or a path such as ~/.zshrc"
      }
    }

    var submitVerb: String {
      switch purpose {
      case .addName, .addValue: "next"
      case .editValue: "save"
      case .rename: "rename"
      case .importPath: "import"
      }
    }
  }

  struct ScopeChoice {
    enum Purpose {
      case add(KeyName, SecretValue)
      case change(KeyName)
    }

    var purpose: Purpose
    var index: Int

    var name: KeyName {
      switch purpose {
      case .add(let name, _), .change(let name): name
      }
    }
  }

  struct Notice {
    enum Tone { case done, problem }
    let text: String
    let tone: Tone
    let until: Date
  }

  let services: ScreenServices
  var rows: [KeyRow] = []
  var loadError: String?
  var filter = ""
  var cursor = 0
  var scroll = 0
  var pageSize = 10
  var mode = Mode.browse
  var notice: Notice?

  public init(services: ScreenServices) {
    self.services = services
  }

  // MARK: - State

  var visibleRows: [KeyRow] {
    guard !filter.isEmpty else { return rows }
    return rows.filter { $0.name.rawValue.localizedCaseInsensitiveContains(filter) }
  }

  var selected: KeyRow? {
    let visible = visibleRows
    return visible.indices.contains(cursor) ? visible[cursor] : nil
  }

  /// Reads every key again, keeping the selection on the same name when it still exists.
  public mutating func reload(selecting name: KeyName? = nil) {
    let keep = name ?? selected?.name
    do {
      rows = try services.vault.status().map(KeyRow.init)
      loadError = nil
    } catch {
      rows = []
      loadError = KeynookError.wrapping(error).message
    }
    if let keep, let index = visibleRows.firstIndex(where: { $0.name == keep }) {
      cursor = index
    }
    clampCursor()
  }

  /// Keeps the selection on screen for a list area of `height` rows.
  public mutating func prepare(height: Int) {
    pageSize = max(1, listHeight(for: height) - 1)
    clampCursor()
    if cursor < scroll { scroll = cursor }
    if cursor >= scroll + pageSize { scroll = cursor - pageSize + 1 }
    scroll = max(0, min(scroll, max(0, visibleRows.count - pageSize)))
  }

  private mutating func clampCursor() {
    cursor = max(0, min(cursor, visibleRows.count - 1))
  }

  private mutating func say(_ text: String, _ tone: Notice.Tone = .done) {
    notice = Notice(text: text, tone: tone, until: services.now().addingTimeInterval(4))
  }

  private mutating func fail(_ error: any Error) {
    let error = KeynookError.wrapping(error)
    say([error.message, error.hint].compactMap(\.self).joined(separator: " "), .problem)
  }

  // MARK: - Keys

  /// Handles one key. Returns false when the person quits.
  public mutating func handle(_ key: Key) -> Bool {
    switch mode {
    case .browse: return browse(key)
    case .find: find(key)
    case .field(var field): edit(&field, key)
    case .scope(var choice): choose(&choice, key)
    case .confirmDelete(let name): confirmDelete(name, key)
    case .checks, .help:
      if [.escape, .enter, .character("q"), .character("?"), .character("c")].contains(key) {
        mode = .browse
      }
    }
    return true
  }

  private mutating func browse(_ key: Key) -> Bool {
    switch key {
    case .up, .character("k"): cursor -= 1
    case .down, .character("j"): cursor += 1
    case .home, .character("g"): cursor = 0
    case .end, .character("G"): cursor = visibleRows.count - 1
    case .pageUp: cursor -= pageSize
    case .pageDown: cursor += pageSize
    case .enter: copySelected()
    case .character("a"): mode = .field(Field(purpose: .addName))
    case .character("e"):
      if let row = selected { mode = .field(Field(purpose: .editValue(row.name))) }
    case .character("s"):
      if let row = selected {
        let index = KeyScope.allCases.firstIndex(of: row.scope) ?? 0
        mode = .scope(ScopeChoice(purpose: .change(row.name), index: index))
      }
    case .character("r"):
      if let row = selected {
        mode = .field(Field(purpose: .rename(row.name), text: row.name.rawValue))
      }
    case .character("d"), .delete, .backspace:
      if let row = selected { mode = .confirmDelete(row.name) }
    case .character("/"):
      mode = .find
    case .character("i"): mode = .field(Field(purpose: .importPath))
    case .character("p"): publish()
    case .character("c"): mode = .checks(services.checks())
    case .character("?"): mode = .help
    case .escape where !filter.isEmpty:
      filter = ""
      cursor = 0
    case .character("q"), .escape, .control("c"), .control("d"):
      return false
    default: break
    }
    clampCursor()
    return true
  }

  private mutating func find(_ key: Key) {
    switch key {
    case .character(let character): filter.append(character)
    case .paste(let text): filter += text.filter { !$0.isNewline }
    case .backspace: if !filter.isEmpty { filter.removeLast() }
    case .control("u"): filter = ""
    case .up: cursor -= 1
    case .down: cursor += 1
    case .enter: mode = .browse
    case .escape:
      filter = ""
      mode = .browse
    default: break
    }
    if case .character = key { cursor = 0 }
    clampCursor()
  }

  private mutating func edit(_ field: inout Field, _ key: Key) {
    field.error = nil
    switch key {
    case .character(let character):
      field.text += field.isName ? Self.nameCharacters(String(character)) : String(character)
    case .paste(let text):
      field.text +=
        field.isName ? Self.nameCharacters(text) : text.filter { !$0.isNewline }
    case .backspace: if !field.text.isEmpty { field.text.removeLast() }
    case .control("u"): field.text = ""
    case .escape:
      mode = .browse
      return
    case .enter:
      submit(field)
      return
    default: break
    }
    mode = .field(field)
  }

  /// Key names are uppercase with underscores, so typing gpt-key gives GPT_KEY.
  private static func nameCharacters(_ text: String) -> String {
    String(
      text.uppercased().compactMap { character -> Character? in
        if character.isWhitespace { return nil }
        return character == "-" || character == "." ? "_" : character
      })
  }

  private mutating func submit(_ field: Field) {
    var field = field
    let vault = services.vault
    switch field.purpose {
    case .addName:
      do {
        let name = try KeyName(field.text)
        guard try !vault.isRegistered(name) else {
          field.error = "\(name) is already in Keynook."
          mode = .field(field)
          return
        }
        mode = .field(Field(purpose: .addValue(name)))
      } catch let error as KeyNameError {
        field.error = error.description
        mode = .field(field)
      } catch {
        fail(error)
        mode = .browse
      }
    case .addValue(let name):
      guard let value = secret(from: &field) else { return }
      mode = .scope(ScopeChoice(purpose: .add(name, value), index: 0))
    case .editValue(let name):
      guard let value = secret(from: &field) else { return }
      mode = .browse
      do {
        let publication = try vault.update(name, value: value)
        reload(selecting: name)
        report(publication, done: "Updated \(name).")
      } catch {
        fail(error)
      }
    case .rename(let old):
      do {
        let new = try KeyName(field.text)
        mode = .browse
        guard new != old else { return }
        let publication = try vault.rename(old, to: new)
        reload(selecting: new)
        report(publication, done: "Renamed \(old) to \(new).")
      } catch let error as KeyNameError {
        field.error = error.description
        mode = .field(field)
      } catch {
        mode = .browse
        fail(error)
      }
    case .importPath:
      let path = field.text.trimmingCharacters(in: .whitespaces)
      guard !path.isEmpty else {
        field.error = "Type the path of a .env file."
        mode = .field(field)
        return
      }
      mode = .browse
      importFile(path)
    }
  }

  private mutating func secret(from field: inout Field) -> SecretValue? {
    do {
      return try SecretValue(field.text.trimmingCharacters(in: .whitespacesAndNewlines))
    } catch {
      field.error = error.description
      field.text = ""
      mode = .field(field)
      return nil
    }
  }

  private mutating func choose(_ choice: inout ScopeChoice, _ key: Key) {
    let count = KeyScope.allCases.count
    switch key {
    case .left, .up, .character("h"): choice.index = (choice.index + count - 1) % count
    case .right, .down, .tab, .character("l"): choice.index = (choice.index + 1) % count
    case .character("1"): choice.index = 0
    case .character("2"): choice.index = 1
    case .character("3"): choice.index = 2
    case .escape:
      mode = .browse
      return
    case .enter:
      mode = .browse
      let scope = KeyScope.allCases[choice.index]
      do {
        switch choice.purpose {
        case .add(let name, let value):
          let publication = try services.vault.add(name, value: value, scope: scope)
          reload(selecting: name)
          report(publication, done: "Added \(name).")
        case .change(let name):
          let publication = try services.vault.setScope(scope, for: name)
          reload(selecting: name)
          report(publication, done: "\(name) now goes to \(scope.meaning).")
        }
      } catch {
        fail(error)
      }
      return
    default: break
    }
    mode = .scope(choice)
  }

  private mutating func confirmDelete(_ name: KeyName, _ key: Key) {
    mode = .browse
    guard key == .character("y") || key == .character("Y") else { return }
    do {
      let removal = try services.vault.remove(name)
      reload()
      if case .failed(let error) = removal.session {
        say("Deleted \(name), but apps may still have it: \(error.message)", .problem)
      } else {
        say("Deleted \(name).")
      }
    } catch {
      fail(error)
    }
  }

  private mutating func copySelected() {
    guard let row = selected else { return }
    do {
      try services.copy(row.name, try services.vault.value(of: row.name))
      say("Copied \(row.name). The clipboard clears in 45 seconds.")
    } catch {
      fail(error)
    }
  }

  private mutating func publish() {
    do {
      let results = try services.vault.publishAll()
      reload()
      let published = results.filter { $0.outcome == .published }.count
      let problems = results.filter {
        switch $0.outcome {
        case .missing, .failed: true
        default: false
        }
      }
      if let first = problems.first {
        say(
          "Published \(Self.count(published)); \(first.name) and \(problems.count - 1) more had problems.",
          .problem)
      } else {
        say("Published \(Self.count(published)). Apps you open from now on get them.")
      }
    } catch {
      fail(error)
    }
  }

  private mutating func importFile(_ path: String) {
    do {
      let text = try services.readFile(path)
      let report = try services.vault.importLines(Dotenv.parse(text))
      reload(selecting: report.imported.first)
      var parts: [String] = []
      parts.append(
        report.imported.isEmpty
          ? "Nothing new to import" : "Imported \(Self.count(report.imported.count))")
      if !report.alreadyInKeynook.isEmpty {
        parts.append("\(report.alreadyInKeynook.count) already here")
      }
      if !report.skipped.isEmpty {
        parts.append("\(report.skipped.count) skipped (keynook import \(path) --dry-run says why)")
      }
      let problem = !report.failed.isEmpty
      if let failure = report.failed.first {
        parts.append("\(failure.name) failed: \(failure.error.message)")
      }
      say(parts.joined(separator: ", ") + ".", problem ? .problem : .done)
    } catch {
      fail(error)
    }
  }

  private mutating func report(_ publication: Publication, done: String) {
    if case .failed(let error) = publication {
      say("Saved, but apps didn't get it: \(error.message) Press p to retry.", .problem)
    } else {
      say(done)
    }
  }

  static func count(_ number: Int) -> String { number == 1 ? "1 key" : "\(number) keys" }

  // MARK: - Drawing

  static let top = 4
  static let bottom = 5

  func listHeight(for height: Int) -> Int { max(2, height - Self.top - Self.bottom) }

  /// Exactly `height` lines, none wider than `width`.
  public func lines(width: Int, height: Int) -> [Line] {
    var lines = [Line(), titleLine(width: width), Line()]
    let bodyHeight = listHeight(for: height) + 1
    var body: [Line]
    switch mode {
    case .checks(let checks): body = checksBody(checks, width: width)
    case .help: body = helpBody()
    default: body = listBody(width: width, height: bodyHeight)
    }
    body = Array(body.prefix(bodyHeight))
    while body.count < bodyHeight { body.append(Line()) }
    lines += body
    lines += [detailLine(), Line(), statusLine(width: width), footerLine(width: width)]
    lines = Array(lines.prefix(height))
    while lines.count < height { lines.append(Line()) }
    return lines.map { $0.truncated(to: width) }
  }

  private func titleLine(width: Int) -> Line {
    var line = Line("  ")
    line.add("Keynook", .strong)
    let total = rows.count
    let shown = visibleRows.count
    line.add("   ")
    line.add(filter.isEmpty ? Self.count(total) : "\(shown) of \(Self.count(total))", .quiet)
    var search = Line()
    if case .find = mode {
      search.add("/ ", .accent)
      search.add(filter)
      search.add("▏", .accent)
    } else if !filter.isEmpty {
      search.add("/ ", .quiet)
      search.add(filter, .quiet)
    }
    if search.width > 0 {
      line.pad(to: max(line.width + 3, width - search.width - 2))
      line.spans += search.spans
    }
    return line
  }

  private func listBody(width: Int, height: Int) -> [Line] {
    if let loadError {
      return [
        Line("    Couldn't read your keys.", .bad), Line("    " + loadError, .quiet), Line(),
        Line("    Press c to run the checks.", .quiet),
      ]
    }
    if rows.isEmpty {
      return [
        Line("    No keys yet."),
        Line("    Press a to add one, or i to import a .env file.", .quiet),
      ]
    }
    let visible = visibleRows
    if visible.isEmpty {
      return [Line("    Nothing matches “\(filter)”. Press esc to clear the search.", .quiet)]
    }
    let showValue = width >= 64
    let valueWidth = showValue ? 14 : 0
    let longest = rows.map(\.name.rawValue.count).max() ?? 0
    let nameWidth = max(8, min(longest, width - 4 - 3 - valueWidth - 18))
    var header = Line("    ")
    header.add("KEY", .quiet)
    header.pad(to: 4 + nameWidth + 3)
    if showValue {
      header.add("VALUE", .quiet)
      header.pad(to: 4 + nameWidth + 3 + valueWidth)
    }
    header.add("GOES TO", .quiet)
    var lines = [header]
    for (offset, row) in visible.enumerated().dropFirst(scroll).prefix(height - 1) {
      let isSelected = offset == cursor
      var line = Line("  ")
      line.add(isSelected ? "›" : " ", .accent)
      line.add(" ")
      line.add(fit(row.name.rawValue, nameWidth), isSelected ? [.strong] : [])
      line.pad(to: 4 + nameWidth + 3)
      if showValue {
        if let length = row.length {
          line.add((row.ending ?? "").padding(toLength: 6, withPad: " ", startingAt: 0), .quiet)
          line.add(String(length).leftPadded(to: 4), .quiet)
        } else {
          line.add("—", .quiet)
        }
        line.pad(to: 4 + nameWidth + 3 + valueWidth)
      }
      let status = row.status
      line.add(status.symbol, status.style)
      line.add(" ")
      line.add(status.text, status.style == .good ? [] : status.style)
      lines.append(line)
    }
    if visible.count > scroll + height - 1 {
      lines.append(Line("    ↓ \(visible.count - scroll - height + 1) more", .quiet))
    }
    return lines
  }

  private func checksBody(_ checks: [DoctorCheck], width: Int) -> [Line] {
    var lines = [Line("    Checks", .strong), Line()]
    let titleWidth = checks.map(\.title.count).max() ?? 0
    for check in checks {
      var line = Line("    ")
      switch check.level {
      case .ok: line.add("✓", .good)
      case .warning: line.add("!", .warn)
      case .failure: line.add("×", .bad)
      }
      line.add("  ")
      line.add(check.title.padding(toLength: titleWidth, withPad: " ", startingAt: 0), .strong)
      line.add("  ")
      let indent = 4 + 3 + titleWidth + 2
      let summary = wrap(check.summary, max(20, width - indent - 2))
      line.add(summary[0])
      lines.append(line)
      for more in summary.dropFirst() {
        lines.append(Line(String(repeating: " ", count: indent) + more))
      }
      if let fix = check.fix {
        for piece in wrap("fix: " + fix, max(20, width - indent - 2)) {
          lines.append(Line(String(repeating: " ", count: indent) + piece, .quiet))
        }
      }
    }
    return lines
  }

  private func helpBody() -> [Line] {
    let groups: [(String, [(String, String)])] = [
      (
        "The selected key",
        [
          ("⏎", "copy its value; the clipboard clears after 45 seconds"),
          ("e", "replace its value"), ("s", "choose where it goes"), ("r", "rename it"),
          ("d", "delete it"),
        ]
      ),
      (
        "Everything",
        [
          ("↑ ↓  j k", "move"), ("/", "find a key"), ("a", "add a key"),
          ("i", "import a .env file"), ("p", "publish to apps"), ("c", "run the checks"),
          ("q", "quit"),
        ]
      ),
    ]
    var lines: [Line] = []
    for (title, keys) in groups {
      lines.append(Line("    " + title, .strong))
      for (key, meaning) in keys {
        var line = Line("    ")
        line.add(key, .accent)
        line.pad(to: 16)
        line.add(meaning)
        lines.append(line)
      }
      lines.append(Line())
    }
    lines.append(
      Line("    Keynook never shows a value here. Use keynook get NAME in a script.", .quiet))
    return lines
  }

  private func detailLine() -> Line {
    switch mode {
    case .browse, .find:
      guard let row = selected, loadError == nil else { return Line() }
      return Line("    " + row.explanation, .quiet)
    case .scope(let choice):
      return Line("    " + KeyScope.allCases[choice.index].meaning.capitalizedFirst, .quiet)
    default:
      return Line()
    }
  }

  private func statusLine(width: Int) -> Line {
    var line = Line("  ")
    switch mode {
    case .field(let field):
      line.add(field.label, .strong)
      line.add("  ")
      if field.text.isEmpty {
        line.add("▏", .accent)
        line.add(field.placeholder, .quiet)
      } else if field.isSecret {
        line.add(String(repeating: "•", count: min(field.text.count, 24)))
        line.add("▏", .accent)
        line.add("  \(field.text.count) characters", .quiet)
      } else {
        line.add(field.text)
        line.add("▏", .accent)
      }
      if let error = field.error {
        line.add("   ")
        line.add(error, .bad)
      }
    case .scope(let choice):
      line.add("Where should \(choice.name) go?", .strong)
      line.add("   ")
      for (index, scope) in KeyScope.allCases.enumerated() {
        if index == choice.index {
          line.add("● " + scope.label, [.accent, .strong])
        } else {
          line.add("○ " + scope.label, .quiet)
        }
        line.add("   ")
      }
    case .confirmDelete(let name):
      line.add("Delete \(name)?", [.bad, .strong])
      line.add("  It leaves the Keychain and apps. This can't be undone.")
    default:
      guard let notice, notice.until > services.now() else { return Line() }
      switch notice.tone {
      case .done: line.add("✓ ", .good)
      case .problem: line.add("× ", .bad)
      }
      line.add(notice.text)
    }
    return line
  }

  private func footerLine(width: Int) -> Line {
    var hints: [(String, String)]
    switch mode {
    case .browse:
      hints =
        rows.isEmpty
        ? [("a", "add"), ("i", "import"), ("?", "help"), ("q", "quit")]
        : [
          ("⏎", "copy"), ("a", "add"), ("e", "edit"), ("s", "scope"), ("r", "rename"),
          ("d", "delete"), ("/", "find"), ("?", "more"), ("q", "quit"),
        ]
    case .find: hints = [("⏎", "done"), ("esc", "clear")]
    case .field(let field): hints = [("⏎", field.submitVerb), ("esc", "cancel")]
    case .scope: hints = [("← →", "choose"), ("⏎", "save"), ("esc", "cancel")]
    case .confirmDelete: hints = [("y", "delete"), ("any other key", "keep")]
    case .checks, .help: hints = [("esc", "back")]
    }
    // In a narrow window, drop hints from the middle; "? more" and "q quit" stay, and help
    // lists every key.
    func line(for hints: [(String, String)]) -> Line {
      var line = Line("  ")
      for (index, (key, action)) in hints.enumerated() {
        if index > 0 { line.add("   ") }
        line.add(key)
        line.add(" " + action, .quiet)
      }
      return line
    }
    while line(for: hints).width > width, hints.count > 3 {
      hints.remove(at: hints.count - 3)
    }
    return line(for: hints)
  }
}

extension String {
  fileprivate func leftPadded(to width: Int) -> String {
    count >= width ? self : String(repeating: " ", count: width - count) + self
  }

  fileprivate var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}
