public import Foundation
public import KeynookCore

/// What the screen needs from the rest of Keynook. The command-line target supplies the
/// clipboard, the checks and file reading; tests supply stand-ins.
public struct ScreenServices {
  public let vault: Vault
  public let copy: (KeyName, SecretValue) throws -> Void
  public let checks: () -> [DoctorCheck]
  public let readFile: (String) throws -> String
  /// Settings, when this screen can change them.
  public let settings: SettingsAccess?
  /// Writes every key to the file at a path, in the format its extension names; returns how
  /// many it wrote.
  public let export: ((String) throws -> Int)?
  /// Shell startup files that set keys in plain text, for the starter to offer to import.
  public let plainTextKeys: () -> [FoundKeys]
  public let now: () -> Date

  public init(
    vault: Vault, copy: @escaping (KeyName, SecretValue) throws -> Void,
    checks: @escaping () -> [DoctorCheck], readFile: @escaping (String) throws -> String,
    settings: SettingsAccess? = nil,
    export: ((String) throws -> Int)? = nil,
    plainTextKeys: @escaping () -> [FoundKeys] = { [] }, now: @escaping () -> Date = Date.init
  ) {
    self.export = export
    self.plainTextKeys = plainTextKeys
    self.vault = vault
    self.copy = copy
    self.checks = checks
    self.readFile = readFile
    self.settings = settings
    self.now = now
  }
}

/// What a click on part of the screen means.
public enum Click: Equatable, Sendable {
  /// The same as pressing the key, as for the hints in the footer and dialog buttons.
  case key(Key)
  /// A key in the list, by its place among the keys shown.
  case row(Int)
  /// The search box.
  case search
  /// A part of a dialog: a field, or an option, by number.
  case part(Int)
  case option(Int)
  /// Inside a dialog, on nothing that acts.
  case inside
  /// Empty space; behind an open dialog, a click here closes it.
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

  /// The mouse pointer's shape over what's under it, for terminals that can change it.
  public enum Pointer: String, Sendable {
    case `default`, pointer, text
  }

  public var lines: [Line] = []
  public var caret: Caret?
  public var pointer = Pointer.default
  var targets: [Target] = []

  /// What a click at a cell, counted from 0, means.
  public func click(row: Int, column: Int) -> Click {
    targets.last { $0.row == row && $0.columns.contains(column) }?.click ?? .nothing
  }
}

/// The full-screen key manager: its state, what each key and click does, and what it draws.
/// It draws values only while tab has them shown, holds them only that long, and always opens
/// with them hidden.
///
/// The keys sit in one panel with the search box above them. Anything that asks for input
/// or confirmation opens as a dialog in the middle of the screen, over the dimmed list, and
/// closes with escape.
public struct KeynookScreen {
  enum Mode {
    case browse
    case search
    case add(AddForm)
    case rename(KeyName, Field)
    case newValue(KeyName, Field)
    case scope(KeyName, choice: Int)
    case delete(KeyName, deleteFocused: Bool)
    case importFile(Field)
    case checks([DoctorCheck])
    case settings(SettingsState, row: SettingsRow)
    /// Connect terminals and apps, offered the first time the screen opens.
    case setup(terminals: Bool, apps: Bool, focus: SetupPart)
    case uninstall(focus: UninstallPart)
    /// The starter's second step, when Keynook has no keys yet: ways to bring them in.
    case starter([StarterPart], focus: Int)
    /// The export dialog; `then` is where escape goes back to.
    case exportFile(Field, fromUninstall: Bool)
    /// A newer version is out: Later or Update now. Escape goes back to settings when it came
    /// from there.
    case update(String, installFocused: Bool, fromSettings: Bool)
    /// Everything that can be done with one key, from space or a right click.
    case actions(KeyName, focus: Int)
    case help
  }

  struct Field {
    var input = TextInput()
    var error: String?
  }

  /// The add dialog: a name, a value, where the key goes and its two buttons, one part focused
  /// at a time. Enter on a field or the options moves on; only a button acts.
  struct AddForm {
    enum Part: Int, CaseIterable { case name, value, scope, cancel, add }
    var name = Field()
    var value = Field()
    var scope = 0
    var focus = Part.name
  }

  struct Notice {
    enum Tone { case done, problem, info }
    let text: String
    let tone: Tone
    /// A problem or a piece of information stays until the next key or click; news fades.
    let until: Date
  }

  let services: ScreenServices
  /// Whether the terminal reported its colours, so the selection can be a soft surface with
  /// a marker instead of a reverse bar.
  public var drawsSurfaces = false
  var rows: [KeyRow] = []
  var loadError: String?
  var filter = TextInput()
  var cursor = 0
  var scroll = 0
  var pageSize = 10
  var mode = Mode.browse
  var notice: Notice?
  var lastClick: (index: Int, at: Date)?
  /// The values tab shows, read when it's pressed and dropped when it's pressed again; nil while
  /// they're hidden. Never saved, so the screen always opens with them hidden.
  var shownValues: [KeyName: SecretValue]?
  /// Where the mouse pointer is, from the last movement the terminal reported.
  var pointer: (row: Int, column: Int)?
  /// The accent chosen in Settings, which the palette follows.
  public var accent = Accent.terminal
  /// Why the screen closed, once it has.
  public private(set) var exit = UIExit.quit

  public init(services: ScreenServices) {
    self.services = services
  }

  /// Opens the setup dialog, both parts ticked, as the first thing on screen.
  public mutating func offerSetup() {
    mode = .setup(terminals: true, apps: true, focus: .setUp)
  }

  /// Opens the update dialog for a newer version, once per version, as the first thing on
  /// screen.
  public mutating func offerUpdate(_ version: String) {
    try? services.settings?.apply(.updateOffered(version))
    mode = .update(version, installFocused: true, fromSettings: false)
  }

  /// Shows a line, such as a newer version being out, until the next key or click.
  public mutating func announce(_ text: String) {
    notice = Notice(text: text, tone: .info, until: .distantFuture)
  }

  // MARK: - State

  var visibleRows: [KeyRow] {
    let text = filter.text
    guard !text.isEmpty else { return rows }
    return rows.filter { $0.name.rawValue.localizedCaseInsensitiveContains(text) }
  }

  var selected: KeyRow? {
    let visible = visibleRows
    return visible.indices.contains(cursor) ? visible[cursor] : nil
  }

  var isDialogOpen: Bool {
    switch mode {
    case .browse, .search: false
    default: true
    }
  }

  /// Reads every key again, keeping the selection on the same name when it still exists.
  public mutating func reload(selecting name: KeyName? = nil) {
    let keep = name ?? selected?.name
    do {
      rows = try services.vault.status().map(KeyRow.init)
      loadError = nil
      if shownValues != nil { readValues() }
    } catch {
      rows = []
      loadError = KeynookError.wrapping(error).message
    }
    if let keep, let index = visibleRows.firstIndex(where: { $0.name == keep }) {
      cursor = index
    }
    clampCursor()
  }

  /// Scrolls so the selection is on screen in a window `height` lines tall.
  public mutating func prepare(height: Int) {
    pageSize = Self.listHeight(for: height)
    clampCursor()
    if cursor < scroll { scroll = cursor }
    if cursor >= scroll + pageSize { scroll = cursor - pageSize + 1 }
    scroll = max(0, min(scroll, visibleRows.count - pageSize))
  }

  private mutating func clampCursor() {
    cursor = max(0, min(cursor, visibleRows.count - 1))
  }

