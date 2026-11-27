/// Keynook's rules for keys, in one place: a key is registered, has a value in the store, and is
/// published to the session. Commands go through here so those three stay in step.
public struct Vault: Sendable {
  public let registry: Registry
  public let store: any SecretStore
  public let session: any SessionEnvironment

  public init(registry: Registry, store: any SecretStore, session: any SessionEnvironment) {
    self.registry = registry
    self.store = store
    self.session = session
  }

  public func names() throws -> [KeyName] { try registry.load().names }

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

  /// Stores a new key, registers it and publishes it.
  public func add(_ name: KeyName, value: SecretValue) throws -> Publication {
    try requireUnregistered(name)
    try store.setValue(value, for: name)
    try registry.update { names in
      if !names.contains(name) { names.append(name) }
    }
    return publish(value, as: name)
  }

  /// Replaces a registered key's value and publishes it.
  public func update(_ name: KeyName, value: SecretValue) throws -> Publication {
    try requireRegistered(name)
    try store.setValue(value, for: name)
    return publish(value, as: name)
  }

  /// Deletes the value first, so a failure leaves the key registered and visible to
  /// `doctor` rather than a value nobody tracks.
  public func remove(_ name: KeyName) throws -> Removal {
    try requireRegistered(name)
    let hadValue = try store.removeValue(for: name)
    try registry.update { $0.removeAll { $0 == name } }
    return Removal(hadValue: hadValue, session: unpublish(name))
  }

  /// Moves a key's value to a new name, in the same place in the list.
  public func rename(_ old: KeyName, to new: KeyName) throws -> Publication {
    let value = try value(of: old)
    try requireUnregistered(new)
    try store.setValue(value, for: new)
    try registry.update { names in
      if let index = names.firstIndex(of: old) {
        names[index] = new
      } else if !names.contains(new) {
        names.append(new)
      }
    }
    _ = try store.removeValue(for: old)
    if case .failed(let error) = unpublish(old) { return .failed(error) }
    return publish(value, as: new)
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

  /// Publishes every registered key that has a value.
  public func publishAll() throws -> [PublishResult] {
    lookUp(try names()).map { lookup in
      switch lookup.result {
      case .found(let value):
        switch publish(value, as: lookup.name) {
        case .published: PublishResult(name: lookup.name, outcome: .published)
        case .failed(let error): PublishResult(name: lookup.name, outcome: .failed(error))
        }
      case .missing: PublishResult(name: lookup.name, outcome: .missing)
      case .failed(let error): PublishResult(name: lookup.name, outcome: .failed(error))
      }
    }
  }

  /// Whether each key has a value, and whether the session holds that same value.
  public func status(of names: [KeyName]) -> [KeyStatus] {
    let lookups = lookUp(names)
    return concurrentMap(lookups) { lookup in
      let published: String?
      do {
        published = try session.value(of: lookup.name)
      } catch {
        return KeyStatus(
          name: lookup.name, stored: lookup.result, session: .unknown(.wrapping(error)))
      }
      let state: KeyStatus.SessionState =
        switch (lookup.result, published) {
        case (_, nil): .absent
        case (.found(let value), let published?): published == value.exposed ? .current : .stale
        case (_, .some): .stale
        }
      return KeyStatus(name: lookup.name, stored: lookup.result, session: state)
    }
  }

  private func publish(_ value: SecretValue, as name: KeyName) -> Publication {
    do {
      try session.set(value, for: name)
      return .published
    } catch {
      return .failed(.wrapping(error))
    }
  }

  private func unpublish(_ name: KeyName) -> Publication {
    do {
      try session.unset(name)
      return .published
    } catch {
      return .failed(.wrapping(error))
    }
  }
}

/// Whether a change reached the session after the Keychain was updated.
public enum Publication: Sendable, Equatable {
  case published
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

  public let name: KeyName
  public let stored: Lookup.Result
  public let session: SessionState
}
