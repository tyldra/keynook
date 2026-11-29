/// Keynook's rules for keys, in one place: a key is registered with a scope, has a value in the
/// store, and is in the login session exactly when its scope reaches apps. Commands go through
/// here so those three stay in step.
public struct Vault: Sendable {
  public let registry: Registry
  public let store: any SecretStore
  public let session: any SessionEnvironment
  /// The profile on everywhere, read each time so a change in Settings counts at once. With
  /// prod on, apps get NAME from NAME_PROD.
  public let profile: @Sendable () -> Profile?
  /// Where the names a profile gave apps are remembered; nil keeps no record.
  public let overrideLog: OverrideLog?

  public init(
    registry: Registry, store: any SecretStore, session: any SessionEnvironment,
    profile: @escaping @Sendable () -> Profile? = { nil }, overrideLog: OverrideLog? = nil
  ) {
    self.registry = registry
    self.store = store
    self.session = session
    self.profile = profile
    self.overrideLog = overrideLog
  }

  /// The names apps get from the profile's keys, each with the key that fills it: every
  /// `NAME_PROFILE` key fills `NAME`, unless `NAME` is a key of its own kept out of apps.
  public func appOverrides(_ entries: [Registry.Entry]) -> [KeyName: KeyName] {
    guard let profile = profile() else { return [:] }
    let scopes = Dictionary(entries.map { ($0.name, $0.scope) }) { first, _ in first }
    var overrides: [KeyName: KeyName] = [:]
    for entry in entries {
      guard let base = profile.base(of: entry.name) else { continue }
      if let scope = scopes[base], !scope.reachesApps { continue }
      overrides[base] = entry.name
    }
    return overrides
  }

  /// After a change, puts the profile's values back over the plain ones in the session.
  private func republishProfile() {
    guard profile() != nil else { return }
    _ = try? publishAll()
  }

  public func entries() throws -> [Registry.Entry] { try registry.load().entries }

  public func names() throws -> [KeyName] { try entries().map(\.name) }

  /// The keys every shell gets: those whose scope reaches shells.
  public func shellNames() throws -> [KeyName] {
    try entries().filter(\.scope.reachesShells).map(\.name)
  }

  public func isRegistered(_ name: KeyName) throws -> Bool { try names().contains(name) }

  public func requireRegistered(_ name: KeyName) throws {
    guard try isRegistered(name) else {
      throw KeynookError("\(name) isn't in Keynook.", hint: "Add it with: keynook add \(name)")
    }
  }

  public func requireUnregistered(_ name: KeyName) throws {
    guard try !isRegistered(name) else {
      throw KeynookError(
        "\(name) is already in Keynook.", hint: "Change its value with: keynook set \(name)")
    }
  }

  /// A registered key's scope.
  public func scope(of name: KeyName) throws -> KeyScope {
    guard let entry = try entries().first(where: { $0.name == name }) else {
      throw KeynookError("\(name) isn't in Keynook.", hint: "Add it with: keynook add \(name)")
    }
    return entry.scope
  }

  /// Stores a new key, registers it and, when its scope reaches apps, publishes it.
  public func add(_ name: KeyName, value: SecretValue, scope: KeyScope = .everywhere) throws
    -> Publication
  {
    try requireUnregistered(name)
    try store.setValue(value, for: name)
    try registry.update { entries in
      if !entries.contains(where: { $0.name == name }) {
        entries.append(Registry.Entry(name, scope: scope))
      }
    }
    defer { republishProfile() }
    return reconcile(name, value: value, scope: scope)
  }

  /// Replaces a registered key's value and updates the session to match.
  public func update(_ name: KeyName, value: SecretValue) throws -> Publication {
    let scope = try scope(of: name)
    try store.setValue(value, for: name)
    defer { republishProfile() }
    return reconcile(name, value: value, scope: scope)
  }

  /// Changes where a key goes, publishing or withdrawing it from the session to match.
  public func setScope(_ scope: KeyScope, for name: KeyName) throws -> Publication {
    let value = try value(of: name)
    try registry.update { entries in
      if let index = entries.firstIndex(where: { $0.name == name }) {
        entries[index].scope = scope
      }
    }
    defer { republishProfile() }
    return reconcile(name, value: value, scope: scope)
  }