  private mutating func say(_ text: String, _ tone: Notice.Tone = .done) {
    let until = tone == .done ? services.now().addingTimeInterval(5) : Date.distantFuture
    notice = Notice(text: text, tone: tone, until: until)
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
    case .move:
      pointer = (mouse.row, mouse.column)
      return true
    case .press where mouse.button == 0:
      pointer = (mouse.row, mouse.column)
      return click(frame.click(row: mouse.row, column: mouse.column))
    case .press where mouse.button == 2:
      // A right click on a key opens its actions, as a context menu would.
      guard case .row(let index) = frame.click(row: mouse.row, column: mouse.column),
        !isDialogOpen
      else { return true }
      mode = .browse
      cursor = index
      clampCursor()
      openActions()
      return true
    case .wheelUp, .wheelDown:
      let key: Key = mouse.action == .wheelUp ? .up : .down
      return !isDialogOpen || scrollsWithWheel ? handle(key) : true
    default: return true
    }
  }

  /// Handles one key. Returns false when the person quits.
  public mutating func handle(_ key: Key) -> Bool {
    if notice?.tone != .done { notice = nil }
    switch mode {
    case .browse: return browse(key)
    case .search: search(key)
    case .add(var form): add(&form, key)
    case .rename(let name, var field):
      if edit(&field, key, isName: true) {
        mode = .rename(name, field)
      } else if key == .enter {
        rename(name, field)
      }
    case .newValue(let name, var field):
      if edit(&field, key, isSecret: true) {
        mode = .newValue(name, field)
      } else if key == .enter {
        saveValue(name, field)
      }
    case .importFile(var field):
      if edit(&field, key) {
        mode = .importFile(field)
      } else if key == .enter {
        importFile(field)
      }
    case .scope(let name, let choice): chooseScope(name, choice, key)
    case .delete(let name, let deleteFocused): confirmDelete(name, deleteFocused, key)
    case .settings(let state, let row): settings(state, row, key)
    case .setup(let terminals, let apps, let focus): setup(terminals, apps, focus, key)
    case .uninstall(let focus):
      return confirmUninstall(focus, key)
    case .update(let version, let installFocused, let fromSettings):
      return confirmUpdate(version, installFocused, fromSettings, key)
    case .actions(let name, let focus): return chooseAction(name, focus, key)
    case .starter(let parts, let focus): starter(parts, focus, key)
    case .exportFile(var field, let fromUninstall):
      if edit(&field, key) {
        mode = .exportFile(field, fromUninstall: fromUninstall)
      } else if key == .enter {
        exportFile(field, fromUninstall: fromUninstall)
      } else if key == .escape || key == .control("c") {
        mode = fromUninstall ? .uninstall(focus: .export) : .browse
      }
    case .checks, .help:
      if [.escape, .enter, .control("c"), .character("q"), .character("?"), .character("c")]
        .contains(key)
      {
        mode = .browse
      }
    }
    return true
  }

  /// Handles a click. A click on a key selects it and a second click soon after copies it;
  /// a click outside an open dialog closes it, as in any app.
  public mutating func click(_ click: Click) -> Bool {
    if notice?.tone != .done { notice = nil }
    switch (click, mode) {
    case (.key(let key), _):
      return handle(key)
    case (.row(let index), .browse), (.row(let index), .search):
      let now = services.now()
      let isSecond =
        index == cursor
        && lastClick.map { $0.index == index && now.timeIntervalSince($0.at) < 0.5 } == true
      mode = .browse
      cursor = index
      clampCursor()
      lastClick = isSecond ? nil : (index, now)
      if isSecond { activate() }
    case (.search, .browse):
      mode = .search
    case (.part(let part), .add(var form)):
      if let part = AddForm.Part(rawValue: part) { move(&form, to: part) }
    case (.option(let index), .add(var form)):
      form.focus = .scope
      form.scope = index
      mode = .add(form)
    case (.option(let index), .scope(let name, _)):
      mode = .scope(name, choice: index)
    case (.part(let part), .settings(let state, _)):
      if let row = SettingsRow(rawValue: part) { mode = .settings(state, row: row) }
    case (.option(let index), .settings(let state, _)):
      // Options are numbered row by row: 10 × row + choice.
      if let row = SettingsRow(rawValue: index / 10) { change(state, row, to: index % 10) }
    case (.part(let part), .setup(let terminals, let apps, _)):
      if let part = SetupPart(rawValue: part) {
        mode = .setup(
          terminals: part == .terminals ? !terminals : terminals,
          apps: part == .apps ? !apps : apps, focus: part)
      }
    case (.part(let part), .actions(let name, _)):
      if KeyAction.allCases.indices.contains(part) {
        return run(KeyAction.allCases[part], on: name)
      }
    case (.part(let part), .starter(let parts, _)):
      if parts.indices.contains(part) { choose(parts[part]) }
    case (.part(let part), .uninstall):
      if part == UninstallPart.export.rawValue {
        mode = .exportFile(Field(), fromUninstall: true)
      }
    case (.nothing, _) where isDialogOpen:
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
    case .tab: toggleValues()
    case .character(" "): openActions()
    case .character("a"), .character("n"): mode = .add(AddForm())
    case .character("e"):
      if let row = selected { mode = .newValue(row.name, Field()) }
    case .character("s"):
      if let row = selected {
        mode = .scope(row.name, choice: KeyScope.allCases.firstIndex(of: row.scope) ?? 0)
      }
    case .character("r"):
      if let row = selected { mode = .rename(row.name, Field(input: TextInput(row.name.rawValue))) }
    case .character("d"), .delete, .backspace:
      if let row = selected { mode = .delete(row.name, deleteFocused: false) }
    case .character("/"), .control("f"): mode = .search
    case .character("i"): mode = .importFile(Field())
    case .character("x"): mode = .exportFile(Field(), fromUninstall: false)
    case .character("p"): publish()
    case .character("c"): mode = .checks(services.checks())
    case .character(","), .character("o"):
      if let settings = services.settings {
        mode = .settings(settings.load(), row: .terminals)
      } else {
        say("Settings aren't available here.", .problem)
      }
    case .character("?"): mode = .help
    case .escape:
      // Escape backs out of things; it never quits, so pressing it once too often is safe.
      if !filter.isEmpty {
        filter.clear()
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
      mode = .newValue(row.name, Field())
    } else {
      copySelected()
    }
  }

  /// Tab shows every value in the list; tab again hides them and lets them go.
  private mutating func toggleValues() {
    if shownValues == nil {
      readValues()
      say("Values show until you press tab again or quit.")
    } else {
      shownValues = nil
      say("Values hidden.")
    }
  }

  /// Dialogs whose choices the scroll wheel moves through.
  private var scrollsWithWheel: Bool {
    switch mode {
    case .settings, .scope, .starter, .setup, .actions: true
    default: false
    }
  }

  private mutating func openActions() {
    guard let row = selected else { return }
    mode = .actions(row.name, focus: 0)
  }

  /// Up and down choose, enter runs, and each action's own key works here too.
  private mutating func chooseAction(_ name: KeyName, _ focus: Int, _ key: Key) -> Bool {
    let actions = KeyAction.allCases
    switch key {
    case .escape, .control("c"), .character("q"), .character(" "):
      mode = .browse
    case .up, .backTab, .character("k"):
      mode = .actions(name, focus: (focus + actions.count - 1) % actions.count)
    case .down, .tab, .character("j"):
      mode = .actions(name, focus: (focus + 1) % actions.count)
    case .enter:
      return run(actions[focus], on: name)
    default:
      if let action = actions.first(where: { $0.shortcut == key && key != .enter }) {
        return run(action, on: name)
      }
    }
    return true
  }

  /// Runs an action as its key in the list would, on the key it was opened for.
  private mutating func run(_ action: KeyAction, on name: KeyName) -> Bool {
    mode = .browse
    if let index = visibleRows.firstIndex(where: { $0.name == name }) { cursor = index }
    return browse(action.shortcut)
  }

  private mutating func readValues() {
    var values: [KeyName: SecretValue] = [:]
    for lookup in services.vault.lookUp(rows.filter { $0.length != nil }.map(\.name)) {
      if case .found(let value) = lookup.result { values[lookup.name] = value }
    }
    shownValues = values
  }

  private mutating func search(_ key: Key) {
    switch key {
    case .character(let character): filter.insert(String(character))
    case .paste(let text): filter.insert(text.filter { !$0.isNewline })
    case .up: cursor -= 1
    case .down: cursor += 1
    case .enter, .tab: mode = .browse
    case .escape, .control("c"):
      filter.clear()
      mode = .browse
    default: _ = filter.apply(key)
    }
    if case .character = key { cursor = 0 }
    if case .paste = key { cursor = 0 }
    clampCursor()
  }

  /// Applies a typing key to a field. Returns false for enter, escape and other keys that
  /// aren't typing; escape and control-C close the dialog.
  private mutating func edit(
    _ field: inout Field, _ key: Key, isName: Bool = false, isSecret: Bool = false
  ) -> Bool {
    switch key {
    case .character(let character):
      field.input.insert(isName ? Self.nameCharacters(String(character)) : String(character))
    case .paste(let text):
      field.input.insert(isName ? Self.nameCharacters(text) : text.filter { !$0.isNewline })
    case .escape, .control("c"):
      mode = .browse
      return false
    case .enter:
      return false
    default:
      // A hidden value can't be seen, so its caret stays at the end.
      guard field.input.apply(key, allowMoves: !isSecret) else { return false }
    }
    field.error = nil
    return true
  }

  /// Key names are uppercase with underscores, so typing gpt-key gives GPT_KEY.
  static func nameCharacters(_ text: String) -> String {
    String(
      text.uppercased().compactMap { character -> Character? in
        if character.isWhitespace { return nil }
        return character == "-" || character == "." ? "_" : character
      })
  }
  // MARK: - Dialogs

  private mutating func add(_ form: inout AddForm, _ key: Key) {
    switch (key, form.focus) {
    case (.escape, _), (.control("c"), _), (.enter, .cancel), (.character(" "), .cancel):
      mode = .browse
      return
    case (.control("s"), _), (.enter, .add), (.character(" "), .add):
      save(form)
      return
    // Down, tab and enter go to the next part; from the options, to Add key.
    case (.down, .name), (.tab, .name), (.enter, .name): move(&form, to: .value)
    case (.down, .value), (.tab, .value), (.enter, .value): move(&form, to: .scope)
    case (.down, .scope), (.tab, .scope), (.enter, .scope): move(&form, to: .add)
    case (.tab, .add): form.focus = .cancel
    case (.tab, .cancel): form.focus = .name
    case (.up, .value), (.backTab, .value): form.focus = .name
    case (.up, .scope), (.backTab, .scope): form.focus = .value
    case (.up, .add), (.up, .cancel), (.backTab, .add): form.focus = .scope
    case (.backTab, .cancel): form.focus = .add
    case (.backTab, .name): form.focus = .cancel
    // The buttons sit side by side: left and right move between them.
    case (.left, .add), (.character("h"), .add), (.right, .cancel), (.character("l"), .cancel):
      form.focus = form.focus == .add ? .cancel : .add
    case (.left, .cancel), (.right, .add), (.character("h"), .cancel), (.character("l"), .add):
      break
    case (.left, .scope), (.character("h"), .scope):
      form.scope = (form.scope + KeyScope.allCases.count - 1) % KeyScope.allCases.count
    case (.right, .scope), (.character("l"), .scope), (.character(" "), .scope):
      form.scope = (form.scope + 1) % KeyScope.allCases.count
    case (.character("1"), .scope): form.scope = 0
    case (.character("2"), .scope): form.scope = 1
    case (.character("3"), .scope): form.scope = 2
    case (_, .name):
      _ = edit(&form.name, key, isName: true)
    case (_, .value):
      _ = edit(&form.value, key, isSecret: true)
    default:
      break
    }
    if case .add = mode { mode = .add(form) }
  }

  /// Moves to another part of the add dialog, checking the parts left behind first, so a
  /// problem shows under the field it's about.
  private mutating func move(_ form: inout AddForm, to part: AddForm.Part) {
    if part.rawValue > AddForm.Part.name.rawValue, form.focus == .name {
      guard checkName(&form) != nil else {
        mode = .add(form)
        return
      }
    }
    if part.rawValue > AddForm.Part.value.rawValue, form.focus == .value {
      guard checkValue(&form) != nil else {
        mode = .add(form)
        return
      }
    }
    form.focus = part
    mode = .add(form)
  }

  private func checkName(_ form: inout AddForm) -> KeyName? {
    do {
      let name = try KeyName(form.name.input.text)
      if try services.vault.isRegistered(name) {
        form.name.error = "\(name) is already in Keynook."
        return nil
      }
      return name
    } catch let error as KeyNameError {
      form.name.error = error.description
    } catch {
      form.name.error = KeynookError.wrapping(error).message
    }
    form.focus = .name
    return nil
  }

  private func checkValue(_ form: inout AddForm) -> SecretValue? {
    do {
      return try SecretValue(form.value.input.text.trimmingCharacters(in: .whitespacesAndNewlines))
    } catch {
      form.value.error = "Paste or type the value."
      form.focus = .value
      return nil
    }
  }

  private mutating func save(_ form: AddForm) {
    var form = form
    guard let name = checkName(&form) else {
      form.focus = .name
      mode = .add(form)
      return
    }
    guard let value = checkValue(&form) else {
      mode = .add(form)
      return
    }
    mode = .browse
    let scope = KeyScope.allCases[form.scope]
    do {
      let publication = try services.vault.add(name, value: value, scope: scope)
      filter.clear()
      reload(selecting: name)
      report(publication, done: "Added \(name).")
    } catch {
      fail(error)
    }
  }

  private mutating func rename(_ old: KeyName, _ field: Field) {
    var field = field
    do {
      let new = try KeyName(field.input.text)
      guard new != old else {
        mode = .browse
        return
      }
      guard try !services.vault.isRegistered(new) else {
        field.error = "\(new) is already in Keynook."
        mode = .rename(old, field)
        return
      }
      mode = .browse
      let publication = try services.vault.rename(old, to: new)
      reload(selecting: new)
      report(publication, done: "Renamed \(old) to \(new).")
    } catch let error as KeyNameError {
      field.error = error.description
      mode = .rename(old, field)
    } catch {
      mode = .browse
      fail(error)
    }
  }

  private mutating func saveValue(_ name: KeyName, _ field: Field) {
    var field = field
    let value: SecretValue
    do {
      value = try SecretValue(field.input.text.trimmingCharacters(in: .whitespacesAndNewlines))
    } catch {
      field.error = "Paste or type the value."
      field.input.clear()
      mode = .newValue(name, field)
      return
    }
    mode = .browse
    do {
      let publication = try services.vault.update(name, value: value)
      reload(selecting: name)
      report(publication, done: "Saved the new value of \(name).")
    } catch {
      fail(error)
    }
  }

  private mutating func chooseScope(_ name: KeyName, _ choice: Int, _ key: Key) {
    let count = KeyScope.allCases.count
    var choice = choice
    switch key {
    case .up, .left, .backTab, .character("k"): choice = (choice + count - 1) % count
    case .down, .right, .tab, .character("j"): choice = (choice + 1) % count
    case .character("1"): choice = 0
    case .character("2"): choice = 1
    case .character("3"): choice = 2
    case .escape, .control("c"):
      mode = .browse
      return
    case .enter:
      mode = .browse
      let scope = KeyScope.allCases[choice]
      do {
        let publication = try services.vault.setScope(scope, for: name)
        reload(selecting: name)
        report(publication, done: "\(name) now goes to \(scope.meaning(for: name.rawValue)).")
      } catch {
        fail(error)
      }
      return
    default: break
    }
    mode = .scope(name, choice: choice)
  }

  /// "Keep it" has the focus, so enter on its own never deletes.
  /// Up and down pick a setting; left, right, space and enter change it at once, as the
  /// dialog says, and escape closes it.
  private mutating func settings(_ state: SettingsState, _ row: SettingsRow, _ key: Key) {
    let rows = SettingsRow.allCases.count
    let count = row.choices.count
    let choice = row.choice(in: state)
    switch key {
    case .escape, .control("c"), .character("q"), .character(","), .character("o"):
      mode = .browse
    case .up, .backTab, .character("k"):
      mode = .settings(state, row: SettingsRow(rawValue: (row.rawValue + rows - 1) % rows)!)
    case .down, .tab, .character("j"):
      mode = .settings(state, row: SettingsRow(rawValue: (row.rawValue + 1) % rows)!)
    case .left, .character("h"):
      if choice > 0 { change(state, row, to: choice - 1) }
    case .right, .character("l"):
      if choice < count - 1 { change(state, row, to: choice + 1) }
    case .enter, .character(" "):
      if row == .uninstall {
        mode = .uninstall(focus: .keep)
      } else if row == .checkUpdates {
        checkForUpdates(state)
      } else {
        change(state, row, to: (choice + 1) % count)
      }
    default: break
    }
  }

  /// Tick or untick a part with space or enter, move with the arrows and tab; Set up applies
  /// both, Not now and escape leave things as they are. Either way the dialog doesn't come back
  /// by itself; Settings has the same switches.
  private mutating func setup(_ terminals: Bool, _ apps: Bool, _ focus: SetupPart, _ key: Key) {
    let parts = SetupPart.allCases.count
    var terminals = terminals
    var apps = apps
    var focus = focus
    switch key {
    case .escape, .control("c"), .character("q"):
      finishSetup(terminals: false, apps: false)
      return
    case .up, .backTab, .character("k"):
      focus = SetupPart(rawValue: (focus.rawValue + parts - 1) % parts)!
    case .down, .tab, .character("j"):
      focus = SetupPart(rawValue: (focus.rawValue + 1) % parts)!
    case .left, .right, .character("h"), .character("l"):
      if focus == .notNow || focus == .setUp { focus = focus == .notNow ? .setUp : .notNow }
    case .character(" "), .enter:
      switch focus {
      case .terminals: terminals.toggle()
      case .apps: apps.toggle()
      case .notNow:
        finishSetup(terminals: false, apps: false)
        return
      case .setUp:
        finishSetup(terminals: terminals, apps: apps)
        return
      }
    case .character("y"):
      finishSetup(terminals: terminals, apps: apps)
      return
    default: break
    }
    mode = .setup(terminals: terminals, apps: apps, focus: focus)
  }

  private mutating func finishSetup(terminals: Bool, apps: Bool) {
    mode = .browse
    defer { offerKeys() }
    guard let settings = services.settings else { return }
    do {
      // First, so a step that fails doesn't bring the dialog back each time.
      try settings.apply(.setupOffered)
      if terminals { try settings.apply(.terminals(true)) }
      if apps { try settings.apply(.openAtLogin(true)) }
      switch (terminals, apps) {
      case (true, true):
        say("Set up. New terminals and the apps you open after login get your keys.")
      case (true, false): say("Set up. New terminals get your keys.")
      case (false, true):
        say(
          "Set up. Apps you open after login get your keys, terminal apps included; reopen one after a change."
        )
      case (false, false):
        say("You can connect terminals and apps any time in Settings (,).", .info)
      }
    } catch {
      fail(error)
    }
  }

  /// The starter's second step, when there are no keys yet: import the ones found in a startup
  /// file first, when there are some.
  private mutating func offerKeys() {
    guard rows.isEmpty, case .browse = mode else { return }
    let parts =
      services.plainTextKeys().map(StarterPart.importFound) + [.importFile, .addKey, .later]
    mode = .starter(parts, focus: 0)
  }

  private mutating func starter(_ parts: [StarterPart], _ focus: Int, _ key: Key) {
    switch key {
    case .escape, .control("c"), .character("q"): choose(.later)
    case .up, .backTab, .character("k"):
      mode = .starter(parts, focus: (focus + parts.count - 1) % parts.count)
    case .down, .tab, .character("j"):
      mode = .starter(parts, focus: (focus + 1) % parts.count)
    case .enter, .character(" "): choose(parts[focus])
    default: break
    }
  }

  private mutating func choose(_ part: StarterPart) {
    switch part {
    case .importFound(let found):
      mode = .browse
      importFile(Field(input: TextInput(found.path)))
    case .importFile: mode = .importFile(Field())
    case .addKey: mode = .add(AddForm())
    case .later:
      mode = .browse
      say("Press a to add a key or i to import a file whenever you like.", .info)
    }
  }

  /// Asks for a newer version now, unless the last check already found one, and offers it.
  private mutating func checkForUpdates(_ state: SettingsState) {
    guard let settings = services.settings, let check = settings.checkForUpdate else {
      say("Checking for updates isn't available here.", .problem)
      return
    }
    if let newer = state.newerVersion {
      mode = .update(newer, installFocused: true, fromSettings: true)
      return
    }
    do {
      if let newer = try check() {
        mode = .update(newer, installFocused: true, fromSettings: true)
      } else {
        mode = .settings(settings.load(), row: .checkUpdates)
        say("Keynook \(state.version) is the newest version.")
      }
    } catch {
      fail(error)
    }
  }

  /// Update now is focused, since the dialog only opens when there is something to install.
  /// It closes the screen; the install runs once the terminal is back, then Keynook opens
  /// again.
  private mutating func confirmUpdate(
    _ version: String, _ installFocused: Bool, _ fromSettings: Bool, _ key: Key
  ) -> Bool {
    var installFocused = installFocused
    switch key {
    case .escape, .control("c"), .character("q"), .character("n"):
      if fromSettings, let settings = services.settings {
        mode = .settings(settings.load(), row: .checkUpdates)
      } else {
        mode = .browse
        say("Install it any time from Settings (,) or with keynook update.", .info)
      }
      return true
    case .left, .right, .tab, .backTab, .character("h"), .character("l"):
      installFocused.toggle()
    case .enter, .character(" "):
      guard installFocused else { return confirmUpdate(version, false, fromSettings, .escape) }
      exit = .update(version)
      return false
    case .character("y"), .character("u"):
      exit = .update(version)
      return false
    default: break
    }
    mode = .update(version, installFocused: installFocused, fromSettings: fromSettings)
    return true
  }

  /// Keep Keynook is focused, so enter on its own never uninstalls. Export first saves the
  /// keys to a file before they go. Uninstalling closes the screen and runs once the terminal
  /// is back.
  private mutating func confirmUninstall(_ focus: UninstallPart, _ key: Key) -> Bool {
    let parts = UninstallPart.allCases.count
    var focus = focus
    switch key {
    case .escape, .control("c"), .character("q"), .character("n"):
      if let settings = services.settings {
        mode = .settings(settings.load(), row: .uninstall)
      } else {
        mode = .browse
      }
      return true
    case .left, .backTab, .character("h"):
      focus = UninstallPart(rawValue: (focus.rawValue + parts - 1) % parts)!
    case .right, .tab, .character("l"):
      focus = UninstallPart(rawValue: (focus.rawValue + 1) % parts)!
    case .character("x"):
      mode = .exportFile(Field(), fromUninstall: true)
      return true
    case .enter, .character(" "):
      switch focus {
      case .keep: return confirmUninstall(focus, .escape)
      case .export:
        mode = .exportFile(Field(), fromUninstall: true)
        return true
      case .uninstall:
        exit = .uninstall
        return false
      }
    case .character("y"):
      exit = .uninstall
      return false
    default: break
    }
    mode = .uninstall(focus: focus)
    return true
  }

  private mutating func change(_ state: SettingsState, _ row: SettingsRow, to choice: Int) {
    guard let settings = services.settings, choice != row.choice(in: state) else {
      mode = .settings(state, row: row)
      return
    }
    guard let change = row.change(to: choice) else { return }
    do {
      try settings.apply(change)
      let updated = settings.load()
      accent = updated.accent
      mode = .settings(updated, row: row)
      say(row.done(in: updated))
    } catch {
      mode = .settings(settings.load(), row: row)
      fail(error)
    }
  }

  private mutating func exportFile(_ field: Field, fromUninstall: Bool) {
    var field = field
    let path = field.input.text.trimmingCharacters(in: .whitespaces)
    guard !path.isEmpty else {
      field.error = "Type the path of the file to write, ending in .env, .json or .csv."
      mode = .exportFile(field, fromUninstall: fromUninstall)
      return
    }
    guard let export = services.export else {
      field.error = "Exporting isn't available here."
      mode = .exportFile(field, fromUninstall: fromUninstall)
      return
    }
    do {
      let count = try export(path)
      mode = fromUninstall ? .uninstall(focus: .uninstall) : .browse
      say("Exported \(Self.count(count)) to \(path). Values are in plain text there: keep it safe.")
    } catch {
      field.error = KeynookError.wrapping(error).message
      mode = .exportFile(field, fromUninstall: fromUninstall)
    }
  }

  private mutating func confirmDelete(_ name: KeyName, _ deleteFocused: Bool, _ key: Key) {
    switch key {
    case .left, .right, .tab, .backTab:
      mode = .delete(name, deleteFocused: !deleteFocused)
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

  private mutating func importFile(_ field: Field) {
    var field = field
    let path = field.input.text.trimmingCharacters(in: .whitespaces)
    guard !path.isEmpty else {
      field.error = "Type the path of a .env file."
      mode = .importFile(field)
      return
    }
    let text: String
    do {
      text = try services.readFile(path)
    } catch {
      field.error = KeynookError.wrapping(error).message
      mode = .importFile(field)
      return
    }
    mode = .browse
    do {
      let report = try services.vault.importLines(KeyFileFormat.of(path: path).parse(text))
      filter.clear()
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
      if let failure = report.failed.first {
        parts.append("\(failure.name) failed: \(failure.error.message)")
      }
      say(parts.joined(separator: ", ") + ".", report.failed.isEmpty ? .done : .problem)
    } catch {
      fail(error)
    }
  }

  private mutating func copySelected() {
    guard let row = selected else { return }
    do {
      try services.copy(row.name, try services.vault.value(of: row.name))
      let seconds = services.settings?.load().clipboardSeconds ?? 45
      say("Copied \(row.name). The clipboard clears in \(seconds) seconds.")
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

  private mutating func report(_ publication: Publication, done: String) {
    if case .failed(let error) = publication {
      say("Saved, but apps didn't get it: \(error.message) Press p to retry.", .problem)
    } else {
      say(done)
    }
  }

  static func count(_ number: Int) -> String { number == 1 ? "1 key" : "\(number) keys" }
  // MARK: - Drawing

  /// The rows the list gets in a window `height` lines tall: everything but the panel's
  /// border, the search box, its rule, the column header, the status line and the footer.
  /// What sits under the keys besides the hints: the status line and a blank line above the
  /// hints, given up in that order when the window is too short to keep a key in view.
  static func bottomRows(for height: Int) -> (status: Bool, gap: Bool) {
    // The borders, the search box and its rule, the column heads and the hints.
    let spare = height - 6
    return (status: spare >= 2, gap: spare >= 3)
  }

  /// Rows for keys: what the box, the hints and the bottom rows leave.
  static func listHeight(for height: Int) -> Int {
    let bottom = bottomRows(for: height)
    return max(1, height - 6 - (bottom.status ? 1 : 0) - (bottom.gap ? 1 : 0))
  }

  /// The lines of a frame, for tests and callers that don't click.
  public func lines(width: Int, height: Int) -> [Line] {
    frame(width: width, height: height).lines
  }

  /// Exactly `height` lines, none wider than `width`, with the clickable parts marked.
  public func frame(width: Int, height: Int) -> Frame {
    var frame = Frame()
    frame.lines = Array(repeating: Line(), count: max(height, 3))
    let rows = frame.lines.count
    // The status line and the hints sit inside the bottom of the box, a blank line apart.
    var list = listPanel(width: width - 2, height: rows)
    let hints = footer(width: list.inner)
    let bottom = Self.bottomRows(for: rows)
    if bottom.status { list.pin(statusLine()) }
    if bottom.gap { list.pin(Line()) }
    list.pin(hints.line, marks: hints.marks)
    frame.overlay(list.drawn(height: rows), top: 0, left: 1)
    if isDialogOpen {
      // Behind a dialog everything fades but the hints, which still work.
      frame.lines = frame.lines.map(\.dimmed)
      frame.targets = []
      frame.caret = nil
      frame.overlay(
        (
          [hints.line],
          hints.marks.map { Frame.Target(row: 0, columns: $0.columns, click: $0.click) }, nil
        ), top: rows - 2, left: 3)
    }
    if let dialog = dialogPanel(width: width, height: rows) {
      let drawn = dialog.drawn()
      let top = max(0, (rows - 1 - drawn.lines.count) / 2)
      let left = max(0, (width - dialog.width) / 2)
      frame.targets.append(
        Frame.Target(row: -1, columns: 0..<0, click: .nothing))
      for row in 0..<drawn.lines.count {
        frame.targets.append(
          Frame.Target(row: top + row, columns: left..<(left + dialog.width), click: .inside))
      }
      frame.overlay(drawn, top: top, left: left)
    }
    frame.lines = Array(frame.lines.prefix(height)).map { $0.truncated(to: width) }
    frame.targets.removeAll { $0.row < 0 || $0.row >= height }
    showHover(in: &frame)
    if let caret = frame.caret {
      frame.caret =
        caret.row < height && caret.column < width ? caret : nil
    }
    return frame
  }

  /// Marks what the pointer is over, if a click there does something, and picks the pointer's
  /// shape: a hand over things that act, a text cursor over the search box.
  private func showHover(in frame: inout Frame) {
    guard let pointer,
      let target = frame.targets.last(where: {
        $0.row == pointer.row && $0.columns.contains(pointer.column)
      })
    else { return }
    switch target.click {
    case .nothing, .inside: return
    case .row where isDialogOpen: return
    case .search:
      frame.pointer = .text
    default:
      frame.pointer = .pointer
    }
    // The selected row already stands out; it only takes the hand.
    if case .row(let index) = target.click, index == cursor { return }
    frame.lines[target.row] = frame.lines[target.row].adding(.hovered, in: target.columns)
  }

  /// The main panel: the search box, then the keys.
  private func listPanel(width: Int, height: Int) -> Panel {
    var panel = Panel(title: "Keynook", width: width)
    let visible = visibleRows
    let inner = panel.inner
    panel.corner = Line(
      filter.isEmpty ? Self.count(rows.count) : "\(visible.count) of \(Self.count(rows.count))",
      .quiet)

    // The search box, right above the list it filters.
    var search = Line()
    if case .search = mode {
      search.add("/ ", .accent)
      let shown = filter.visible(in: inner - 20)
      search.add(shown.text)
      panel.caret(at: 2 + shown.caret)
    } else if !filter.isEmpty {
      search.add("/ ", .accent)
      search.add(filter.text)
      search.pad(to: inner - 17)
      search.add("esc clears", .quiet)
    } else {
      search.add("/ ", .quiet)
      search.add("Search keys", .quiet)
    }
    panel.add(search, click: .search)
    panel.addRule()

    if let loadError {
      panel.add(Line("Couldn't read your keys.", .bad))
      panel.add(Line(loadError, .quiet))
      panel.add(Line())
      panel.add(Line("Press c to run the checks.", .quiet))
      return panel
    }
    if rows.isEmpty {
      panel.add(Line())
      panel.add(Line("  No keys yet."))
      panel.add(Line("  Press a to add one, or i to import a .env, .json or .csv file.", .quiet))
      return panel
    }
    let showValue = inner >= 60
    // Shown values get up to half the room the name and value share.
    let longestValue = shownValues?.values.map(\.exposed.count).max() ?? 0
    let valueWidth = showValue ? max(14, min(longestValue + 2, (inner - 2 - 3 - 18) / 2)) : 0
    let longest = rows.map(\.name.rawValue.count).max() ?? 0
    let nameWidth = max(8, min(longest, inner - 2 - 3 - valueWidth - 18))
    let valueColumn = 2 + nameWidth + 3
    let goesColumn = valueColumn + valueWidth
    var header = Line("  ")
    header.add("NAME", .quiet)
    header.pad(to: valueColumn)
    if showValue {
      header.add("VALUE", .quiet)
      header.pad(to: goesColumn)
    }
    header.add("GOES TO", .quiet)
    panel.add(header)

    if visible.isEmpty {
      panel.add(Line())
      panel.add(Line("  Nothing matches “\(filter.text)”.", .quiet))
      return panel
    }
    let height = Self.listHeight(for: height)
    for (index, row) in visible.enumerated().dropFirst(scroll).prefix(height) {
      var line = Line("  ")
      let name = highlighted(fit(row.name.rawValue, nameWidth))
      line.spans += name.spans
      line.pad(to: valueColumn)
      if showValue {
        if let value = shownValues?[row.name] {
          // A control character in a value would reach the terminal as a command.
          let printable = String(
            String.UnicodeScalarView(
              value.exposed.unicodeScalars.map {
                $0.properties.generalCategory == .control ? "?" : $0
              }))
          line.add(fit(printable, valueWidth - 2), .strong)
        } else if row.length != nil {
          // Dots for the hidden part, then the last four characters of a long value.
          line.add("••••", .line)
          if let ending = row.ending { line.add(String(ending.dropFirst()), .quiet) }
        } else {
          line.add("—", .quiet)
        }
        line.pad(to: goesColumn)
      }
      let status = row.status
      line.add(status.symbol, status.style)
      line.add(" ")
      line.add(status.text, status.style == .good ? [] : status.style)
      if index == cursor {
        line.pad(to: inner)
        if drawsSurfaces {
          // A soft surface across the row, a marker in the accent at its edge and the name
          // in bold; the status keeps its colour.
          var spans = line.spans
          spans[0] = Span(text: "▎ ", style: .accent)
          line = Line(
            spans: spans.enumerated().map { offset, span in
              var style = span.style.union(.selected)
              if (1...name.spans.count).contains(offset) { style.insert(.strong) }
              return Span(text: span.text, style: style)
            })
        } else {
          // A bar across the whole row in reverse, which reads as a bar with no colour at all.
          line = Line(
            spans: line.spans.map {
              Span(text: $0.text, style: $0.style.intersection(.field).union(.selected))
            })
        }
        panel.caret(at: 0, visible: false)
      }
      panel.add(line, click: .row(index))
    }
    if visible.count > height {
      let last = min(scroll + height, visible.count)
      panel.footnote = Line("\(scroll + 1)–\(last) of \(visible.count)", .quiet)
    }
    return panel
  }

  /// A key's name with the part that matches the search underlined.
  private func highlighted(_ name: String) -> Line {
    let text = filter.text
    guard !text.isEmpty, let range = name.range(of: text, options: .caseInsensitive) else {
      return Line(name)
    }
    var line = Line(String(name[..<range.lowerBound]))
    line.add(String(name[range]), [.field, .strong])
    line.add(String(name[range.upperBound...]))
    return line
  }

  private func statusLine() -> Line {
    var line = Line("  ")
    if let notice, notice.until > services.now() {
      switch notice.tone {
      case .done: line.add("✓ ", .good)
      case .problem: line.add("× ", .bad)
      case .info: line.add("↑ ", .accent)
      }
      line.add(notice.text)
    } else if !isDialogOpen, let row = selected, loadError == nil {
      line.add(row.explanation, .quiet)
    }
    return line
  }

  /// The keys that work now, with the hints people need least dropped first in a narrow box.
  private func footer(width: Int) -> (line: Line, marks: [(columns: Range<Int>, click: Click)]) {
    var hints: [(key: String, action: String, press: Key?)]
    switch mode {
    case .browse:
      hints =
        rows.isEmpty
        ? [
          ("a", "add", .character("a")), ("i", "import", .character("i")),
          (",", "settings", .character(",")), ("?", "help", .character("?")),
          ("q", "quit", .character("q")),
        ]
        : [
          ("⏎", "copy", .enter), ("/", "search", .character("/")),
          ("tab", shownValues == nil ? "show values" : "hide values", .tab),
          ("space", "actions", .character(" ")),
          ("a", "add", .character("a")),
          ("e", "edit", .character("e")), ("s", "scope", .character("s")),
          ("r", "rename", .character("r")), ("d", "delete", .character("d")),
          (",", "settings", .character(",")), ("?", "help", .character("?")),
          ("q", "quit", .character("q")),
        ]
    case .search:
      hints = [("↑ ↓", "move", nil), ("⏎", "done", .enter), ("esc", "clear", .escape)]
    case .add(let form):
      switch form.focus {
      case .name, .value:
        hints = [
          ("⏎", "next", .enter), ("tab", "next field", .tab), ("⌃S", "add", .control("s")),
          ("esc", "cancel", .escape),
        ]
      case .scope:
        hints = [("← →", "choose", nil), ("⏎", "next", .enter), ("esc", "cancel", .escape)]
      case .cancel, .add:
        hints = [("← →", "move", nil), ("⏎", "press", .enter), ("esc", "cancel", .escape)]
      }
    case .rename: hints = [("⏎", "rename", .enter), ("esc", "cancel", .escape)]
    case .newValue: hints = [("⏎", "save", .enter), ("esc", "cancel", .escape)]
    case .importFile: hints = [("⏎", "import", .enter), ("esc", "cancel", .escape)]
    case .scope:
      hints = [("↑ ↓", "choose", nil), ("⏎", "save", .enter), ("esc", "cancel", .escape)]
    case .delete:
      hints = [
        ("← →", "choose", nil), ("y", "delete", .character("y")), ("esc", "cancel", .escape),
      ]
    case .settings(let state, let row):
      switch row {
      case .uninstall:
        hints = [("↑ ↓", "move", nil), ("⏎", "uninstall…", .enter), ("esc", "close", .escape)]
      case .checkUpdates:
        hints = [
          ("↑ ↓", "move", nil), ("⏎", state.newerVersion == nil ? "check" : "update…", .enter),
          ("esc", "close", .escape),
        ]
      default:
        hints = [("↑ ↓", "move", nil), ("← →", "change", nil), ("esc", "close", .escape)]
      }
    case .setup(_, _, let focus):
      hints =
        focus == .terminals || focus == .apps
        ? [
          ("↑ ↓", "move", nil), ("space", "tick", .character(" ")),
          ("y", "set up", .character("y")),
        ]
        : [("← →", "move", nil), ("⏎", "press", .enter), ("esc", "not now", .escape)]
    case .uninstall:
      hints = [("← →", "move", nil), ("⏎", "press", .enter), ("esc", "keep", .escape)]
    case .update:
      hints = [("← →", "move", nil), ("⏎", "press", .enter), ("esc", "later", .escape)]
    case .actions:
      hints = [("↑ ↓", "move", nil), ("⏎", "choose", .enter), ("esc", "close", .escape)]
    case .exportFile: hints = [("⏎", "export", .enter), ("esc", "cancel", .escape)]
    case .starter:
      hints = [("↑ ↓", "move", nil), ("⏎", "choose", .enter), ("esc", "later", .escape)]
    case .checks, .help: hints = [("esc", "close", .escape)]
    }
    // In a narrow window, drop the hints people need least first; help lists every key.
    func measure(_ hints: [(key: String, action: String, press: Key?)]) -> Int {
      2 + hints.map { $0.key.count + 1 + $0.action.count }.reduce(0, +) + 3 * (hints.count - 1)
    }
    for dropped in [
      "rename", "scope", "edit", "add", "actions", "settings", "delete", "show values",
      "hide values",
      "search", "next field",
    ]
    where measure(hints) > width {
      hints.removeAll { $0.action == dropped }
    }
    var line = Line("  ")
    var marks: [(columns: Range<Int>, click: Click)] = []
    for (index, hint) in hints.enumerated() {
      if index > 0 { line.add("   ") }
      let start = line.width
      line.add(hint.key, .strong)
      line.add(" " + hint.action, .quiet)
      if let press = hint.press { marks.append((start..<line.width, .key(press))) }
    }
    return (line, marks)
  }

  // MARK: - Dialogs

  /// The open dialog. In a short window the add dialog drops its spacing so its buttons stay
  /// on screen.
  private func dialogPanel(width: Int, height: Int) -> Panel? {
    let dialogWidth = min(width - 4, 64)
    let roomy = height >= 26
    let primary: Style = [.accent, .focused, .strong]
    switch mode {
    case .browse, .search:
      return nil
    case .add(let form):
      var panel = Panel(title: "Add a key", border: .quiet, width: dialogWidth)
      if roomy { panel.add(Line()) }
      panel.add(Line("Name", form.focus == .name ? [.accent, .strong] : .strong), click: .part(0))
      panel.addField(
        form.name.input, isSecret: false, placeholder: "OPENAI_API_KEY",
        isFocused: form.focus == .name, click: .part(0))
      panel.add(
        hintLine(form.name.error, "Letters, digits and _. Typing gpt-key gives GPT_KEY."))
      if roomy { panel.add(Line()) }
      panel.add(
        Line("Value", form.focus == .value ? [.accent, .strong] : .strong), click: .part(1))
      panel.addField(
        form.value.input, isSecret: true, placeholder: "Paste or type it",
        isFocused: form.focus == .value, click: .part(1))
      panel.add(hintLine(form.value.error, "Hidden as you type: only its length shows."))
      if roomy { panel.add(Line()) }
      panel.add(
        Line("Goes to", form.focus == .scope ? [.accent, .strong] : .strong), click: .part(2))
      var options = Line()
      for (index, scope) in KeyScope.allCases.enumerated() {
        if index > 0 { options.add("    ") }
        let start = options.width
        if index == form.scope {
          options.add("● " + scope.label, form.focus == .scope ? [.accent, .strong] : .strong)
        } else {
          options.add("○ ", .quiet)
          options.add(scope.label)
        }
        panel.mark(start..<options.width, .option(index))
      }
      panel.add(options)
      for piece in wrap(KeyScope.allCases[form.scope].meaning().capitalizedFirst + ".", panel.inner)
      {
        panel.add(Line(piece, .quiet))
      }
      panel.add(Line())
      // The focused button shows reversed, so the arrows visibly move between them.
      panel.addButtons([
        ("Cancel", form.focus == .cancel ? [.focused, .strong] : [], .key(.escape)),
        (
          "Add key", form.focus == .add ? primary : [.accent, .strong],
          .key(.control("s"))
        ),
      ])
      return panel
    case .rename(let name, let field):
      var panel = Panel(title: "Rename", border: .quiet, width: dialogWidth)
      panel.add(Line())
      var label = Line("New name for ")
      label.add(name.rawValue, .strong)
      panel.add(label)
      panel.addField(field.input, isSecret: false, placeholder: "", isFocused: true)
      panel.add(hintLine(field.error, "Shells and apps get the key under its new name."))
      panel.add(Line())
      panel.addButtons([("Cancel", [], .key(.escape)), ("Rename", primary, .key(.enter))])
      return panel
    case .newValue(let name, let field):
      var panel = Panel(title: "New value", border: .quiet, width: dialogWidth)
      panel.add(Line())
      var label = Line("A new value for ")
      label.add(name.rawValue, .strong)
      panel.add(label)
      panel.addField(field.input, isSecret: true, placeholder: "Paste or type it", isFocused: true)
      panel.add(hintLine(field.error, "Hidden as you type: only its length shows."))
      panel.add(Line())
      panel.addButtons([("Cancel", [], .key(.escape)), ("Save", primary, .key(.enter))])
      return panel
    case .importFile(let field):
      var panel = Panel(title: "Import keys", border: .quiet, width: dialogWidth)
      panel.add(Line())
      panel.add(Line("Path of a .env, .json or .csv file, or a shell startup file"))
      panel.addField(
        field.input, isSecret: false, placeholder: ".env, keys.json or ~/.zshrc", isFocused: true)
      panel.add(hintLine(field.error, "Keys already in Keynook keep their value."))
      panel.add(Line())
      panel.addButtons([("Cancel", [], .key(.escape)), ("Import", primary, .key(.enter))])
      return panel
    case .scope(let name, let choice):
      var panel = Panel(title: "Where it goes", border: .quiet, width: dialogWidth)
      panel.add(Line())
      var label = Line("Where should ")
      label.add(name.rawValue, .strong)
      label.add(" go?")
      panel.add(label)
      panel.add(Line())
      let current = rows.first { $0.name == name }?.scope
      for (index, scope) in KeyScope.allCases.enumerated() {
        var option = Line()
        if index == choice {
          option.add("● ", .accent)
          option.add(scope.label, [.accent, .strong])
        } else {
          option.add("○ ", .quiet)
          option.add(scope.label)
        }
        if scope == current { option.add("  current", .quiet) }
        panel.add(option, click: .option(index))
        for piece in wrap(scope.meaning(for: name.rawValue).capitalizedFirst + ".", panel.inner - 2)
        {
          panel.add(Line("  " + piece, .quiet), click: .option(index))
        }
      }
      panel.add(Line())
      panel.addButtons([("Cancel", [], .key(.escape)), ("Save", primary, .key(.enter))])
      return panel
    case .delete(let name, let deleteFocused):
      var panel = Panel(title: "Delete", border: .bad, width: dialogWidth)
      panel.add(Line())
      var question = Line("Delete ")
      question.add(name.rawValue, .strong)
      question.add("?")
      panel.add(question)
      for piece in wrap(
        "It's removed from the Keychain and from apps. This can't be undone.", panel.inner)
      {
        panel.add(Line(piece, .quiet))
      }
      panel.add(Line())
      panel.addButtons([
        ("Keep it", deleteFocused ? [] : [.focused, .strong], .key(.character("n"))),
        ("Delete key", deleteFocused ? [.bad, .focused, .strong] : .bad, .key(.character("y"))),
      ])
      return panel
    case .settings(let state, let focused):
      var panel = Panel(title: "Settings", border: .quiet, width: dialogWidth)
      panel.add(Line())
      // One line a setting with its choices beside its name, and an explanation under the
      // focused one, so every setting fits a 24-line window. A narrow dialog puts the
      // choices under the name.
      let column = (SettingsRow.allCases.filter { !$0.isButton }.map(\.title.count).max() ?? 0) + 4
      let inline = panel.inner >= column + 40
      for row in SettingsRow.allCases where !row.isButton {
        let isFocused = row == focused
        var title = Line()
        title.add(isFocused ? "› " : "  ", .accent)
        title.add(row.title, isFocused ? [.accent, .strong] : .strong)
        var options = Line("    ")
        if inline {
          options = title
          options.pad(to: column)
          panel.mark(0..<column, .part(row.rawValue))
        } else {
          panel.add(title, click: .part(row.rawValue))
        }
        let chosen = row.choice(in: state)
        for (index, choice) in row.choices.enumerated() {
          if options.width > (inline ? column : 4) { options.add("   ") }
          let start = options.width
          // The colour choices show their own colour.
          let swatch: Style? = row == .accent ? .swatch(Accent.allCases[index]) : nil
          if index == chosen {
            options.add("● ", swatch ?? (isFocused ? [.accent, .strong] : .strong))
            options.add(choice, isFocused ? [.accent, .strong] : .strong)
          } else {
            options.add("○ ", swatch ?? .quiet)
            options.add(choice)
          }
          panel.mark(start..<options.width, .option(row.rawValue * 10 + index))
        }
        panel.add(options)
        if isFocused {
          for piece in wrap(row.meaning(in: state), panel.inner - 4) {
            panel.add(Line("    " + piece, .quiet))
          }
        }
      }
      panel.add(Line())
      panel.addRule()
      let shells =
        switch (state.terminals, state.shellReady) {
        case (_, true): "This terminal gets your keys."
        case (true, false): "Open a new terminal to get your keys there."
        case (false, false): "Not connected: turn Terminals on above."
        }
      var shellLine = Line("Shells", .strong)
      shellLine.pad(to: 9)
      shellLine.add(shells, state.shellReady ? [] : .quiet)
      panel.add(shellLine)
      var version = Line("Version", .strong)
      version.pad(to: 9)
      version.add(state.version)
      if let newer = state.newerVersion {
        version.add(" · \(newer) is out", .accent)
      } else {
        version.add(" · up to date as of the last check", .quiet)
      }
      panel.add(version)
      panel.add(Line())
      var check = Line()
      check.add(
        state.newerVersion.map { " Update to \($0)… " } ?? " \(SettingsRow.checkUpdates.title) ",
        focused == .checkUpdates ? [.accent, .focused, .strong] : [.accent, .strong])
      panel.add(check, click: .part(SettingsRow.checkUpdates.rawValue))
      if focused == .checkUpdates {
        for piece in wrap(SettingsRow.checkUpdates.meaning(in: state), panel.inner) {
          panel.add(Line(piece, .quiet))
        }
      }
      panel.add(Line())
      var uninstall = Line()
      uninstall.add(
        " \(SettingsRow.uninstall.title) ",
        focused == .uninstall ? [.bad, .focused, .strong] : .bad)
      panel.add(uninstall, click: .part(SettingsRow.uninstall.rawValue))
      return panel
    case .setup(let terminals, let apps, let focus):
      var panel = Panel(title: "Set up Keynook", border: .quiet, width: dialogWidth)
      panel.add(Line())
      for piece in wrap(
        "Keynook keeps your API keys in the Keychain and hands them to your terminals and apps. Choose where they go:",
        panel.inner)
      {
        panel.add(Line(piece))
      }
      panel.add(Line())
      let settingsState = services.settings?.load()
      let parts: [(SetupPart, Bool, String, String)] = [
        (
          .terminals, terminals, "Terminals",
          terminals
            ? "Adds one marked line to \(settingsState?.shellFile ?? "~/.zshrc"); new terminals get your keys, and changes reach new tabs at once."
            : apps
              ? "Leaves \(settingsState?.shellFile ?? "~/.zshrc") alone. Terminal apps you open after login still get keys that go everywhere, through Apps; after a change, reopen the terminal app. Keys for shells only need this."
              : "Leaves \(settingsState?.shellFile ?? "~/.zshrc") alone; terminals won't get your keys."
        ),
        (
          .apps, apps, "Apps",
          "At each login, gives your keys to the apps you open, like your editor."
        ),
      ]
      for (part, on, title, meaning) in parts {
        var line = Line()
        line.add(on ? "[x] " : "[ ] ", part == focus ? [.accent, .strong] : .strong)
        line.add(title, part == focus ? [.accent, .strong] : .strong)
        panel.add(line, click: .part(part.rawValue))
        for piece in wrap(meaning, panel.inner - 4) {
          panel.add(Line("    " + piece, .quiet), click: .part(part.rawValue))
        }
      }
      panel.add(Line())
      panel.add(Line("Change either one later in Settings (,).", .quiet))
      panel.add(Line())
      panel.addButtons([
        ("Not now", focus == .notNow ? [.focused, .strong] : [], .part(SetupPart.notNow.rawValue)),
        ("Set up", focus == .setUp ? primary : [.accent, .strong], .key(.character("y"))),
      ])
      return panel
    case .starter(let parts, let focus):
      var panel = Panel(title: "Bring in your keys", border: .quiet, width: dialogWidth)
      panel.add(Line())
      panel.add(Line("Keynook has no keys yet. How would you like to start?"))
      for (index, part) in parts.enumerated() {
        panel.add(Line())
        var title = Line()
        title.add(index == focus ? "› " : "  ", .accent)
        title.add(part.title, index == focus ? [.accent, .strong] : .strong)
        panel.add(title, click: .part(index))
        for piece in wrap(part.meaning, panel.inner - 2) {
          panel.add(Line("  " + piece, .quiet), click: .part(index))
        }
      }
      return panel
    case .uninstall(let focus):
      var panel = Panel(title: "Uninstall Keynook", border: .bad, width: dialogWidth)
      panel.add(Line())
      let count = services.settings?.load().keyCount ?? rows.count
      let keys = count == 1 ? "your key" : "your \(count) keys"
      for piece in wrap(
        "Removes everything Keynook added or changed: \(keys) in the Keychain and the values it gave apps, its line in your shell startup file, the login item, its settings and log, and the keynook program.",
        panel.inner)
      {
        panel.add(Line(piece))
      }
      panel.add(Line())
      for piece in wrap(
        "Deleted keys can't be brought back. Export first saves them to a .env, .json or .csv file.",
        panel.inner)
      {
        panel.add(Line(piece, .quiet))
      }
      panel.add(Line())
      panel.addButtons([
        ("Keep Keynook", focus == .keep ? [.focused, .strong] : [], .key(.escape)),
        (
          "Export first…", focus == .export ? [.focused, .strong] : [],
          .part(UninstallPart.export.rawValue)
        ),
        (
          "Uninstall", focus == .uninstall ? [.bad, .focused, .strong] : .bad, .key(.character("y"))
        ),
      ])
      return panel
    case .update(let version, let installFocused, _):
      var panel = Panel(title: "Update available", border: .quiet, width: dialogWidth)
      panel.add(Line())
      let current = services.settings?.load().version
      panel.add(Line("Keynook \(version) is out." + (current.map { " You have \($0)." } ?? "")))
      panel.add(Line())
      for piece in wrap(
        "Update now closes this screen, installs it and opens Keynook again. Your keys and settings stay as they are.",
        panel.inner)
      {
        panel.add(Line(piece, .quiet))
      }
      panel.add(Line())
      panel.add(Line("What's new: github.com/tyldra/keynook/releases", .quiet))
      panel.add(Line())
      panel.addButtons([
        ("Later", installFocused ? [] : [.focused, .strong], .key(.escape)),
        ("Update now", installFocused ? primary : [.accent, .strong], .key(.character("y"))),
      ])
      return panel
    case .actions(let name, let focus):
      var panel = Panel(title: name.rawValue, border: .quiet, width: min(dialogWidth, 48))
      panel.add(Line())
      for (index, action) in KeyAction.allCases.enumerated() {
        var line = Line()
        let isFocused = index == focus
        line.add(isFocused ? "› " : "  ", .accent)
        let title = action.title(valuesShown: shownValues != nil)
        let style: Style =
          action == .delete
          ? (isFocused ? [.bad, .strong] : .bad) : (isFocused ? [.accent, .strong] : [])
        line.add(title, style)
        line.pad(to: panel.inner - action.label.count)
        line.add(action.label, .quiet)
        panel.add(line, click: .part(index))
      }
      return panel
    case .exportFile(let field, _):
      var panel = Panel(title: "Export keys", border: .quiet, width: dialogWidth)
      panel.add(Line())
      panel.add(Line("Path of the file to write: .env, .json or .csv"))
      panel.addField(
        field.input, isSecret: false, placeholder: "~/Desktop/keys.env", isFocused: true)
      panel.add(
        hintLine(
          field.error,
          "Values are written in plain text, readable only by you. Delete the file when you're done."
        ))
      panel.add(Line())
      panel.addButtons([("Cancel", [], .key(.escape)), ("Export", primary, .key(.enter))])
      return panel
    case .checks(let checks):
      var panel = Panel(title: "Checks", border: .quiet, width: min(width - 8, 96))
      panel.add(Line())
      for line in checksBody(checks, width: panel.inner) { panel.add(line) }
      return panel
    case .help:
      var panel = Panel(title: "Keys", border: .quiet, width: min(width - 8, 96))
      panel.add(Line())
      for line in helpBody(width: panel.inner) { panel.add(line) }
      return panel
    }
  }

  private func hintLine(_ error: String?, _ hint: String) -> Line {
    if let error { return Line("× " + error, .bad) }
    return Line(hint, .quiet)
  }

  private func checksBody(_ checks: [DoctorCheck], width: Int) -> [Line] {
    var lines: [Line] = []
    let titleWidth = checks.map(\.title.count).max() ?? 0
    for check in checks {
      var line = Line()
      switch check.level {
      case .ok: line.add("✓", .good)
      case .warning: line.add("!", .warn)
      case .failure: line.add("×", .bad)
      }
      line.add("  ")
      line.add(check.title.padding(toLength: titleWidth, withPad: " ", startingAt: 0), .strong)
      line.add("  ")
      let indent = 3 + titleWidth + 2
      let summary = wrap(check.summary, max(20, width - indent))
      line.add(summary[0])
      lines.append(line)
      for more in summary.dropFirst() {
        lines.append(Line(String(repeating: " ", count: indent) + more))
      }
      if let fix = check.fix {
        for piece in wrap("fix: " + fix, max(20, width - indent)) {
          lines.append(Line(String(repeating: " ", count: indent) + piece, .quiet))
        }
      }
    }
    return lines
  }

  /// Every key, in two columns when the dialog is wide enough.
  private func helpBody(width: Int) -> [Line] {
    typealias Group = (title: String, keys: [(key: String, meaning: String)])
    let selected: Group = (
      "The selected key",
      [
        ("⏎", "copy it; the clipboard clears itself"), ("e", "give it a new value"),
        ("s", "choose where it goes"), ("r", "rename it"), ("d", "delete it"),
        ("space", "every action; or right-click it"),
      ]
    )
    let everything: Group = (
      "Everything",
      [
        ("↑ ↓  j k", "move"), ("/", "search"), ("tab", "show or hide every value"),
        ("a", "add a key"),
        ("i", "import .env, .json or .csv"), ("x", "export to a file"),
        ("p", "publish to apps"), ("c", "run the checks"),
        (",", "settings"),
        ("esc", "go back"), ("q", "quit"),
      ]
    )
    let typing: Group = (
      "In a dialog",
      [
        ("tab  ⏎", "next part"), ("← →", "choose an option or a button"),
        ("⌃S", "add the key from any part"), ("⌥← ⌥→", "move by word"),
        ("⌃A  ⌃E", "go to the start or end"), ("⌃W  ⌥⌫", "delete a word"),
        ("⌃U", "delete to the start"),
      ]
    )
    let mouse: Group = (
      "Mouse",
      [("click", "select, or press"), ("double-click", "copy"), ("scroll", "move")]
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
    if width >= 84 {
      let left = lines([selected, everything])
      let right = lines([typing, mouse])
      body = (0..<max(left.count, right.count)).map { index in
        var line = Line()
        if index < left.count { line.spans += left[index].spans }
        line.pad(to: 50)
        if index < right.count { line.spans += right[index].spans }
        return line
      }
    } else {
      body = lines([selected, everything, typing, mouse])
    }
    body.append(Line())
    body.append(Line("Keynook never shows a value. Use keynook get NAME in a script.", .quiet))
    return body
  }
}

extension String {
  fileprivate func leftPadded(to width: Int) -> String {
    count >= width ? self : String(repeating: " ", count: width - count) + self
  }

  fileprivate var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}

/// What can be done with one key, in the order the actions menu lists them.
enum KeyAction: CaseIterable {
  case copy, values, newValue, scope, rename, delete

  /// The key that does the same in the list.
  var shortcut: Key {
    switch self {
    case .copy: .enter
    case .values: .tab
    case .newValue: .character("e")
    case .scope: .character("s")
    case .rename: .character("r")
    case .delete: .character("d")
    }
  }

  var label: String {
    switch self {
    case .copy: "⏎"
    case .values: "tab"
    case .newValue: "e"
    case .scope: "s"
    case .rename: "r"
    case .delete: "d"
    }
  }

  func title(valuesShown: Bool) -> String {
    switch self {
    case .copy: "Copy the value"
    case .values: valuesShown ? "Hide values" : "Show every value"
    case .newValue: "Give it a new value"
    case .scope: "Choose where it goes"
    case .rename: "Rename it"
    case .delete: "Delete it"
    }
  }
}
