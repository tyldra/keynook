// swift-tools-version: 6.2
import PackageDescription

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
    .target(name: "KeynookCore"),
    .executableTarget(
      name: "keynook",
      dependencies: [
        "KeynookCore",
        .product(name: "ArgumentParser", package: "swift-argument-parser"),
      ]
    ),
    .testTarget(name: "KeynookCoreTests", dependencies: ["KeynookCore"]),
  ]
)