  /// Deletes the value first, so a failure leaves the key registered and visible to
  /// `doctor` rather than a value nobody tracks.
  public func remove(_ name: KeyName) throws -> Removal {
    try requireRegistered(name)
    let hadValue = try store.removeValue(for: name)
    try registry.update { $0.removeAll { $0.name == name } }
    defer { republishProfile() }
    return Removal(hadValue: hadValue, session: withdraw(name))
  }

  /// Moves a key's value to a new name, keeping its scope and its place in the list.
  public func rename(_ old: KeyName, to new: KeyName) throws -> Publication {
    let value = try value(of: old)
    let scope = try scope(of: old)
    try requireUnregistered(new)
    try store.setValue(value, for: new)
    try registry.update { entries in
      if let index = entries.firstIndex(where: { $0.name == old }) {
        entries[index].name = new
      } else if !entries.contains(where: { $0.name == new }) {
        entries.append(Registry.Entry(new, scope: scope))
      }
    }
    _ = try store.removeValue(for: old)
    defer { republishProfile() }
    if case .failed(let error) = withdraw(old) { return .failed(error) }
    return reconcile(new, value: value, scope: scope)
  }

  /// A registered key's value; a missing value or an unregistered name is an error.
  public func value(of name: KeyName) throws -> SecretValue {
    try requireRegistered(name)
    guard let value = try store.value(for: name) else {
      throw KeynookError(
        "\(name) is in Keynook but has no value in the Keychain.",
        hint: "Set it again with: keynook set \(name)")
    }
    return value
  }

  /// Reads several values at once, keeping the order of `names`.
  public func lookUp(_ names: [KeyName]) -> [Lookup] {
    concurrentMap(names) { name in
      do {
        guard let value = try store.value(for: name) else {
          return Lookup(name: name, result: .missing)
        }
        return Lookup(name: name, result: .found(value))
      } catch {
        return Lookup(name: name, result: .failed(.wrapping(error)))
      }
    }
  }

  /// Makes the session match the registry: every key whose scope reaches apps is published,
  /// and every other key is taken out of it. With a profile on, a name its keys fill gets the
  /// profile's value instead, and a name only a profile filled goes when the profile does.
  public func publishAll() throws -> [PublishResult] {
    let entries = try entries()
    let overrides = appOverrides(entries)
    let forApps = entries.filter { $0.scope.reachesApps && overrides[$0.name] == nil }.map(\.name)
    var results: [KeyName: PublishResult] = [:]
    let bases = overrides.keys.sorted()
    for (base, lookup) in zip(bases, lookUp(bases.compactMap { overrides[$0] })) {
      let outcome: PublishResult.Outcome =
        switch lookup.result {
        case .found(let value):
          switch reconcile(base, value: value, scope: .everywhere) {
          case .published, .keptOutOfApps: .published
          case .failed(let error): .failed(error)
          }
        case .missing: .missing
        case .failed(let error): .failed(error)
        }
      results[base] = PublishResult(name: base, outcome: outcome)
    }
    let registeredForApps = Set(entries.filter(\.scope.reachesApps).map(\.name))
    for old in overrideLog?.load() ?? []
    where overrides[old] == nil && !registeredForApps.contains(old) {
      _ = withdraw(old)
    }
    try? overrideLog?.save(bases)
    for lookup in lookUp(forApps) {
      let outcome: PublishResult.Outcome =
        switch lookup.result {
        case .found(let value):
          switch reconcile(lookup.name, value: value, scope: .everywhere) {
          case .published, .keptOutOfApps: .published
          case .failed(let error): .failed(error)
          }
        case .missing: .missing
        case .failed(let error): .failed(error)
        }
      results[lookup.name] = PublishResult(name: lookup.name, outcome: outcome)
    }
    for entry in entries where !entry.scope.reachesApps {
      let outcome: PublishResult.Outcome =
        switch withdraw(entry.name) {
        case .failed(let error): .failed(error)
        case .published, .keptOutOfApps: .keptOutOfApps
        }
      results[entry.name] = PublishResult(name: entry.name, outcome: outcome)
    }
    let unregistered = bases.filter { base in !entries.contains { $0.name == base } }
    return (entries.map(\.name) + unregistered).compactMap { results[$0] }
  }

  /// Every registered key's value and session state, in registry order.
  public func status() throws -> [KeyStatus] { status(of: try entries()) }

