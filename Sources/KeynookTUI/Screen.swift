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

/// What a click on part of the screen means.
public enum Click: Equatable, Sendable {
  /// The same as pressing the key, as for the hints in the footer.
  case key(Key)
  /// A key in the list, by its place among the keys shown.
  case row(Int)
  /// An option in the scope list.
  case scope(Int)
  /// Empty space.
  case nothing
}

/// One drawn screen: its lines, where the terminal's cursor goes, and what each part does
/// when clicked.
public struct Frame: Sendable {
  public struct Caret: Equatable, Sendable {
    public let row: Int
    public let column: Int
    /// Shown in a text field. Elsewhere it's hidden but parked on the selection, so screen
    /// magnifiers that follow the cursor follow the selection.
    public let isVisible: Bool
  }

  struct Target: Sendable {
    let row: Int
    let columns: Range<Int>
    let click: Click
  }

  public var lines: [Line] = []
  public var caret: Caret?
  var targets: [Target] = []

  /// What a click at a cell, counted from 0, means.
  public func click(row: Int, column: Int) -> Click {
    targets.last { $0.row == row && $0.columns.contains(column) }?.click ?? .nothing
  }

  var next: Int { lines.count }

  mutating func add(_ line: Line, click: Click? = nil) {
    if let click { targets.append(Target(row: next, columns: 0..<Int.max, click: click)) }
    lines.append(line)
  }

  mutating func mark(_ columns: Range<Int>, _ click: Click) {
    targets.append(Target(row: next, columns: columns, click: click))
  }

  /// Puts the cursor on the line about to be added. A field's visible cursor wins over the
  /// hidden one parked on the selection.
  mutating func caret(at column: Int, visible: Bool = true) {
    if !visible, caret?.isVisible == true { return }
    caret = Caret(row: next, column: column, isVisible: visible)
  }

  /// Exactly `height` lines, none wider than `width`.
  mutating func fit(width: Int, height: Int) {
    lines = Array(lines.prefix(height))
    while lines.count < height { lines.append(Line()) }
    lines = lines.map { $0.truncated(to: width) }
    targets.removeAll { $0.row >= height }
    if let caret {
      self.caret =
        caret.row < height
        ? Caret(row: caret.row, column: min(caret.column, width - 1), isVisible: caret.isVisible)
        : nil
    }
  }
}

/// The full-screen key manager: its state, what each key and click does, and what it draws.
/// It never draws a value, and holds one only between reading it and saving it.
///
/// Changes happen where the person is looking: a rename or a new value is typed into the
/// key's own row, a new key is a new row at the end of the list, and the scope list and the
/// delete question open right under the key they are about.
public struct KeynookScreen {
  enum Mode {
    case browse
    case find
    case field(Field)
    case scope(ScopeChoice)
    case confirmDelete(KeyName, deleteFocused: Bool)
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
    var input = TextInput()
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

    var placeholder: String {
      switch purpose {
      case .addName: "NAME"
      case .addValue, .editValue: "paste or type the value"
      case .rename: ""
      case .importPath: ".env, or a path such as ~/.zshrc"
      }
    }

