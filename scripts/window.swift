// One step in the window of Slyy Haven, the way VoiceOver sees and uses it.
// "see" wants a text that contains <text>, "click" a button that begins with it.
// usage: window see|click|paste|press <text>
import ApplicationServices
import AppKit

struct Element {
    let ax: AXUIElement

    func value(_ attribute: String) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(ax, attribute as CFString, &value) == .success ? value : nil
    }

    var role: String { value(kAXRoleAttribute) as? String ?? "" }
    var isEnabled: Bool { value(kAXEnabledAttribute) as? Bool ?? true }
    var children: [Element] { (value(kAXChildrenAttribute) as? [AXUIElement] ?? []).map(Element.init) }
    var all: [Element] { [self] + children.flatMap(\.all) }

    /// SwiftUI puts a text in one of these, depending on the view and the macOS version.
    var texts: [String] {
        [kAXValueAttribute, kAXTitleAttribute, kAXDescriptionAttribute].compactMap { value($0) as? String }
    }

    func set(_ attribute: String) -> Bool {
        AXUIElementSetAttributeValue(ax, attribute as CFString, kCFBooleanTrue) == .success
    }
}

func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
        event?.flags = flags
        event?.post(tap: .cghidEventTap)
        usleep(50_000)
    }
}

func window() -> Element? {
    guard let app = NSRunningApplication.runningApplications(withBundleIdentifier: "ai.slyy.haven").first
    else { return nil }
    let element = Element(ax: AXUIElementCreateApplication(app.processIdentifier))
    _ = element.set(kAXFrontmostAttribute)
    return (element.value(kAXWindowsAttribute) as? [AXUIElement])?.first.map(Element.init)
}

func act(_ verb: String, _ wanted: String) -> Bool {
    guard let elements = window()?.all else { return false }
    switch verb {
    case "see":
        return elements.contains { $0.texts.contains { $0.contains(wanted) } }
    case "click":
        let button = elements.first {
            $0.role == kAXButtonRole && $0.isEnabled && $0.texts.contains { $0.hasPrefix(wanted) }
        }
        return button.map { AXUIElementPerformAction($0.ax, kAXPressAction as CFString) == .success } ?? false
    case "paste":
        let field = elements.first { [kAXTextFieldRole, kAXTextAreaRole].contains($0.role) }
        guard let field, field.set(kAXFocusedAttribute) else { return false }
        key(0, .maskCommand) // Command-A
        key(9, .maskCommand) // Command-V
        return true
    case "press":
        key(36) // Return
        return true
    default:
        fatalError("unknown step \(verb)")
    }
}

guard AXIsProcessTrusted(), CommandLine.arguments.count == 3 else {
    print("needs the Accessibility permission, a step and a text")
    exit(2)
}
for _ in 0..<60 {
    if act(CommandLine.arguments[1], CommandLine.arguments[2]) { exit(0) }
    usleep(500_000)
}
print("not found: \(CommandLine.arguments[2]). The window has:")
for element in window()?.all ?? [] {
    print(" ", element.role, element.isEnabled ? "" : "(disabled)", element.texts)
}
exit(1)
