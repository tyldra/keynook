// swift-tools-version: 6.2
import PackageDescription

/// The language features that become the default in Swift 7, adopted now, plus strict memory
/// safety so every use of an unsafe construct is marked and explained.
let swiftSettings: [SwiftSetting] = [
  .enableUpcomingFeature("ExistentialAny"),
  .enableUpcomingFeature("MemberImportVisibility"),
  .enableUpcomingFeature("InternalImportsByDefault"),
  .enableUpcomingFeature("InferIsolatedConformances"),
  .enableUpcomingFeature("NonisolatedNonsendingByDefault"),
  .enableUpcomingFeature("ImmutableWeakCaptures"),
  .strictMemorySafety(),
]

let package = Package(
  name: "Keynook",
  platforms: [.macOS(.v15)],
  products: [
    .executable(name: "keynook", targets: ["keynook"])
  ],
  dependencies: [
    .package(url: "https://github.com/apple/swift-argument-parser", from: "1.8.2")
  ],
  targets: [
    .target(name: "KeynookCore", swiftSettings: swiftSettings),
    .target(name: "KeynookTUI", dependencies: ["KeynookCore"], swiftSettings: swiftSettings),
    .executableTarget(
      name: "keynook",
      dependencies: [
        "KeynookCore",
        "KeynookTUI",
        .product(name: "ArgumentParser", package: "swift-argument-parser"),
      ],
      swiftSettings: swiftSettings
    ),
    .testTarget(
      name: "KeynookCoreTests", dependencies: ["KeynookCore", "KeynookTUI"],
      swiftSettings: swiftSettings),
  ]
)