    /// The line under a field in the list, when there's no error to show.
    var hint: String {
      switch purpose {
      case .addName: "Name the key: letters, digits and _. Typing gpt-key gives GPT_KEY."
      case .rename: "Letters, digits and _. Shells and apps get the new name."
      case .addValue, .editValue: "It stays hidden: only its length shows."
      case .importPath: ""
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
  }

  /// The row a field, the scope list or the delete question belongs to.
  enum Anchor: Equatable {
    case key(KeyName)
    /// The row for a key being added, after the last key.
    case newKey
  }

  struct Notice {
    enum Tone { case done, problem }
    let text: String
    let tone: Tone
    /// A problem stays until the next key or click; news fades.
    let until: Date
    /// A word shown on the row the news is about, where the person is looking.
    let badge: (name: KeyName, word: String)?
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
  var lastClick: (index: Int, at: Date)?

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

  var anchor: Anchor? {
    switch mode {
    case .field(let field):
      switch field.purpose {
      case .addName, .addValue: .newKey
      case .editValue(let name), .rename(let name): .key(name)
      case .importPath: nil
      }
    case .scope(let choice):
      switch choice.purpose {
      case .add: .newKey
      case .change(let name): .key(name)
      }
    case .confirmDelete(let name, _): .key(name)
    default: nil
    }
  }

  var anchorIndex: Int? {
    switch anchor {
    case .newKey: visibleRows.count
    case .key(let name): visibleRows.firstIndex { $0.name == name }
    case nil: nil
    }
  }

  /// The lines drawn under the anchor row.
  var openedHeight: Int {
    switch mode {
    case .field where anchor != nil: 1
    case .scope: KeyScope.allCases.count
    case .confirmDelete: 2
    default: 0
    }
  }

  var rowCount: Int { visibleRows.count + (anchor == .newKey ? 1 : 0) }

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

  /// Scrolls so the selection, and whatever is open under it, is on screen in a window
  /// `height` lines tall.
  public mutating func prepare(height: Int) {
    let budget = rowBudget(for: height)
    pageSize = max(1, budget - openedHeight)
    clampCursor()
    let focus = anchorIndex ?? cursor
    let opened = anchorIndex == nil ? 0 : openedHeight
    if focus + 1 + opened > scroll + budget { scroll = focus + 1 + opened - budget }
    scroll = min(scroll, rowCount + opened - budget)
    // In a window too short for all of it, the row itself wins over what opened under it.
    scroll = max(0, min(scroll, focus))
  }

  private mutating func clampCursor() {
    cursor = max(0, min(cursor, visibleRows.count - 1))
  }

  private mutating func say(
    _ text: String, _ tone: Notice.Tone = .done, on name: KeyName? = nil, badge: String? = nil
  ) {
    let until =
      tone == .problem ? Date.distantFuture : services.now().addingTimeInterval(5)
    notice = Notice(
      text: text, tone: tone, until: until,
      badge: name.flatMap { name in badge.map { (name, $0) } })
  }

  private mutating func fail(_ error: any Error) {
    let error = KeynookError.wrapping(error)
    say([error.message, error.hint].compactMap(\.self).joined(separator: " "), .problem)
  }
  // MARK: - Keys and clicks

  /// Handles a key, a paste or a mouse event, reading clicks against the frame on screen.
  /// Returns false when the person quits.
  public mutating func respond(to key: Key, on frame: Frame) -> Bool {
    guard case .mouse(let mouse) = key else { return handle(key) }
    switch mouse.action {
    case .press where mouse.button == 0:
      return click(frame.click(row: mouse.row, column: mouse.column))
    case .wheelUp: return handle(.up)
    case .wheelDown: return handle(.down)
    default: return true
    }
  }

  /// Handles one key. Returns false when the person quits.
  public mutating func handle(_ key: Key) -> Bool {
    if notice?.tone == .problem { notice = nil }
    switch mode {
    case .browse: return browse(key)
    case .find: find(key)
    case .field(var field): edit(&field, key)
    case .scope(var choice): choose(&choice, key)
    case .confirmDelete(let name, let deleteFocused): confirmDelete(name, deleteFocused, key)
    case .checks, .help:
      if [.escape, .enter, .control("c"), .character("q"), .character("?"), .character("c")]
        .contains(key)
      {
        mode = .browse
      }
    }
    return true
  }

  /// Handles a click. A click on a key selects it, a second click soon after copies it, and
  /// a click away from an open list or question closes it, as in any app.
  public mutating func click(_ click: Click) -> Bool {
    if notice?.tone == .problem { notice = nil }
    switch (click, mode) {
    case (.key(let key), _):
      return handle(key)
    case (.row(let index), .browse), (.row(let index), .find):
      let now = services.now()
      let isSecond =
        index == cursor
        && lastClick.map { $0.index == index && now.timeIntervalSince($0.at) < 0.5 }
          == true
      cursor = index
      clampCursor()
      lastClick = isSecond ? nil : (index, now)
      if isSecond { activate() }
    case (.row(let index), _) where index == anchorIndex:
      break
    case (.row(let index), .checks), (.row(let index), .help),
      (.row(let index), .scope), (.row(let index), .confirmDelete), (.row(let index), .field):
      mode = .browse
      if index < visibleRows.count { cursor = index }
    case (.scope(let index), .scope(var choice)):
      choice.index = index
      choose(&choice, .enter)
    case (.nothing, .scope), (.nothing, .confirmDelete), (.nothing, .checks),
      (.nothing, .help):
      mode = .browse
    default:
      break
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
    case .enter: activate()
    case .character("a"), .character("n"):
      // The new row goes after every key, so drop a search that would hide it.
      filter = ""
      mode = .field(Field(purpose: .addName))
    case .character("e"):
      if let row = selected { mode = .field(Field(purpose: .editValue(row.name))) }
    case .character("s"):
      if let row = selected {
        let index = KeyScope.allCases.firstIndex(of: row.scope) ?? 0
        mode = .scope(ScopeChoice(purpose: .change(row.name), index: index))
      }
    case .character("r"):
      if let row = selected {
        mode = .field(Field(purpose: .rename(row.name), input: TextInput(row.name.rawValue)))
      }
    case .character("d"), .delete, .backspace:
      if let row = selected { mode = .confirmDelete(row.name, deleteFocused: false) }
    case .character("/"):
      mode = .find
    case .character("i"): mode = .field(Field(purpose: .importPath))
    case .character("p"): publish()
    case .character("c"): mode = .checks(services.checks())
    case .character("?"): mode = .help
    case .escape:
      // Escape backs out of things; it never quits, so pressing it once too often is safe.
      if !filter.isEmpty {
        filter = ""
        cursor = 0
      } else {
        notice = nil
      }
    case .character("q"), .control("c"), .control("d"):
      return false
    default: break
    }
    clampCursor()
    return true
  }

  /// Enter, or a second click: copies the selected key, or asks for a value when it has none.
  private mutating func activate() {
    guard let row = selected else { return }
    if row.place == .noValue {
      mode = .field(Field(purpose: .editValue(row.name)))
    } else {
      copySelected()
    }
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
    case .escape, .control("c"):
      filter = ""
      mode = .browse
    default: break
    }
    if case .character = key { cursor = 0 }
    clampCursor()
  }

  private mutating func edit(_ field: inout Field, _ key: Key) {
    switch key {
    case .character(let character):
      field.input.insert(field.isName ? Self.nameCharacters(String(character)) : String(character))
    case .paste(let text):
      field.input.insert(field.isName ? Self.nameCharacters(text) : text.filter { !$0.isNewline })
    case .escape, .control("c"):
      mode = .browse
      return
    case .enter:
      submit(field)
      return
    default:
      // A hidden value can't be seen, so its caret stays at the end.
      guard field.input.apply(key, allowMoves: !field.isSecret) else { return }
    }
    field.error = nil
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
        let name = try KeyName(field.input.text)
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
        report(publication, done: "Saved the new value of \(name).", on: name, badge: "saved")
      } catch {
        fail(error)
      }
    case .rename(let old):
      do {
        let new = try KeyName(field.input.text)
        guard new != old else {
          mode = .browse
          return
        }
        guard try !vault.isRegistered(new) else {
          field.error = "\(new) is already in Keynook."
          mode = .field(field)
          return
        }
        mode = .browse
        let publication = try vault.rename(old, to: new)
        reload(selecting: new)
        report(publication, done: "Renamed \(old) to \(new).", on: new, badge: "renamed")
      } catch let error as KeyNameError {
        field.error = error.description
        mode = .field(field)
      } catch {
        mode = .browse
        fail(error)
      }
    case .importPath:
      let path = field.input.text.trimmingCharacters(in: .whitespaces)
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
      return try SecretValue(field.input.text.trimmingCharacters(in: .whitespacesAndNewlines))
    } catch {
      field.error = error.description
      field.input.clear()
      mode = .field(field)
      return nil
    }
  }

