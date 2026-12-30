import Foundation
@testable import HavenSetup

/// A home folder with an app in it whose `havend` is a script: it keeps its
/// state in files and logs how it was called.
struct TestMac {
    static let version = "0.3.0"
    let home: URL
    let installation: Installation

    init(folder: String = "Applications") throws {
        home = FileManager.default.temporaryDirectory.appendingPathComponent("haven-\(UUID().uuidString)")
        installation = Installation(
            app: home.appendingPathComponent("\(folder)/Slyy Haven.app"), version: Self.version, home: home, shared: nil)
        let bin = installation.program.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: bin, withIntermediateDirectories: true)
        try Self.script.write(to: installation.program, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: installation.program.path)
        try "#!/bin/sh\necho \"$*\" >> \"$HOME/launchctl-calls\"\n"
            .write(to: home.appendingPathComponent("launchctl"), atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: home.appendingPathComponent("launchctl").path)
        try set("version", Self.version)
        try set("link", "unpaired")
    }

    var havend: Havend { havend() }

    func havend(timeLimit: TimeInterval = 15) -> Havend {
        Havend(program: installation.program, environment: ["HOME": home.path], timeLimit: timeLimit)
    }

    @MainActor
    func model(
        timeLimit: TimeInterval = 15, patience: TimeInterval = 10, isTurnedOff: @escaping () -> Bool = { false }
    ) -> HavenModel {
        HavenModel(
            installation: installation, havend: havend(timeLimit: timeLimit), patience: patience,
            launchctl: Havend(program: home.appendingPathComponent("launchctl"), environment: ["HOME": home.path]),
            isTurnedOff: isTurnedOff)
    }

    /// Puts an app with this bundle identifier and version at `path`.
    @discardableResult
    func add(app path: String, id: String, version: String = "1") throws -> URL {
        let app = home.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: app.appendingPathComponent("Contents"), withIntermediateDirectories: true)
        let info = ["CFBundleIdentifier": id, "CFBundleShortVersionString": version]
        try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0)
            .write(to: app.appendingPathComponent("Contents/Info.plist"))
        return app
    }

    func remove(_ path: String) throws { try FileManager.default.removeItem(at: home.appendingPathComponent(path)) }

    func set(_ name: String, _ value: String) throws {
        try value.write(to: home.appendingPathComponent(name), atomically: true, encoding: .utf8)
    }

    func text(_ name: String) -> String {
        (try? String(contentsOf: home.appendingPathComponent(name), encoding: .utf8)) ?? ""
    }

    /// The commands so far, without the status checks.
    var calls: [String] {
        text("calls").split(separator: "\n").map(String.init).filter { $0 != "status --json" }
    }

    func exists(_ path: String) -> Bool {
        FileManager.default.fileExists(atPath: home.appendingPathComponent(path).path)
    }

    /// What `havend install` of `version` leaves behind.
    func install(program: String, version: String) throws {
        let folder = installation.agent.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let plist = ["ProgramArguments": [program, "serve"]]
        try PropertyListSerialization.data(fromPropertyList: plist, format: .xml, options: 0)
            .write(to: installation.agent)
        try set("running", version)
    }

    private static let script = #"""
        #!/bin/sh
        echo "$*" >> "$HOME/calls"
        fail() { echo "haven: $1" >&2; exit 1; }
        [ -f "$HOME/fail-$1" ] && fail "$(cat "$HOME/fail-$1")"
        agent="$HOME/Library/LaunchAgents/ai.slyy.havend.plist"
        case "$1" in
        install)
            mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Application Support/Slyy Haven" "$HOME/Library/Logs/Slyy Haven"
            echo '<plist version="1.0"><dict><key>ProgramArguments</key><array><string>'"$0"'</string></array></dict></plist>' > "$agent"
            cp "$HOME/version" "$HOME/running" ;;
        uninstall) rm -f "$agent" "$HOME/running" ;;
        status)
            [ -f "$HOME/busy" ] && exec sleep 20
            [ -f "$HOME/running" ] || fail "not running"
            printf '{"version":"%s","link":{"state":"%s"},"grants":{"apps":[],"pending":[]}}' "$(cat "$HOME/running")" "$(cat "$HOME/link")" ;;
        pair) cat > "$HOME/code"; printf connected > "$HOME/link" ;;
        unpair) printf unpaired > "$HOME/link" ;;
        sleep) exec sleep 20 ;;
        crash) kill -SEGV $$ ;;
        esac
        """#
}
