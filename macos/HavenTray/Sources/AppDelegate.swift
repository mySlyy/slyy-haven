import AppKit
import ServiceManagement

/// Menu-bar controller. All state lives on the main actor; every `havend`
/// call runs on a background queue (HavenCLI.run) and reports back here.
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private static let pollInterval: TimeInterval = 3
    private static let agentOffKey = "BackgroundServiceTurnedOff"

    private var statusItem: NSStatusItem?
    private let menu = NSMenu()
    private var timer: Timer?
    /// Contents/Library/LaunchAgents/ai.slyy.havend.plist
    private let agent = SMAppService.agent(plistName: "ai.slyy.havend.plist")

    /// nil until the first `havend status` returned.
    private var running: Bool?
    private var snapshot = GrantsSnapshot()
    private var polling = false
    /// Requests the user has already been asked about (by id).
    private var prompted = Set<String>()
    private var consentQueue: [PendingRequest] = []
    private var alertOpen = false
    private var lastError: String?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        statusItem = item
        menu.delegate = self
        menu.autoenablesItems = false
        item.menu = menu
        updateIcon()
        registerAgentIfWanted()
        poll()
        let t = Timer(timeInterval: Self.pollInterval, target: self,
                      selector: #selector(pollTimer(_:)), userInfo: nil, repeats: true)
        t.tolerance = 1
        RunLoop.main.add(t, forMode: .default)
        timer = t
    }

    // MARK: Polling

    @objc private func pollTimer(_ t: Timer) { poll() }

    /// One `havend status` plus, when it runs, one `havend grants list`.
    /// Skipped while the previous round is still out, so at most one
    /// child process runs at a time.
    private func poll() {
        guard !polling else { return }
        polling = true
        HavenCLI.run(["status"], timeout: 5) { [weak self] st in
            guard let self else { return }
            guard st.ok else {
                self.polling = false
                self.apply(running: false, snapshot: GrantsSnapshot(), error: st.message)
                return
            }
            HavenCLI.run(["grants", "list"], timeout: 5) { [weak self] gl in
                guard let self else { return }
                self.polling = false
                if gl.ok, let s = GrantsSnapshot.parse(gl.stdout) {
                    self.apply(running: true, snapshot: s, error: nil)
                } else {
                    self.apply(running: true, snapshot: self.snapshot, error: gl.message)
                }
            }
        }
    }

    private func apply(running: Bool, snapshot: GrantsSnapshot, error: String?) {
        self.running = running
        self.snapshot = snapshot
        self.lastError = error
        let live = Set(snapshot.pending.map(\.id))
        prompted.formIntersection(live)
        consentQueue.removeAll { !live.contains($0.id) }
        for r in snapshot.pending where !prompted.contains(r.id) {
            prompted.insert(r.id)
            consentQueue.append(r)
        }
        updateIcon()
        showNextConsent()
    }

    private func updateIcon() {
        guard let button = statusItem?.button else { return }
        let symbol = running == false ? "shield.slash" : "shield.lefthalf.filled"
        let image = NSImage(systemSymbolName: symbol, accessibilityDescription: L("Slyy Haven"))
        image?.isTemplate = true
        button.image = image
        let n = snapshot.pending.count
        button.title = n > 0 ? " \(n)" : ""
        button.imagePosition = .imageLeading
        button.toolTip = running == false ? L("Haven is not running") : L("Slyy Haven")
    }

    // MARK: Consent

    private func showNextConsent() {
        guard !alertOpen, !consentQueue.isEmpty else { return }
        let r = consentQueue.removeFirst()
        guard snapshot.pending.contains(where: { $0.id == r.id }) else {
            showNextConsent()
            return
        }
        alertOpen = true
        let alert = NSAlert()
        alert.alertStyle = .informational
        alert.messageText = Consent.title(r)
        alert.informativeText = Consent.info(r)
        let allow = alert.addButton(withTitle: L("Allow"))
        let deny = alert.addButton(withTitle: L("Don't Allow"))
        // Return must not grant access by accident; Esc denies.
        allow.keyEquivalent = ""
        deny.keyEquivalent = "\u{1b}"
        NSApp.activate(ignoringOtherApps: true)
        let answer = alert.runModal()
        alertOpen = false
        decide(r, allow: answer == .alertFirstButtonReturn)
    }

    private func decide(_ r: PendingRequest, allow: Bool) {
        HavenCLI.run(["grants", allow ? "approve" : "deny", r.id]) { [weak self] res in
            guard let self else { return }
            if !res.ok {
                self.showInfo(L("Could not record your decision"), res.message)
            }
            self.poll()
            self.showNextConsent()
        }
    }

    @objc private func reviewRequest(_ sender: NSMenuItem) {
        guard let id = sender.representedObject as? String,
              let r = snapshot.pending.first(where: { $0.id == id }) else { return }
        consentQueue.removeAll { $0.id == id }
        consentQueue.insert(r, at: 0)
        showNextConsent()
    }

    // MARK: Grants

    @objc private func revoke(_ sender: NSMenuItem) {
        guard let key = sender.representedObject as? String,
              let a = snapshot.apps.first(where: { $0.app == key }) else { return }
        let alert = NSAlert()
        alert.messageText = String(format: L("Revoke access for %@?"), a.name)
        alert.informativeText = String(format: L("App: %@\n\nThe app has to ask again before it can use Slyy."), a.app)
        alert.addButton(withTitle: L("Revoke"))
        alert.addButton(withTitle: L("Cancel"))
        NSApp.activate(ignoringOtherApps: true)
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        HavenCLI.run(["grants", "revoke", key]) { [weak self] res in
            guard let self else { return }
            if !res.ok { self.showInfo(L("Could not revoke access"), res.message) }
            self.poll()
        }
    }

    // MARK: Doctor

    @objc private func doctor(_ sender: NSMenuItem) {
        HavenCLI.run(["doctor"], timeout: 30) { [weak self] res in
            guard let self else { return }
            var text = res.stdout.trimmingCharacters(in: .whitespacesAndNewlines)
            let err = res.stderr.trimmingCharacters(in: .whitespacesAndNewlines)
            if !err.isEmpty { text += (text.isEmpty ? "" : "\n") + err }
            self.showInfo(L("Haven Doctor"), text, monospaced: true)
        }
    }

    private func showInfo(_ title: String, _ text: String, monospaced: Bool = false) {
        let alert = NSAlert()
        alert.messageText = title
        if monospaced {
            let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 460, height: 180))
            scroll.hasVerticalScroller = true
            scroll.borderType = .bezelBorder
            let tv = NSTextView(frame: scroll.contentView.bounds)
            tv.isEditable = false
            tv.isSelectable = true
            tv.autoresizingMask = [.width]
            tv.font = NSFont.monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
            tv.string = text
            scroll.documentView = tv
            alert.accessoryView = scroll
        } else {
            alert.informativeText = text
        }
        alert.addButton(withTitle: L("OK"))
        NSApp.activate(ignoringOtherApps: true)
        alert.runModal()
    }

    // MARK: Background service (launchd agent) and login item

    private func registerAgentIfWanted() {
        guard agent.status == .notRegistered,
              !UserDefaults.standard.bool(forKey: Self.agentOffKey) else { return }
        do {
            try agent.register()
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func agentStatusText() -> String {
        switch agent.status {
        case .enabled: return L("Background service: on")
        case .requiresApproval: return L("Background service: needs approval")
        case .notRegistered: return L("Background service: off")
        case .notFound: return L("Background service: not found")
        @unknown default: return L("Background service: unknown")
        }
    }

    @objc private func turnAgentOn(_ sender: NSMenuItem) {
        UserDefaults.standard.set(false, forKey: Self.agentOffKey)
        do {
            try agent.register()
        } catch {
            if agent.status != .requiresApproval {
                showInfo(L("Could not start the background service"), error.localizedDescription)
            }
        }
        if agent.status == .requiresApproval {
            SMAppService.openSystemSettingsLoginItems()
        }
        poll()
    }

    @objc private func turnAgentOff(_ sender: NSMenuItem) {
        UserDefaults.standard.set(true, forKey: Self.agentOffKey)
        do {
            try agent.unregister()
        } catch {
            showInfo(L("Could not stop the background service"), error.localizedDescription)
        }
        poll()
    }

    @objc private func openLoginItems(_ sender: NSMenuItem) {
        SMAppService.openSystemSettingsLoginItems()
    }

    @objc private func toggleStartAtLogin(_ sender: NSMenuItem) {
        let app = SMAppService.mainApp
        do {
            if app.status == .enabled {
                try app.unregister()
            } else {
                try app.register()
            }
        } catch {
            showInfo(L("Could not change Start at Login"), error.localizedDescription)
        }
    }

    // MARK: Menu

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()

        let state: String
        switch running {
        case .some(true): state = L("Haven is running")
        case .some(false): state = L("Haven is not running")
        case .none: state = L("Checking Haven…")
        }
        menu.addItem(disabled(state))
        if running == false, let e = lastError, !e.isEmpty {
            menu.addItem(disabled(truncate(e), indent: 1))
        }

        if !snapshot.pending.isEmpty {
            menu.addItem(.separator())
            menu.addItem(disabled(L("Requests")))
            for r in snapshot.pending {
                let it = NSMenuItem(title: Consent.title(r), action: #selector(reviewRequest(_:)), keyEquivalent: "")
                it.target = self
                it.representedObject = r.id
                it.toolTip = r.app
                it.indentationLevel = 1
                menu.addItem(it)
            }
        }

        let granted = snapshot.apps.filter(\.hasAccess)
        if running == true {
            menu.addItem(.separator())
            menu.addItem(disabled(granted.isEmpty ? L("No apps have access") : L("Apps with access")))
            for a in granted {
                let it = NSMenuItem(title: a.name, action: nil, keyEquivalent: "")
                it.indentationLevel = 1
                let sub = NSMenu()
                sub.autoenablesItems = false
                sub.addItem(disabled(a.app))
                sub.addItem(disabled(Consent.grantSummary(a)))
                sub.addItem(.separator())
                let rv = NSMenuItem(title: L("Revoke…"), action: #selector(revoke(_:)), keyEquivalent: "")
                rv.target = self
                rv.representedObject = a.app
                sub.addItem(rv)
                it.submenu = sub
                menu.addItem(it)
            }
        }

        menu.addItem(.separator())
        let svc = NSMenuItem(title: agentStatusText(), action: nil, keyEquivalent: "")
        let svcMenu = NSMenu()
        svcMenu.autoenablesItems = false
        switch agent.status {
        case .enabled:
            svcMenu.addItem(action(L("Turn Off Background Service"), #selector(turnAgentOff(_:))))
        case .requiresApproval:
            svcMenu.addItem(action(L("Open Login Items Settings…"), #selector(openLoginItems(_:))))
            svcMenu.addItem(action(L("Turn Off Background Service"), #selector(turnAgentOff(_:))))
        default:
            svcMenu.addItem(action(L("Turn On Background Service"), #selector(turnAgentOn(_:))))
        }
        svc.submenu = svcMenu
        menu.addItem(svc)

        let login = action(L("Start at Login"), #selector(toggleStartAtLogin(_:)))
        login.state = SMAppService.mainApp.status == .enabled ? .on : .off
        menu.addItem(login)
        menu.addItem(action(L("Doctor…"), #selector(doctor(_:))))

        menu.addItem(.separator())
        menu.addItem(NSMenuItem(title: L("Quit Slyy Haven"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
    }

    private func disabled(_ title: String, indent: Int = 0) -> NSMenuItem {
        let it = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        it.isEnabled = false
        it.indentationLevel = indent
        return it
    }

    private func action(_ title: String, _ sel: Selector) -> NSMenuItem {
        let it = NSMenuItem(title: title, action: sel, keyEquivalent: "")
        it.target = self
        return it
    }

    private func truncate(_ s: String, max: Int = 80) -> String {
        let line = s.split(separator: "\n").first.map(String.init) ?? s
        return line.count > max ? String(line.prefix(max - 1)) + "…" : line
    }
}