  private mutating func choose(_ choice: inout ScopeChoice, _ key: Key) {
    let count = KeyScope.allCases.count
    switch key {
    case .up, .left, .backTab, .character("k"):
      choice.index = (choice.index + count - 1) % count
    case .down, .right, .tab, .character("j"):
      choice.index = (choice.index + 1) % count
    case .character("1"): choice.index = 0
    case .character("2"): choice.index = 1
    case .character("3"): choice.index = 2
    case .escape, .control("c"):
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
          report(publication, done: "Added \(name).", on: name, badge: "added")
        case .change(let name):
          let publication = try services.vault.setScope(scope, for: name)
          reload(selecting: name)
          report(
            publication, done: "\(name) now goes to \(scope.meaning).", on: name, badge: "saved")
        }
      } catch {
        fail(error)
      }
      return
    default: break
    }
    mode = .scope(choice)
  }

  /// "Keep" has the focus, so enter on its own never deletes.
  private mutating func confirmDelete(_ name: KeyName, _ deleteFocused: Bool, _ key: Key) {
    switch key {
    case .left, .right, .tab, .backTab, .up, .down:
      mode = .confirmDelete(name, deleteFocused: !deleteFocused)
    case .character("y"), .character("Y"):
      delete(name)
    case .enter:
      if deleteFocused { delete(name) } else { mode = .browse }
    case .character("n"), .character("N"), .escape, .control("c"), .character("q"):
      mode = .browse
    default: break
    }
  }

  private mutating func delete(_ name: KeyName) {
    mode = .browse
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
      say(
        "Copied \(row.name). The clipboard clears in 45 seconds.", on: row.name, badge: "copied")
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

  private mutating func report(
    _ publication: Publication, done: String, on name: KeyName, badge: String
  ) {
    if case .failed(let error) = publication {
      say("Saved, but apps didn't get it: \(error.message) Press p to retry.", .problem)
    } else {
      say(done, on: name, badge: badge)
    }
  }

  static func count(_ number: Int) -> String { number == 1 ? "1 key" : "\(number) keys" }
  // MARK: - Drawing

  /// The lines around the list: a blank line, the title, a blank line and the column
  /// header above it; the "more" line, the detail line, a blank line, the status line and
  /// the footer below it.
  static let linesAroundList = 9

  func rowBudget(for height: Int) -> Int { max(1, height - Self.linesAroundList) }

  /// Where each column starts, for a window `width` cells wide.
  struct Columns {
    let showValue: Bool
    let name = 4
    let nameWidth: Int
    let value: Int
    let goes: Int

    init(width: Int, longest: Int) {
      showValue = width >= 64
      let valueWidth = showValue ? 14 : 0
      nameWidth = max(8, min(longest, width - 4 - 3 - valueWidth - 18))
      value = 4 + nameWidth + 3
      goes = value + valueWidth
    }
  }

  /// The lines of a frame, for tests and callers that don't click.
  public func lines(width: Int, height: Int) -> [Line] {
    frame(width: width, height: height).lines
  }

  /// Exactly `height` lines, none wider than `width`, with the clickable parts marked.
  public func frame(width: Int, height: Int) -> Frame {
    var frame = Frame()
    frame.add(Line())
    addTitle(to: &frame, width: width)
    frame.add(Line())
    let middle = rowBudget(for: height) + 2
    let start = frame.next
    switch mode {
    case .checks(let checks):
      for line in checksBody(checks, width: width) { frame.add(line, click: .key(.escape)) }
    case .help:
      for line in helpBody(width: width) { frame.add(line, click: .key(.escape)) }
    default:
      addList(to: &frame, width: width, budget: middle - 2)
    }
    if frame.next > start + middle {
      frame.lines.removeLast(frame.next - start - middle)
      frame.targets.removeAll { $0.row >= start + middle }
      if let caret = frame.caret, caret.row >= start + middle { frame.caret = nil }
    }
    while frame.next < start + middle { frame.add(Line()) }
    frame.add(detailLine())
    frame.add(Line())
    addStatus(to: &frame, width: width)
    addFooter(to: &frame, width: width)
    frame.fit(width: width, height: height)
    return frame
  }

  private func addTitle(to frame: inout Frame, width: Int) {
    var line = Line("  ")
    line.add("Keynook", .strong)
    let total = rows.count
    let shown = visibleRows.count
    line.add("   ")
    line.add(filter.isEmpty ? Self.count(total) : "\(shown) of \(Self.count(total))", .quiet)
    var search = Line()
    var caret: Int?
    switch mode {
    case .find:
      search.add("/ ", .accent)
      search.add(filter)
      caret = search.width
      search.add(" ")
    case .browse where !filter.isEmpty:
      search.add("/ ", .quiet)
      search.add(filter, .quiet)
    case .browse where !rows.isEmpty:
      search.add("/ find", .quiet)
    default:
      break
    }
    if search.width > 0 {
      line.pad(to: max(line.width + 3, width - search.width - 2))
      let column = line.width
      frame.mark(column..<(column + search.width), .key(.character("/")))
      if let caret { frame.caret(at: column + caret) }
      line.spans += search.spans
    }
    frame.add(line)
  }

  private func addList(to frame: inout Frame, width: Int, budget: Int) {
    if let loadError {
      frame.add(Line("    Couldn't read your keys.", .bad))
      frame.add(Line("    " + loadError, .quiet))
      frame.add(Line())
      frame.add(Line("    Press c to run the checks.", .quiet))
      return
    }
    let visible = visibleRows
    let adding = anchor == .newKey
    if rows.isEmpty && !adding {
      frame.add(Line("    No keys yet."))
      frame.add(Line("    Press a to add one, or i to import a .env file.", .quiet))
      return
    }
    if visible.isEmpty && !adding {
      frame.add(Line("    Nothing matches “\(filter)”. Press esc to clear the search.", .quiet))
      return
    }
    var longest = rows.map(\.name.rawValue.count).max() ?? 0
    if case .field(let field) = mode, field.isName { longest = max(longest, field.input.count) }
    let columns = Columns(width: width, longest: longest)
    var header = Line("    ")
    header.add("KEY", .quiet)
    header.pad(to: columns.value)
    if columns.showValue {
      header.add("VALUE", .quiet)
      header.pad(to: columns.goes)
    }
    header.add("GOES TO", .quiet)
    frame.add(header)

    let focus = anchorIndex ?? cursor
    let first = frame.next
    var index = scroll
    while index < rowCount, frame.next - first < budget {
      if index < visible.count {
        addRow(visible[index], index: index, isFocus: index == focus, to: &frame, columns, width)
      } else {
        addNewRow(index: index, to: &frame, columns, width)
      }
      if index == anchorIndex { addOpened(to: &frame, columns, width) }
      index += 1
    }
    if index < rowCount {
      frame.add(Line("    ↓ \(rowCount - index) more", .quiet), click: .key(.pageDown))
    }
  }

  private func addRow(
    _ row: KeyRow, index: Int, isFocus: Bool, to frame: inout Frame, _ columns: Columns,
    _ width: Int
  ) {
    var editing: Field?
    if case .field(let field) = mode, anchorIndex == index { editing = field }
    var isDeleting = false
    if case .confirmDelete(let name, _) = mode, name == row.name { isDeleting = true }
    if isFocus, anchor == nil { frame.caret(at: 2, visible: false) }

    var line = Line("  ")
    line.add(isFocus ? "›" : " ", isDeleting ? .bad : .accent)
    line.add(" ")
    if let editing, editing.isName {
      let caret = addInput(editing, to: &line, room: columns.goes - columns.name - 2)
      frame.caret(at: columns.name + caret)
      line.pad(to: columns.goes)
    } else {
      let style: Style = isDeleting ? [.bad, .strong] : isFocus ? .strong : []
      line.add(fit(row.name.rawValue, columns.nameWidth), style)
      line.pad(to: columns.value)
      if let editing {
        let caret = addInput(editing, to: &line, room: width - columns.value - 1)
        frame.caret(at: columns.value + caret)
        frame.add(line, click: .row(index))
        return
      }
      if columns.showValue {
        if let length = row.length {
          line.add((row.ending ?? "").padding(toLength: 6, withPad: " ", startingAt: 0), .quiet)
          line.add(String(length).leftPadded(to: 4), .quiet)
        } else {
          line.add("—", .quiet)
        }
        line.pad(to: columns.goes)
      }
    }
    let status = row.status
    line.add(status.symbol, status.style)
    line.add(" ")
    line.add(status.text, status.style == .good ? [] : status.style)
    if let notice, notice.until > services.now(), let badge = notice.badge,
      badge.name == row.name
    {
      line.add("   ✓ " + badge.word, .good)
    }
    frame.add(line, click: .row(index))
  }

  /// The row of a key being added: its name field, then its value field, then its name and
  /// the length of its value while its scope is chosen.
  private func addNewRow(index: Int, to frame: inout Frame, _ columns: Columns, _ width: Int) {
    var line = Line("  ")
    line.add("›", .accent)
    line.add(" ")
    switch mode {
    case .field(let field):
      if case .addValue(let name) = field.purpose {
        line.add(fit(name.rawValue, columns.nameWidth), .strong)
        line.pad(to: columns.value)
        let caret = addInput(field, to: &line, room: width - columns.value - 1)
        frame.caret(at: columns.value + caret)
      } else {
        let caret = addInput(field, to: &line, room: columns.goes - columns.name - 2)
        frame.caret(at: columns.name + caret)
      }
    case .scope(let choice):
      if case .add(let name, let value) = choice.purpose {
        line.add(fit(name.rawValue, columns.nameWidth), .strong)
        line.pad(to: columns.value)
        if columns.showValue {
          line.add("••••  ", .quiet)
          line.add(String(value.exposed.count).leftPadded(to: 4), .quiet)
        }
      }
    default:
      break
    }
    frame.add(line, click: .row(index))
  }

  /// Draws a field's text into `line` and returns the caret's column within the field.
  /// A hidden value shows as dots and a count, never its characters.
  private func addInput(_ field: Field, to line: inout Line, room: Int) -> Int {
    let input = field.input
    if field.isSecret {
      guard !input.isEmpty else {
        line.add(field.placeholder, .quiet)
        return 0
      }
      let dots = min(input.count, max(4, room - 16))
      line.add(String(repeating: "•", count: dots))
      line.add("  \(input.count) characters", .quiet)
      return dots
    }
    let room = max(4, room)
    if input.isEmpty {
      line.add(
        fit(field.placeholder, room).padding(toLength: room, withPad: " ", startingAt: 0),
        [.quiet, .field])
      return 0
    }
    let shown = input.visible(in: room)
    line.add(shown.text.padding(toLength: room, withPad: " ", startingAt: 0), .field)
    return shown.caret
  }

  /// What opens under the anchor row: a field's hint or error, the scope list, or the
  /// delete question.
  private func addOpened(to frame: inout Frame, _ columns: Columns, _ width: Int) {
    switch mode {
    case .field(let field):
      let start = field.isSecret ? columns.value : columns.name
      var line = Line(String(repeating: " ", count: start))
      if let error = field.error {
        line.add("× " + error, .bad)
      } else {
        line.add(field.hint, .quiet)
      }
      frame.add(line)
    case .scope(let choice):
      // Under the column it changes, when there's room for it there.
      let start = columns.goes + 22 <= width ? columns.goes : columns.name + 2
      var current: KeyScope?
      if case .change(let name) = choice.purpose {
        current = rows.first { $0.name == name }?.scope
      }
      for (index, scope) in KeyScope.allCases.enumerated() {
        var line = Line(String(repeating: " ", count: start))
        if index == choice.index {
          line.add("● " + scope.label, [.accent, .strong])
        } else {
          line.add("○ ", .quiet)
          line.add(scope.label)
        }
        if scope == current { line.add("  now", .quiet) }
        frame.mark(start..<(start + 22), .scope(index))
        frame.add(line)
      }
    case .confirmDelete(let name, let deleteFocused):
      var question = Line(String(repeating: " ", count: columns.name))
      question.add("Delete \(name)? It leaves the Keychain and apps for good.", .bad)
      frame.add(question)
      var buttons = Line(String(repeating: " ", count: columns.name))
      let keep = buttons.width
      buttons.add(" Keep ", deleteFocused ? [] : .focused)
      frame.mark(keep..<buttons.width, .key(.character("n")))
      buttons.add("  ")
      let delete = buttons.width
      buttons.add(" Delete ", deleteFocused ? [.focused, .bad] : .bad)
      frame.mark(delete..<buttons.width, .key(.character("y")))
      frame.caret(at: deleteFocused ? delete : keep, visible: false)
      frame.add(buttons)
    default:
      break
    }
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

  /// Every key, in two columns when the window is wide enough, so it fits a 24-line window.
  private func helpBody(width: Int) -> [Line] {
    typealias Group = (title: String, keys: [(key: String, meaning: String)])
    let selected: Group = (
      "The selected key",
      [
        ("⏎", "copy it; clipboard clears in 45 s"), ("e", "replace its value"),
        ("s", "choose where it goes"), ("r", "rename it"), ("d", "delete it"),
      ]
    )
    let everything: Group = (
      "Everything",
      [
        ("↑ ↓  j k", "move"), ("/", "find a key"), ("a", "add a key"),
        ("i", "import a .env file"), ("p", "publish to apps"), ("c", "run the checks"),
        ("esc", "go back"), ("q", "quit"),
      ]
    )
    let typing: Group = (
      "Typing",
      [
        ("← →  ⌥← ⌥→", "move by letter or word"), ("⌃A  ⌃E", "go to the start or end"),
        ("⌃W  ⌥⌫", "delete a word"), ("⌃U", "delete to the start"),
      ]
    )
    let mouse: Group = (
      "Mouse",
      [("click", "select, or press a hint"), ("double-click", "copy"), ("scroll", "move")]
    )
    func lines(_ groups: [Group]) -> [Line] {
      var lines: [Line] = []
      for group in groups {
        if !lines.isEmpty { lines.append(Line()) }
        lines.append(Line(group.title, .strong))
        for (key, meaning) in group.keys {
          var line = Line()
          line.add(key, .accent)
          line.pad(to: 14)
          line.add(meaning)
          lines.append(line)
        }
      }
      return lines
    }
    var body: [Line]
    if width >= 96 {
      let left = lines([selected, everything])
      let right = lines([typing, mouse])
      body = (0..<max(left.count, right.count)).map { index in
        var line = Line("    ")
        if index < left.count { line.spans += left[index].spans }
        line.pad(to: 56)
        if index < right.count { line.spans += right[index].spans }
        return line
      }
    } else {
      body = lines([selected, everything, typing, mouse]).map { line in
        var indented = Line("    ")
        indented.spans += line.spans
        return indented
      }
    }
    body.append(Line())
    body.append(
      Line("    Keynook never shows a value here. Use keynook get NAME in a script.", .quiet))
    return body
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

  private func addStatus(to frame: inout Frame, width: Int) {
    var line = Line("  ")
    if case .field(let field) = mode, anchor == nil {
      line.add("Import from", .strong)
      line.add("  ")
      let start = line.width
      let room = min(48, max(8, width - start - 2))
      let caret = addInput(field, to: &line, room: room)
      frame.caret(at: start + caret)
      if let error = field.error {
        line.add("  ")
        line.add("× " + error, .bad)
      }
    } else if let notice, notice.until > services.now() {
      switch notice.tone {
      case .done: line.add("✓ ", .good)
      case .problem: line.add("× ", .bad)
      }
      line.add(notice.text)
    }
    frame.add(line)
  }

  private func addFooter(to frame: inout Frame, width: Int) {
    var hints: [(key: String, action: String, press: Key?)]
    switch mode {
    case .browse:
      hints =
        rows.isEmpty
        ? [
          ("a", "add", .character("a")), ("i", "import", .character("i")),
          ("?", "help", .character("?")), ("q", "quit", .character("q")),
        ]
        : [
          ("⏎", "copy", .enter), ("a", "add", .character("a")), ("e", "edit", .character("e")),
          ("s", "scope", .character("s")), ("r", "rename", .character("r")),
          ("d", "delete", .character("d")), ("/", "find", .character("/")),
          ("?", "help", .character("?")), ("q", "quit", .character("q")),
        ]
    case .find: hints = [("⏎", "done", .enter), ("esc", "clear", .escape)]
    case .field(let field):
      hints = [("⏎", field.submitVerb, .enter), ("esc", "cancel", .escape)]
    case .scope:
      hints = [("↑ ↓", "choose", nil), ("⏎", "save", .enter), ("esc", "cancel", .escape)]
    case .confirmDelete:
      hints = [("y", "delete", .character("y")), ("n", "keep", .character("n"))]
    case .checks, .help: hints = [("esc", "back", .escape)]
    }
    // In a narrow window, drop hints from the middle; "? help" and "q quit" stay, and help
    // lists every key.
    func measure(_ hints: [(key: String, action: String, press: Key?)]) -> Int {
      2 + hints.map { $0.key.count + 1 + $0.action.count }.reduce(0, +) + 3 * (hints.count - 1)
    }
    while measure(hints) > width, hints.count > 3 {
      hints.remove(at: hints.count - 3)
    }
    var line = Line("  ")
    for (index, hint) in hints.enumerated() {
      if index > 0 { line.add("   ") }
      let start = line.width
      line.add(hint.key)
      line.add(" " + hint.action, .quiet)
      if let press = hint.press { frame.mark(start..<line.width, .key(press)) }
    }
    frame.add(line)
  }
}

extension String {
  fileprivate func leftPadded(to width: Int) -> String {
    count >= width ? self : String(repeating: " ", count: width - count) + self
  }

  fileprivate var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}
