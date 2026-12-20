import AppKit
import ApplicationServices

// No AXValue fallback: never request a document, clipboard or screen contents.
private func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value
}

private func focusedEditor() -> AXUIElement? {
    let system = AXUIElementCreateSystemWide()
    AXUIElementSetMessagingTimeout(system, 0.2)
    guard let object = attribute(system, kAXFocusedUIElementAttribute),
          CFGetTypeID(object) == AXUIElementGetTypeID() else { return nil }
    let field = object as! AXUIElement
    AXUIElementSetMessagingTimeout(field, 0.2)
    guard let role = attribute(field, kAXRoleAttribute) as? String,
          role == kAXTextAreaRole || role == kAXTextFieldRole,
          (attribute(field, kAXSubroleAttribute) as? String) != kAXSecureTextFieldSubrole,
          (attribute(field, "AXProtectedContent") as? Bool) != true else { return nil }
    return field
}

private func selection(_ field: AXUIElement) -> CFRange? {
    guard let value = attribute(field, kAXSelectedTextRangeAttribute),
          CFGetTypeID(value) == AXValueGetTypeID() else { return nil }
    var range = CFRange()
    guard AXValueGetValue(value as! AXValue, .cfRange, &range), range.location >= 0 else { return nil }
    return range
}

private func slice(_ field: AXUIElement, _ start: Int, _ length: Int) -> String? {
    var range = CFRange(location: start, length: length)
    var value: CFTypeRef?
    guard let arg = AXValueCreate(.cfRange, &range),
          AXUIElementCopyParameterizedAttributeValue(field,
            kAXStringForRangeParameterizedAttribute as CFString, arg, &value) == .success else { return nil }
    return value as? String
}

public typealias StillLearning = @convention(c) (UInt64) -> Bool

// Called on a dedicated Rust thread. All ranges here are UTF-16 offsets.
@_cdecl("rechka_observe_edit")
public func observeEdit(_ input: UnsafePointer<CChar>, _ session: UInt64,
                        _ active: StillLearning) -> UnsafeMutablePointer<CChar>? {
    guard AXIsProcessTrusted(), active(session), let field = focusedEditor(),
          let cursor = selection(field), cursor.length == 0,
          let total = attribute(field, kAXNumberOfCharactersAttribute) as? Int else { return nil }
    let text = String(cString: input)
    let size = text.utf16.count
    let start = cursor.location - size
    guard start >= 0, total >= cursor.location, slice(field, start, size) == text else { return nil }
    let deadline = ProcessInfo.processInfo.systemUptime + 30
    var last = ""
    var stable = 0
    while ProcessInfo.processInfo.systemUptime < deadline && active(session) {
        Thread.sleep(forTimeInterval: 0.4)
        guard active(session), let current = focusedEditor(), CFEqual(current, field),
              let range = selection(field),
              let count = attribute(field, kAXNumberOfCharactersAttribute) as? Int else { return nil }
        let length = size + (count - total)
        guard length > 0, abs(length - size) <= 32, range.location >= start,
              range.location + range.length <= start + length else { return nil }
        guard range.length == 0 else { stable = 0; continue }
        guard let changed = slice(field, start, length) else { return nil }
        if changed != text && changed == last {
            stable += 1
            if stable >= 3 { return strdup(changed) }
        } else {
            last = changed
            stable = 0
        }
    }
    return nil
}

// An explicit click is required. Never take focus or capture Enter while typing.
private final class Suggestion: NSObject {
    let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 380, height: 110),
                        styleMask: [.nonactivatingPanel, .titled, .fullSizeContentView],
                        backing: .buffered, defer: false)
    var answer: Bool?
    @objc func add() { answer = true }
    @objc func skip() { answer = false }

    init(_ pair: String, russian: Bool) {
        super.init()
        panel.isReleasedWhenClosed = false
        panel.titleVisibility = .hidden
        panel.titlebarAppearsTransparent = true
        panel.level = .floating
        panel.hidesOnDeactivate = false
        let title = NSTextField(labelWithString: russian ? "Речка · Добавить замену в словарь?" : "Rechka · Save this correction?")
        let label = NSTextField(labelWithString: pair)
        label.font = .boldSystemFont(ofSize: 15)
        label.lineBreakMode = .byTruncatingMiddle
        title.frame = NSRect(x: 16, y: 78, width: 348, height: 19)
        label.frame = NSRect(x: 16, y: 50, width: 348, height: 23)
        let skip = NSButton(title: russian ? "Пропустить" : "Skip", target: self, action: #selector(self.skip))
        let add = NSButton(title: russian ? "Добавить" : "Add", target: self, action: #selector(self.add))
        skip.frame = NSRect(x: 125, y: 10, width: 125, height: 32)
        add.frame = NSRect(x: 250, y: 10, width: 115, height: 32)
        for view in [title, label, skip, add] as [NSView] { panel.contentView?.addSubview(view) }
        guard let frame = NSScreen.main?.visibleFrame else { return }
        panel.setFrameTopLeftPoint(NSPoint(x: frame.maxX - 396, y: frame.maxY - 16))
        panel.orderFrontRegardless()
    }
}

@_cdecl("rechka_confirm_edit")
public func confirmEdit(_ pair: UnsafePointer<CChar>, _ russian: Bool, _ session: UInt64,
                        _ active: StillLearning) -> Bool {
    let suggestion = DispatchQueue.main.sync { Suggestion(String(cString: pair), russian: russian) }
    defer { DispatchQueue.main.sync { suggestion.panel.orderOut(nil) } }
    for _ in 0..<150 {
        if !active(session) { break }
        if let answer = DispatchQueue.main.sync(execute: { suggestion.answer }) { return answer }
        Thread.sleep(forTimeInterval: 0.1)
    }
    return false
}
