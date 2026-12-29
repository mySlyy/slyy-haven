// swift-tools-version:5.10
import Foundation
import PackageDescription

// The part of Mailr that talks to Haven, for scripts/journey_check.py. MAILR is
// a checkout of slyy-mailr; nothing of this is in the app.
let mailr = ProcessInfo.processInfo.environment["MAILR"] ?? "mailr"
let package = Package(
    name: "MailrClient",
    platforms: [.macOS(.v14)],
    dependencies: [.package(path: "\(mailr)/Packages/SlyyMailKit")],
    targets: [.executableTarget(name: "MailrClient", dependencies: ["SlyyMailKit"])]
)