  /// Whether each key has a value, and whether the session holds what its scope says it should.
  public func status(of entries: [Registry.Entry]) -> [KeyStatus] {
    let lookups = lookUp(entries.map(\.name))
    // A name a profile fills should hold the profile's value in the session.
    let overrides = appOverrides((try? self.entries()) ?? entries)
    let profileValues = Dictionary(
      uniqueKeysWithValues: lookUp(Array(overrides.values)).map { ($0.name, $0.result) })
    return concurrentMap(Array(zip(entries, lookups))) { entry, lookup in
      // Only a hint of the value leaves this function.
      let stored: KeyStatus.Stored =
        switch lookup.result {
        case .found(let value): .found(ValueHint(value))
        case .missing: .missing
        case .failed(let error): .failed(error)
        }
      let published: String?
      do {
        published = try session.value(of: lookup.name)
      } catch {
        return KeyStatus(
          name: lookup.name, scope: entry.scope, stored: stored,
          session: .unknown(.wrapping(error)))
      }
      let expected = overrides[entry.name].flatMap { profileValues[$0] } ?? lookup.result
      let state: KeyStatus.SessionState =
        switch (expected, published) {
        case (_, nil): .absent
        case (.found(let value), let published?): published == value.exposed ? .current : .stale
        case (_, .some): .stale
        }
      return KeyStatus(name: lookup.name, scope: entry.scope, stored: stored, session: state)
    }
  }

  /// Puts the value in the session when the scope reaches apps, and takes it out otherwise.
  private func reconcile(_ name: KeyName, value: SecretValue, scope: KeyScope) -> Publication {
    guard scope.reachesApps else {
      if case .failed(let error) = withdraw(name) { return .failed(error) }
      return .keptOutOfApps
    }
    do {
      try session.set(value, for: name)
      return .published
    } catch {
      return .failed(.wrapping(error))
    }
  }

  private func withdraw(_ name: KeyName) -> Publication {
    do {
      try session.unset(name)
      return .published
    } catch {
      return .failed(.wrapping(error))
    }
  }
}

/// What a change did to the login session after the Keychain was updated.
public enum Publication: Sendable, Equatable {
  /// The session now matches: it holds the value, or no longer holds a removed key.
  case published
  /// The key's scope keeps it out of apps, and the session doesn't hold it.
  case keptOutOfApps
  case failed(KeynookError)
}

public struct Removal: Sendable, Equatable {
  public let hadValue: Bool
  public let session: Publication
}

/// One key's value as read from the store.
public struct Lookup: Sendable, Equatable {
  public enum Result: Sendable, Equatable {
    case found(SecretValue)
    case missing
    case failed(KeynookError)
  }

  public let name: KeyName
  public let result: Result
}

public struct PublishResult: Sendable, Equatable {
  public enum Outcome: Sendable, Equatable {
    case published
    /// The key's scope keeps it out of apps; it was taken out of the session.
    case keptOutOfApps
    case missing
    case failed(KeynookError)
  }

  public let name: KeyName
  public let outcome: Outcome
}

public struct KeyStatus: Sendable, Equatable {
  public enum SessionState: Sendable, Equatable {
    /// The session holds the stored value.
    case current
    /// The session holds a different value, or a value for a key with nothing stored.
    case stale
    case absent
    case unknown(KeynookError)
  }

  /// What the Keychain holds for the key, as a hint: never the value itself.
  public enum Stored: Sendable, Equatable {
    case found(ValueHint)
    case missing
    case failed(KeynookError)
  }

  public let name: KeyName
  public let scope: KeyScope
  public let stored: Stored
  public let session: SessionState

  public init(name: KeyName, scope: KeyScope, stored: Stored, session: SessionState) {
    self.name = name
    self.scope = scope
    self.stored = stored
    self.session = session
  }

  /// Whether the session differs from what the scope asks for, so `keynook publish`
  /// would change it: a key for apps that is missing or out of date there, or a key kept out of
  /// apps that is still there.
  public var needsPublish: Bool {
    switch (scope.reachesApps, session) {
    case (true, .current): false
    case (true, .absent): if case .found = stored { true } else { false }
    case (true, _): true
    case (false, .absent): false
    case (false, _): true
    }
  }
}
