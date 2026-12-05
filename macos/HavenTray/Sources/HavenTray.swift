import AppKit

/// Entry point. `--self-test` runs the CLI plumbing headless (CI smoke test):
/// `havend status`, `havend grants list`, parse, and print the consent text the
/// tray would show. Exit 0 when the daemon answers and the output parses.
@main
@MainActor
enum HavenTrayMain {
    static func main() {
        if CommandLine.arguments.dropFirst().first == "--self-test" {
            exit(selfTest())
        }
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        app.run()
        _ = delegate
    }

    static func selfTest() -> Int32 {
        guard let exe = HavenCLI.executableURL else {
            print("self-test: havend not found")
            return 1
        }
        print("havend: \(exe.path)")
        let st = HavenCLI.runSync(["status"], timeout: 5)
        print("status: exit \(st.status)")
        guard st.ok else {
            print("self-test: daemon not running: \(st.message)")
            return 2
        }
        let gl = HavenCLI.runSync(["grants", "list"], timeout: 5)
        guard gl.ok, let s = GrantsSnapshot.parse(gl.stdout) else {
            print("self-test: grants list failed: \(gl.message)")
            return 1
        }
        print("apps: \(s.apps.count) pending: \(s.pending.count)")
        for r in s.pending {
            print("pending \(r.id): \(Consent.title(r))")
            print(Consent.info(r))
        }
        for a in s.apps {
            print("app \(a.app): \(Consent.grantSummary(a))")
        }
        return 0
    }
}
