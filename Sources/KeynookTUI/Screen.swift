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
  /// The profile on where the screen opened, and the project there.
  public let profile: () -> ProfileView
  /// Switches the profile for the project's folder or everywhere; returns what to tell the
  /// person. Nil where switching isn't available.
  public let switchProfile: ((Profile?, ProfileReach) throws -> String)?
  /// Files near the typed path that import could read, for the import dialog to suggest.
  public let importSuggestions: (String) -> [String]

  public init(
    vault: Vault, copy: @escaping (KeyName, SecretValue) throws -> Void,
    checks: @escaping () -> [DoctorCheck], readFile: @escaping (String) throws -> String,
    settings: SettingsAccess? = nil,
    export: ((String) throws -> Int)? = nil,
    plainTextKeys: @escaping () -> [FoundKeys] = { [] }, now: @escaping () -> Date = Date.init,
    profile: @escaping () -> ProfileView = { ProfileView() },
    switchProfile: ((Profile?, ProfileReach) throws -> String)? = nil,
    importSuggestions: @escaping (String) -> [String] = { _ in [] }
  ) {
    self.profile = profile
    self.switchProfile = switchProfile
    self.importSuggestions = importSuggestions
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
/// A header line names the profile on and the project. The keys sit in one panel with the
/// search box above them, and on a wide screen the selected key's detail sits beside them;
/// the hints for the keys that work now run along the bottom. Settings take the panels' place.
/// Anything that asks for input or confirmation opens as a dialog in the middle of the
/// screen, over the dimmed screen, and closes with escape.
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
    /// Settings, drawn in place of the panels rather than as a dialog.
    case settings(SettingsState, row: SettingsRow)
    /// Connect terminals and apps, offered the first time the screen opens.
    case setup(terminals: Bool, apps: Bool, focus: SetupPart)
    case uninstall(focus: UninstallPart)
    /// The export dialog; `then` is where escape goes back to.
    case exportFile(Field, fromUninstall: Bool)
    /// A newer version is out: Later or Update now. Escape goes back to settings when it came
    /// from there.
    case update(String, installFocused: Bool, fromSettings: Bool)
    /// Everything that can be done with one key, from space or a right click.
    case actions(KeyName, focus: Int)
    /// Every action and every key, found by typing part of its name: ⌃K.
    case palette(Field, focus: Int)
    /// Which profile fills the names, and how far the switch reaches: P.
    case profile(ProfileForm)
    case help
  }

  struct Field {
    var input = TextInput()
    var error: String?
  }

  /// The add dialog: a name, a value, where the key goes and its two buttons, one part focused
  /// at a time. Enter on a field or the options moves on; only a button acts.
  struct AddForm {
    enum Part: Int, CaseIterable { case name, value, scope, profile, cancel, add }
    var name = Field()
    var value = Field()
    var scope = 0
    /// 0 for the name itself, else one more than the profile's place in the choices.
    var profile = 0
    var focus = Part.name
  }

  /// The profile dialog: a profile, or none, and where the switch applies.
  struct ProfileForm {
    enum Part: Int, CaseIterable { case pick, reach, cancel, apply }
    /// 0 for none, else one more than the profile's place in the choices.
    var pick: Int
    var reach: Int
    var focus = Part.pick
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
  /// The profile on and the project here, read with the keys.
  var profileView = ProfileView()
  /// This version, and a newer one when the last check found it, for the header.
  var version: String?
  var newerVersion: String?
  /// Names whose profile keys are folded away under them.
  var folded: Set<KeyName> = []
  /// Startup files with keys in plain text, offered while there are no keys.
  var found: [FoundKeys] = []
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

  /// The suffixes that put a key under another: the project's profiles, dev and prod, and the
  /// one on.
  var groupingProfiles: [Profile] {
    var profiles = profileView.choices
    for profile in [Profile.dev, .prod] + [profileView.profile].compactMap(\.self)
    where !profiles.contains(profile) {
      profiles.append(profile)
    }
    return profiles
  }

  /// The lines of the list: every key matching the search, profile keys under their names.
  var visibleItems: [ListItem] {
    listItems(rows, profiles: groupingProfiles, folded: folded, matching: filter.text)
  }

  var selectedItem: ListItem? {
    let items = visibleItems
    return items.indices.contains(cursor) ? items[cursor] : nil
  }

  /// The selected key; nil on a name with only profile keys.
  var selected: KeyRow? { selectedItem?.row }

  /// Where a key, or a name over profile keys, is in the list.
  func index(of name: KeyName) -> Int? {
    visibleItems.firstIndex { $0.name == name }
  }

  /// The ways to bring keys in, offered in the list while there are none.
  var starterParts: [StarterPart] {
    found.map(StarterPart.importFound) + [.addKey, .importFile]
  }

  /// The profile that fills `base` now, when one of its profile keys does.
  func profileInUse(for base: KeyName) -> Profile? {
    guard let profile = profileView.profile, let variant = profile.variant(of: base),
      rows.contains(where: { $0.name == variant })
    else { return nil }
    return profile
  }

  var isDialogOpen: Bool {
    switch mode {
    case .browse, .search, .settings: false
    default: true
    }
  }

  /// Reads every key again, keeping the selection on the same name when it still exists.
  public mutating func reload(selecting name: KeyName? = nil) {
    let keep = name ?? selectedItem?.name
    profileView = services.profile()
    if let state = services.settings?.load() {
      version = state.version
      newerVersion = state.newerVersion
    }
    do {
      rows = try services.vault.status().map(KeyRow.init)
      loadError = nil
      if shownValues != nil { readValues() }
    } catch {
      rows = []
      loadError = KeynookError.wrapping(error).message
    }
    found = rows.isEmpty && loadError == nil ? services.plainTextKeys() : []
    if let keep, let index = index(of: keep) {
      cursor = index
    }
    clampCursor()
  }

  /// Scrolls so the selection is on screen in a window `height` lines tall and `width` wide;
  /// without a width, as if the detail panel were off.
  public mutating func prepare(height: Int, width: Int = 0) {
    pageSize = Self.listHeight(for: height, withStatus: !showsDetail(width: width))
    clampCursor()
    if cursor < scroll { scroll = cursor }
    if cursor >= scroll + pageSize { scroll = cursor - pageSize + 1 }
    scroll = max(0, min(scroll, visibleItems.count - pageSize))
  }

  private mutating func clampCursor() {
    let count = rows.isEmpty && loadError == nil ? starterParts.count : visibleItems.count
    cursor = max(0, min(cursor, count - 1))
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
        !isDialogOpen, !rows.isEmpty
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
      if key == .tab, let suggestion = services.importSuggestions(field.input.text).first {
        // Tab completes the path to the first file suggested.
        field.input = TextInput(suggestion)
        mode = .importFile(field)
      } else if edit(&field, key) {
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
    case .palette(let field, let focus): return choosePaletteCommand(field, focus, key)
    case .profile(let form): chooseProfile(form, key)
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
      // The where-it-goes choices are 0 to 2, the profile choices 10 and on.
      if index >= 10 {
        form.focus = .profile
        form.profile = index - 10
      } else {
        form.focus = .scope
        form.scope = index
      }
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
    case (.part(let part), .browse) where rows.isEmpty:
      // The ways in, listed while there are no keys.
      if starterParts.indices.contains(part) {
        cursor = part
        choose(starterParts[part])
      }
    case (.part(let part), .palette(let field, _)):
      return choosePaletteCommand(field, part, .enter)
    case (.option(let index), .profile(var form)):
      // Options are numbered: 10 × part + choice.
      if index / 10 == ProfileForm.Part.pick.rawValue {
        form.pick = index % 10
        form.focus = .pick
      } else {
        form.reach = index % 10
        form.focus = .reach
      }
      mode = .profile(form)
    case (.part(let part), .profile(var form)):
      if part == ProfileForm.Part.apply.rawValue {
        applyProfile(form)
      } else {
        form.focus = ProfileForm.Part(rawValue: part) ?? .pick
        if form.focus == .cancel { mode = .browse } else { mode = .profile(form) }
      }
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
    if rows.isEmpty, loadError == nil {
      // With no keys, the list offers the ways to bring them in.
      switch key {
      case .up, .character("k"):
        cursor -= 1
        clampCursor()
        return true
      case .down, .character("j"):
        cursor += 1
        clampCursor()
        return true
      case .enter, .character(" "):
        let parts = starterParts
        if parts.indices.contains(cursor) { choose(parts[cursor]) }
        return true
      default: break
      }
    }
    switch key {
    case .up, .character("k"): cursor -= 1
    case .down, .character("j"): cursor += 1
    case .home, .character("g"): cursor = 0
    case .end, .character("G"): cursor = visibleItems.count - 1
    case .left: fold(true)
    case .right: fold(false)
    case .character("P"): openProfile()
    case .character("U"):
      if let newer = newerVersion {
        mode = .update(newer, installFocused: true, fromSettings: false)
      }
    case .control("k"): mode = .palette(Field(), focus: 0)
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

  /// Folds a name's profile keys away under it, or opens them; on a profile key, folding goes
  /// to its name.
  private mutating func fold(_ shut: Bool) {
    guard let item = selectedItem, let base = item.base else { return }
    if shut { folded.insert(base) } else { folded.remove(base) }
    if let index = index(of: base), shut { cursor = index }
  }

  /// Enter, or a second click: copies the selected key, or asks for a value when it has none.
  /// On a name with only profile keys, it folds them or opens them.
  private mutating func activate() {
    if case .group(let name) = selectedItem {
      fold(!folded.contains(name))
      return
    }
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
    case .scope, .setup, .actions, .palette: true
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
    if let index = index(of: name) { cursor = index }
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
    // Down, tab and enter go to the next part; from the profile, to Add key.
    case (.down, .name), (.tab, .name), (.enter, .name): move(&form, to: .value)
    case (.down, .value), (.tab, .value), (.enter, .value): move(&form, to: .scope)
    case (.down, .scope), (.tab, .scope), (.enter, .scope): move(&form, to: .profile)
    case (.down, .profile), (.tab, .profile), (.enter, .profile): move(&form, to: .add)
    case (.tab, .add): form.focus = .cancel
    case (.tab, .cancel): form.focus = .name
    case (.up, .value), (.backTab, .value): form.focus = .name
    case (.up, .scope), (.backTab, .scope): form.focus = .value
    case (.up, .profile), (.backTab, .profile): form.focus = .scope
    case (.up, .add), (.up, .cancel), (.backTab, .add): form.focus = .profile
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
    case (.left, .profile), (.character("h"), .profile):
      let count = profileView.choices.count + 1
      form.profile = (form.profile + count - 1) % count
    case (.right, .profile), (.character("l"), .profile), (.character(" "), .profile):
      form.profile = (form.profile + 1) % (profileView.choices.count + 1)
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

  /// The profile the add dialog saves for, if one is chosen.
  func profile(in form: AddForm) -> Profile? {
    let choices = profileView.choices
    return choices.indices.contains(form.profile - 1) ? choices[form.profile - 1] : nil
  }

  /// The name the add dialog saves under: NAME, or NAME_DEV for the dev profile.
  private func checkName(_ form: inout AddForm) -> KeyName? {
    do {
      var name = try KeyName(form.name.input.text)
      if let profile = profile(in: form) {
        guard let variant = profile.variant(of: name) else {
          form.name.error = "\(name)\(profile.suffix) is too long for a key name."
          form.focus = .name
          return nil
        }
        name = variant
      }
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

  /// One of the ways in that the list offers while there are no keys.
  private mutating func choose(_ part: StarterPart) {
    switch part {
    case .importFound(let found):
      mode = .browse
      importFile(Field(input: TextInput(found.path)))
    case .importFile: mode = .importFile(Field())
    case .addKey: mode = .add(AddForm())
    }
  }

  // MARK: - Profile and commands

  /// The profile dialog, on the profile that's on now, for the folder when there's a project.
  private mutating func openProfile() {
    let current = profileView.profile.flatMap { profileView.choices.firstIndex(of: $0) }
    mode = .profile(ProfileForm(pick: current.map { $0 + 1 } ?? 0, reach: 0))
  }

  /// Where a switch made here can reach: the folder when the screen opened in a project.
  var profileReaches: [ProfileReach] {
    profileView.project == nil ? [.everywhere] : [.folder, .everywhere]
  }

  /// Left and right change the focused choice; up, down and tab move; enter switches.
  private mutating func chooseProfile(_ form: ProfileForm, _ key: Key) {
    var form = form
    let parts = ProfileForm.Part.allCases.count
    switch key {
    case .escape, .control("c"), .character("q"):
      mode = .browse
      return
    case .up, .backTab, .character("k"):
      form.focus = ProfileForm.Part(rawValue: (form.focus.rawValue + parts - 1) % parts) ?? .pick
    case .down, .tab, .character("j"):
      form.focus = ProfileForm.Part(rawValue: (form.focus.rawValue + 1) % parts) ?? .pick
    case .left, .right, .character("h"), .character("l"):
      let step = key == .left || key == .character("h") ? -1 : 1
      switch form.focus {
      case .pick:
        let count = profileView.choices.count + 1
        form.pick = (form.pick + step + count) % count
      case .reach:
        let count = profileReaches.count
        form.reach = (form.reach + step + count) % count
      case .cancel, .apply:
        form.focus = form.focus == .cancel ? .apply : .cancel
      }
    case .enter, .character(" "):
      if form.focus == .cancel {
        mode = .browse
      } else {
        applyProfile(form)
      }
      return
    default: break
    }
    mode = .profile(form)
  }

  private mutating func applyProfile(_ form: ProfileForm) {
    guard let switchProfile = services.switchProfile else {
      mode = .browse
      say("Switching profiles isn't available here.", .problem)
      return
    }
    let choices = profileView.choices
    let profile = choices.indices.contains(form.pick - 1) ? choices[form.pick - 1] : nil
    let reaches = profileReaches
    let reach = reaches.indices.contains(form.reach) ? reaches[form.reach] : .everywhere
    mode = .browse
    do {
      let message = try switchProfile(profile, reach)
      reload()
      say(message)
    } catch {
      fail(error)
    }
  }

  /// A command the palette finds: an action, or copying a key.
  struct PaletteCommand {
    enum Run {
      case key(Key)
      case copy(KeyName)
    }
    let title: String
    let label: String
    let run: Run
  }

  /// Every action, then every key, whose title contains `text`.
  func paletteCommands(matching text: String) -> [PaletteCommand] {
    var commands: [PaletteCommand] = [
      .init(title: "Add a key", label: "a", run: .key(.character("a"))),
      .init(title: "Switch profile", label: "P", run: .key(.character("P"))),
      .init(
        title: shownValues == nil ? "Show every value" : "Hide values", label: "tab",
        run: .key(.tab)),
      .init(title: "Import keys from a file", label: "i", run: .key(.character("i"))),
      .init(title: "Export keys to a file", label: "x", run: .key(.character("x"))),
      .init(title: "Publish keys to apps", label: "p", run: .key(.character("p"))),
      .init(title: "Run the checks", label: "c", run: .key(.character("c"))),
      .init(title: "Settings", label: ",", run: .key(.character(","))),
      .init(title: "Keys and mouse", label: "?", run: .key(.character("?"))),
    ]
    commands += rows.filter { $0.length != nil }.map {
      .init(title: "Copy \($0.name)", label: $0.scope.label, run: .copy($0.name))
    }
    guard !text.isEmpty else { return commands }
    return commands.filter { $0.title.localizedCaseInsensitiveContains(text) }
  }

  /// Typing narrows the commands; up and down choose; enter runs one.
  private mutating func choosePaletteCommand(_ field: Field, _ focus: Int, _ key: Key) -> Bool {
    var field = field
    var focus = focus
    let commands = paletteCommands(matching: field.input.text)
    switch key {
    case .up, .backTab: focus = max(0, focus - 1)
    case .down, .tab: focus = min(max(0, commands.count - 1), focus + 1)
    case .enter:
      mode = .browse
      guard commands.indices.contains(focus) else { return true }
      switch commands[focus].run {
      case .key(let key): return browse(key)
      case .copy(let name):
        filter.clear()
        if let index = index(of: name) { cursor = index }
        copySelected()
      }
      return true
    default:
      guard edit(&field, key) else { return true }
      focus = 0
    }
    mode = .palette(field, focus: focus)
    return true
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

}

extension String {
  var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}

/// What can be done with one key, in the order the actions menu lists them.
enum KeyAction: CaseIterable {
  case copy, values, newValue, scope, profile, rename, delete

  /// The key that does the same in the list.
  var shortcut: Key {
    switch self {
    case .copy: .enter
    case .values: .tab
    case .newValue: .character("e")
    case .scope: .character("s")
    case .profile: .character("P")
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
    case .profile: "P"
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
    case .profile: "Switch the profile"
    case .rename: "Rename it"
    case .delete: "Delete it"
    }
  }
}
