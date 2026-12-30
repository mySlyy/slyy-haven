#if SNAPSHOTS
import HavenSetup
import SwiftUI

/// Renders every screen to a picture, for reviews and the guide; never part of
/// a release build (`swift build -Xswiftc -DSNAPSHOTS`).
///
/// The screens come from the real model, which runs a scripted `havend` in a
/// temporary home folder. usage: SlyyHaven <output folder>
@main
@MainActor
enum Snapshots {
    private static let request = #"{"request_id":"r1","app":"team:T/ai.slyy.mailr","name":"Mailr","ask":{"classes":["flash"],"agent":true}}"#
    private static let apps = #"{"app":"team:T/ai.slyy.mailr","name":"Mailr","classes":["flash"],"agent":true},"#
        + #"{"app":"team:T/ai.slyy.writer","name":"Writer","classes":[],"agent":false}"#
    /// Allowed once, then removed from the Mac.
    private static let removedApp = #"{"app":"team:T/ai.slyy.removed","name":"Removed App","classes":["flash"],"agent":false}"#

    static func main() async throws {
        try await save(.moveToApplications, "01-move-to-applications", folder: "Downloads")
        try await save(.welcome, "02-welcome")
        try await save(link: "unpaired", "03-connect")
        try save(ConnectView(cancel: nil, done: {}, pasted: code(expires: "2099-01-01T12:00:00Z")), "04-connect-code")
        try save(ConnectView(cancel: nil, done: {}, pasted: "wss://slyy.example.com"), "05-connect-incomplete")
        try save(ConnectView(cancel: nil, done: {}, pasted: code(expires: "2020-01-01T12:00:00Z")), "06-connect-expired")
        try save(ConnectView(cancel: {}, done: {}, pasted: code(expires: "2099-01-01T12:00:00Z"), problem: .unreachable),
                 "07-connect-unreachable")
        try save(ConnectView(cancel: nil, done: {}, pasted: code(expires: "2099-01-01T12:00:00Z"), problem: .untrusted),
                 "08-connect-untrusted")
        try await save(link: "connected", "09-connected")
        try await save(link: "connected", requests: request, "10-permission")
        try await save(link: "connected", apps: apps, "11-apps")
        try await save(link: "connecting", apps: apps, "12-reconnecting")
        try await save(link: "revoked", "13-removed-by-server")
        try await save(link: "repair_needed", "14-server-changed")
        try await save(.setUpFailed, "15-could-not-start")
        try await save(.turnedOff, "16-turned-off")
        try await save(link: "connected", apps: removedApp, "17-app-not-on-this-mac")
    }

    private static func code(expires: String) -> String {
        #"{"slyy":1,"url":"wss://slyy.example.com/v1/racp/ws","token":"ppt1.sample","exp":"\#(expires)"}"#
    }

    private static func save(link: String, apps: String = "", requests: String = "", _ name: String) async throws {
        let status = #"{"version":"1","link":{"state":"\#(link)","url":"wss://slyy.example.com/"},"#
            + #""grants":{"apps":[\#(apps)],"pending":[\#(requests)]}}"#
        try await save(nil, name, script: "echo '\(status)'")
    }

    private static func save(
        _ expected: HavenModel.Screen?, _ name: String, folder: String = "Applications", script: String = "exit 1"
    ) async throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("snapshot-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: home) }
        let installation = Installation(
            app: home.appendingPathComponent("\(folder)/Slyy Haven.app"), version: "1", home: home)
        for file in [installation.program, installation.agent] {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        }
        try "#!/bin/sh\n\(script)\n".write(to: installation.program, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: installation.program.path)
        if expected != .welcome {
            let plist = ["ProgramArguments": [installation.program.path]]
            try PropertyListSerialization.data(fromPropertyList: plist, format: .xml, options: 0).write(to: installation.agent)
        }
        let model = HavenModel(
            installation: installation, havend: Havend(program: installation.program), patience: 0,
            isTurnedOff: { expected == .turnedOff })
        await model.refresh()
        if let expected, model.screen != expected { fatalError("\(name) shows \(model.screen)") }
        try save(ContentView(), name, haven: Haven(model: model))
    }

    private static func save(_ view: some View, _ name: String, haven: Haven? = nil) throws {
        let screen = view.environmentObject(haven ?? Haven()).environment(\.controlActiveState, .key).fillsWindow()
        try write(screen, name, to: URL(fileURLWithPath: CommandLine.arguments[1]))
    }
}

#if os(macOS)
/// Draws itself as the window somebody works in, without the focus of a real one.
private final class ActiveWindow: NSWindow {
    override var isKeyWindow: Bool { true }
    override var isMainWindow: Bool { true }
}

@MainActor
private func write(_ view: some View, _ name: String, to folder: URL) throws {
    NSApplication.shared.setActivationPolicy(.accessory)
    for (look, suffix) in [(NSAppearance.Name.aqua, ""), (.darkAqua, "-dark")] {
        let size = NSRect(x: 0, y: 0, width: ContentView.width, height: ContentView.height)
        let window = ActiveWindow(contentRect: size, styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.title = "Slyy Haven"
        window.appearance = NSAppearance(named: look)
        window.contentView = NSHostingView(rootView: view)
        window.orderFrontRegardless()
        // Forms lay themselves out in a later turn of the run loop.
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
        guard let frame = window.contentView?.superview else { fatalError("no window") }
        // As on a plain display and as on a Retina display.
        for (scale, mark) in [(1, ""), (2, "@2x")] {
            guard let bitmap = NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: Int(frame.bounds.width) * scale, pixelsHigh: Int(frame.bounds.height) * scale,
                bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
            else { fatalError("no picture") }
            bitmap.size = frame.bounds.size
            frame.cacheDisplay(in: frame.bounds, to: bitmap)
            try bitmap.representation(using: .png, properties: [:])?
                .write(to: folder.appendingPathComponent("\(name)\(suffix)\(mark).png"))
        }
        window.close()
    }
}
#endif
#endif
