// swift-tools-version: 5.9
// Qumi Apple scaffold — see README.md. This is a SwiftPM package so CI on
// macOS runners can build it without a checked-in .xcodeproj. To ship on the
// App Store later, wrap Sources/Qumi in a real Xcode app target (bundle id,
// entitlements, signing) — none of that exists yet, and none is faked here.
import PackageDescription

let package = Package(
    name: "Qumi",
    platforms: [
        .iOS(.v16),
        .macOS(.v13),
        .tvOS(.v16),
        .watchOS(.v9),
        // visionOS needs swift-tools 5.9+ and a newer SDK than some CI
        // images carry; it is listed in README as a target to enable once
        // the macOS runner image is confirmed, not silently assumed.
    ],
    products: [
        .executable(name: "Qumi", targets: ["Qumi"])
    ],
    targets: [
        .executableTarget(name: "Qumi", path: "Sources/Qumi"),
        // Offline unit tests (NDJSON parse, merge diff, WebTek mock).
        // Run by the qumi-apple CI workflow on macOS runners.
        .testTarget(name: "QumiTests", dependencies: ["Qumi"], path: "Tests/QumiTests")
    ]
)
