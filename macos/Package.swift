// swift-tools-version:5.9
import PackageDescription

// The logic builds and is tested on Linux too; the window needs macOS.
let package = Package(
    name: "SlyyHaven",
    platforms: [.macOS(.v13)],
    targets: [
        .target(name: "HavenSetup"),
        .testTarget(name: "HavenSetupTests", dependencies: ["HavenSetup"]),
    ]
)
#if os(macOS)
package.targets.append(.executableTarget(name: "SlyyHaven", dependencies: ["HavenSetup"]))
#endif
