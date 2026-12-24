// The app quit as a person quits it on macOS, which nothing on Linux can stand in for: the app
// itself, run and driven from outside, its window read through the accessibility tree. With
// nothing unsaved a quit ends it. With an edit unsaved it asks first: cancelled, the app goes
// on; agreed to, the edit is saved and the app ends. Run by .github/workflows/app-macos.yml on
// GitHub's runner alone: it opens windows, takes the focus, and types.
//
//     swiftc -o quit crates/silico-app/tests/quit.swift && ./quit target/debug/silico-app FOLDER

import AppKit
import ApplicationServices

/// How long any one wait may take: each takes a second or two.
let patience: TimeInterval = 60
let part = """
    {
      "silico": 1,
      "units": {"length": "mm", "resolution": "1nm"},
      "naming": 11,
      "features": [
        {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10},
        {"id": "a91cw0de", "type": "cylinder", "v": 1, "name": "Pin", "position": [60, 10, 0], "radius": 2.5, "height": 12}
      ]
    }

    """
let question = "Save changes before quitting?"

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    let got = AXUIElementCopyAttributeValue(element, name as CFString, &value)
    return got == .success ? value : nil
}

/// `element` and everything under it, in order.
func all(_ element: AXUIElement) -> [AXUIElement] {
    let children = (attribute(element, "AXChildren") as? [AXUIElement]) ?? []
    return [element] + children.flatMap(all)
}

/// What `element` is called, or says.
func said(_ element: AXUIElement) -> [String] {
    return ["AXTitle", "AXDescription", "AXValue"].compactMap {
        attribute(element, $0) as? String
    }
}

/// The app, running, a part open in it.
final class App {
    let run = Process()
    let folder: URL
    let file: URL
    var pid: pid_t { return run.processIdentifier }
    var element: AXUIElement { return AXUIElementCreateApplication(pid) }

    /// Started with the part in its list of recent documents, and opened from there. Its four
    /// workers are stand-ins that end at once: nothing is built, and an edit needs none.
    init(_ executable: String, _ name: String, in folder: String) throws {
        self.folder = URL(fileURLWithPath: folder).appendingPathComponent(name)
        file = self.folder.appendingPathComponent("part.silico")
        let data = self.folder.appendingPathComponent("Library/Application Support/Silico")
        try FileManager.default.createDirectory(at: data, withIntermediateDirectories: true)
        try part.write(to: file, atomically: true, encoding: .utf8)
        try "silico recent-documents 1\n\(file.path)\n".write(
            to: data.appendingPathComponent("recent-documents"), atomically: true, encoding: .utf8)
        run.executableURL = URL(fileURLWithPath: executable)
        var environment = ProcessInfo.processInfo.environment
        environment["HOME"] = self.folder.path
        for worker in ["KERNEL", "SKETCH", "STEP", "RENDER"] {
            environment["SILICO_\(worker)_WORKER"] = "/usr/bin/false"
        }
        run.environment = environment
        try run.run()
        until("the start page lists the part") { find("part.silico") != nil }
        front()
        click("part.silico")
        until("the part is open") { find("Pin") != nil }
    }

    /// Gives up: `why`, what the window says, and a picture of the screen.
    func fail(_ why: String) -> Never {
        print("FAILED: \(why). The window says: \(texts())")
        let shot = Process()
        shot.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        shot.arguments = ["-x", folder.appendingPathComponent("failed.png").path]
        try? shot.run()
        shot.waitUntilExit()
        run.terminate()
        exit(1)
    }

    func until(_ what: String, _ done: () -> Bool) {
        let started = Date()
        while !done() {
            if Date().timeIntervalSince(started) > patience { fail("waited till \(what)") }
            usleep(200_000)
        }
    }

    func elements() -> [AXUIElement] {
        return ((attribute(element, "AXWindows") as? [AXUIElement]) ?? []).flatMap(all)
    }

    func texts() -> [String] { return elements().flatMap(said) }

    /// The last element called, or saying, `words`: the timeline's after the browser's.
    func find(_ words: String) -> AXUIElement? {
        return elements().last { said($0).contains { $0.contains(words) } }
    }

    func front() {
        NSRunningApplication(processIdentifier: pid)?.activate(options: [
            .activateIgnoringOtherApps
        ])
        until("the app is in front") {
            NSWorkspace.shared.frontmostApplication?.processIdentifier == pid
        }
    }

