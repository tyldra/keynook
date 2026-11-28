/// Where a key's value goes without being asked for by name.
///
/// The narrower the scope, the fewer programs hold the value: an app, and every program it
/// starts, can read its whole environment.
public enum KeyScope: String, CaseIterable, Sendable {
  /// Every shell, and every app opened from now on. The default.
  case everywhere
  /// Shells only. The value never enters the login session, so apps don't get it.
  case shells
  /// Nowhere by itself: only a command that names the key, such as
  /// `keynook run --only NAME`, gets it.
  case onDemand = "on-demand"

  public var reachesShells: Bool { self != .onDemand }
  public var reachesApps: Bool { self == .everywhere }
}