    /// `words` clicked with the pointer.
    func click(_ words: String) {
        guard let found = find(words), let position = attribute(found, "AXPosition"),
            let extent = attribute(found, "AXSize")
        else { fail("nothing says \(words) to click") }
        var (at, size) = (CGPoint.zero, CGSize.zero)
        AXValueGetValue(position as! AXValue, .cgPoint, &at)
        AXValueGetValue(extent as! AXValue, .cgSize, &size)
        at.x += size.width / 2
        at.y += size.height / 2
        for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
            CGEvent(
                mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: .left
            )?.post(tap: .cghidEventTap)
            usleep(100_000)
        }
    }

    /// The key `code` pressed, with Command if `command`.
    func key(_ code: CGKeyCode, command: Bool = false) {
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
            event?.flags = command ? .maskCommand : []
            event?.post(tap: .cghidEventTap)
            usleep(100_000)
        }
    }

    /// The button `words` pressed.
    func press(_ words: String) {
        guard let found = find(words) else { fail("no \(words) to press") }
        AXUIElementPerformAction(found, "AXPress" as CFString)
    }

    /// The pin deleted, which nothing saves.
    func edit() {
        click("Pin")
        key(51)
        until("the edit is unsaved") { find("Unsaved") != nil && find("Pin") == nil }
    }

    /// Asked, and still running, its file as it was.
    func asks(_ quit: String) {
        until("\(quit) asks about the edit") {
            !run.isRunning || find(question) != nil
        }
        if !run.isRunning { fail("\(quit) ended the app with nothing asked, its edit lost") }
        if try! String(contentsOf: file, encoding: .utf8) != part { fail("\(quit) wrote the file") }
    }

    /// Ended by itself, as an app that's quit does.
    func ends(_ quit: String) {
        until("\(quit) ends the app") { !run.isRunning }
        if run.terminationReason != .exit || run.terminationStatus != 0 {
            fail("\(quit) ended the app with \(run.terminationStatus)")
        }
    }

    var minimized: Bool {
        get {
            return elements().contains { attribute($0, "AXMinimized") as? Bool == true }
        }
        set {
            for window in (attribute(element, "AXWindows") as? [AXUIElement]) ?? [] {
                AXUIElementSetAttributeValue(window, "AXMinimized" as CFString, newValue as CFBoolean)
            }
        }
    }
}

/// A quit, as a person or macOS asks for it: of the app in front, or (`outside`) from
/// elsewhere, of one hidden too.
struct Quit {
    let name: String
    var outside = false
    let ask: (App) -> Void
}

func code(_ four: String) -> FourCharCode {
    return four.utf8.reduce(0) { $0 << 8 | FourCharCode($1) }
}

let quits = [
    // No quit of macOS's: what each of them is to do.
    Quit(name: "the window's close button") { app in
        for window in (attribute(app.element, "AXWindows") as? [AXUIElement]) ?? [] {
            if let button = attribute(window, "AXCloseButton") {
                AXUIElementPerformAction(button as! AXUIElement, "AXPress" as CFString)
            }
        }
    },
    Quit(name: "Command+Q") { app in
        app.front()
        app.key(12, command: true)
    },
    Quit(name: "the menu's Quit") { app in
        let bar = attribute(app.element, "AXMenuBar").map { all($0 as! AXUIElement) } ?? []
        guard let item = bar.first(where: { said($0).contains("Quit Silico") }) else {
            app.fail("the menu bar has no Quit Silico: \(bar.flatMap(said))")
        }
        AXUIElementPerformAction(item, "AXPress" as CFString)
    },
    // The Apple event the Dock's Quit sends.
    Quit(name: "the Dock's Quit", outside: true) { app in
        NSRunningApplication(processIdentifier: app.pid)?.terminate()
    },
    // And a logout's, which says why.
    Quit(name: "a logout", outside: true) { app in
        let event = NSAppleEventDescriptor(
            eventClass: code("aevt"), eventID: code("quit"),
            targetDescriptor: NSAppleEventDescriptor(processIdentifier: app.pid),
            returnID: AEReturnID(kAutoGenerateReturnID),
            transactionID: AETransactionID(kAnyTransactionID))
        event.setAttribute(NSAppleEventDescriptor(enumCode: code("rlgo")), forKeyword: code("why?"))
        do {
            _ = try event.sendEvent(options: .noReply, timeout: 5)
        } catch {
            app.fail("the logout's event wasn't sent: \(error)")
        }
    },
]

let (executable, folder) = (CommandLine.arguments[1], CommandLine.arguments[2])
if !AXIsProcessTrusted() {
    print("FAILED: this process may not read other apps' windows")
    exit(1)
}
for quit in quits {
    let unedited = try App(executable, "\(quit.name), nothing unsaved", in: folder)
    quit.ask(unedited)
    unedited.ends(quit.name)

    let app = try App(executable, "\(quit.name), an edit unsaved", in: folder)
    app.edit()
    quit.ask(app)
    app.asks(quit.name)
    // Esc is Cancel: the app goes on, its edit still unsaved.
    app.front()
    app.key(53)
    app.until("the question is gone") { app.find(question) == nil }
    sleep(1)
    if !app.run.isRunning || app.find("Unsaved") == nil {
        app.fail("\(quit.name) cancelled ended the app, or dropped the edit")
    }
    // Asked again of a hidden app, which shows itself to ask.
    if quit.outside, let running = NSRunningApplication(processIdentifier: app.pid) {
        running.hide()
        app.until("the app is hidden") { running.isHidden }
        quit.ask(app)
        app.until("\(quit.name), hidden, shows the app") { !app.run.isRunning || !running.isHidden }
        app.asks("\(quit.name), hidden,")
        app.front()
        app.key(53)
        app.until("the question is gone") { app.find(question) == nil }
    }
    // Asked again of a window in the Dock, which comes back to ask.
    app.minimized = true
    app.until("the window is in the Dock") { app.minimized }
    quit.ask(app)
    app.asks("\(quit.name), minimized,")
    app.until("the window is back from the Dock") { !app.minimized }
    app.press("Save all")
    app.ends("\(quit.name), agreed to,")
    let saved = try String(contentsOf: app.file, encoding: .utf8)
    if saved.contains("Pin") || !saved.contains("Block") {
        app.fail("\(quit.name) agreed to didn't save the edit: \(saved)")
    }
    print("ok: \(quit.name)")
}
