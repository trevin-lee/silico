// The app quit as a person quits it on macOS, which nothing on Linux can stand in for: the app
// itself, run and driven from outside, its window read through the accessibility tree. With
// nothing unsaved a quit ends it. With an edit unsaved it asks first: cancelled, the app goes
// on; agreed to, the edit is saved and the app ends. Run by .github/workflows/app-quits-macos.yml
// on GitHub's runner alone: it opens windows, takes the focus, and types.
//
//     swiftc -o quit crates/silico-app/tests/quit.swift
//     ./quit target/debug/silico-app FOLDER [QUIT...]
//     ./quit --names
//
// Each quit named in `quits` below, or those named QUIT alone; or their names, one a line.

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
/// The keys pressed, by their codes on the keyboard.
let (q, backspace, esc): (CGKeyCode, CGKeyCode, CGKeyCode) = (12, 51, 53)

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
        front()
        until("the start page lists the part") { named("part.silico") != nil }
        click("part.silico")
        until("the part is open") { named("Pin") != nil }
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
            // AppKit tells this process of others only as its run loop turns.
            RunLoop.main.run(until: Date())
            usleep(200_000)
        }
    }

    var windows: [AXUIElement] { return (attribute(element, "AXWindows") as? [AXUIElement]) ?? [] }

    func elements() -> [AXUIElement] { return windows.flatMap(all) }

    func texts() -> [String] { return elements().flatMap(said) }

    /// Whether the window says `words`, alone or among others.
    func says(_ words: String) -> Bool { return texts().contains { $0.contains(words) } }

    /// The last element called `words`, no more.
    func named(_ words: String) -> AXUIElement? {
        return elements().last { said($0).contains(words) }
    }

    /// Whether the app is in front of the others, or hidden, as it says now.
    var isFront: Bool { return attribute(element, "AXFrontmost") as? Bool == true }
    var isHidden: Bool { return attribute(element, "AXHidden") as? Bool == true }

    func front() {
        until("the app is in front") {
            NSRunningApplication(processIdentifier: pid)?.activate(options: [
                .activateIgnoringOtherApps
            ])
            return isFront
        }
        sleep(1)
    }

    /// `words` clicked with the pointer.
    func click(_ words: String) {
        guard let found = named(words), let position = attribute(found, "AXPosition"),
            let extent = attribute(found, "AXSize")
        else { fail("nothing is called \(words) to click") }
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
        guard let found = named(words) else { fail("no \(words) to press") }
        AXUIElementPerformAction(found, "AXPress" as CFString)
    }

    /// The pin deleted, which nothing saves.
    func edit() {
        click("Pin")
        // A frame drawn with it selected, as Delete is of what was selected before its frame.
        sleep(1)
        key(backspace)
        // The status bar still says "Deleted Pin".
        until("the edit is unsaved") { says("Unsaved") && named("Pin") == nil }
    }

    /// Asked, and still running, its file as it was.
    func asks(_ quit: String) {
        until("\(quit) asks about the edit") {
            !run.isRunning || says(question)
        }
        if !run.isRunning { fail("\(quit) ended the app with nothing asked, its edit lost") }
        if try! String(contentsOf: file, encoding: .utf8) != part { fail("\(quit) wrote the file") }
    }

    /// Esc is Cancel: the app goes on, its edit still unsaved.
    func cancel(_ quit: String) {
        front()
        key(esc)
        // The status bar's "Unsaved · 1 edit", so a window that can't be read isn't one with no
        // question.
        until("the question is gone") { says("Unsaved ·") && !says(question) }
        sleep(1)
        if !run.isRunning || !says("Unsaved ·") {
            fail("\(quit) cancelled ended the app, or dropped the edit")
        }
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
            for window in windows {
                AXUIElementSetAttributeValue(window, "AXMinimized" as CFString, newValue as CFTypeRef)
            }
        }
    }
}

/// A quit, as a person or macOS asks for it.
struct Quit {
    let name: String
    /// It needs the window on screen, so it isn't asked of one in the Dock.
    var needsWindow = false
    /// It comes from outside the app, so it's asked of one hidden or behind another app too.
    var outside = false
    let ask: (App) -> Void
}

func code(_ four: String) -> FourCharCode {
    return four.utf8.reduce(0) { $0 << 8 | FourCharCode($1) }
}

let quits = [
    // No quit of macOS's: what each of them is to do.
    Quit(name: "the window's close button", needsWindow: true) { app in
        for window in app.windows {
            if let button = attribute(window, "AXCloseButton") {
                AXUIElementPerformAction(button as! AXUIElement, "AXPress" as CFString)
            }
        }
    },
    Quit(name: "Command+Q") { app in
        app.front()
        app.key(q, command: true)
    },
    Quit(name: "the menu's Quit") { app in
        let bar = attribute(app.element, "AXMenuBar").map { all($0 as! AXUIElement) } ?? []
        // winit's, by the process's name.
        guard let item = bar.first(where: { said($0).contains { $0.hasPrefix("Quit ") } }) else {
            app.fail("the menu bar has no Quit: \(bar.flatMap(said))")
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

// Each line as it's printed, so a run that's cut short has said how far it got.
setvbuf(stdout, nil, _IOLBF, 0)
if CommandLine.arguments.dropFirst() == ["--names"] {
    quits.forEach { print($0.name) }
    exit(0)
}
let (executable, folder) = (CommandLine.arguments[1], CommandLine.arguments[2])
let chosen = CommandLine.arguments.dropFirst(3)
if let unknown = chosen.first(where: { name in !quits.contains { $0.name == name } }) {
    print("FAILED: no quit is named \(unknown): \(quits.map(\.name))")
    exit(1)
}
if !AXIsProcessTrusted() {
    print("FAILED: this process may not read other apps' windows")
    exit(1)
}
for quit in quits where chosen.isEmpty || chosen.contains(quit.name) {
    let unedited = try App(executable, "\(quit.name), nothing unsaved", in: folder)
    quit.ask(unedited)
    unedited.ends(quit.name)

    let app = try App(executable, "\(quit.name), an edit unsaved", in: folder)
    app.edit()
    quit.ask(app)
    app.asks(quit.name)
    app.cancel(quit.name)
    if quit.needsWindow {
        // Asked again, to be agreed to.
        quit.ask(app)
        app.asks("\(quit.name), again,")
    } else {
        // Asked again of a window in the Dock, which comes back to ask. A second, for winit to
        // be told it's there.
        app.minimized = true
        app.until("the window is in the Dock") { app.minimized }
        sleep(1)
        quit.ask(app)
        app.asks("\(quit.name), minimized,")
        app.until("\(quit.name), minimized, brings the window back") {
            !app.windows.isEmpty && !app.minimized
        }
    }
    if quit.outside {
        app.cancel("\(quit.name), minimized,")
        // Of a hidden app, which shows itself to ask.
        app.until("the app is hidden") {
            NSRunningApplication(processIdentifier: app.pid)?.hide()
            return app.isHidden
        }
        sleep(1)
        quit.ask(app)
        app.asks("\(quit.name), hidden,")
        app.until("\(quit.name), hidden, shows the app") { !app.isHidden }
        app.cancel("\(quit.name), hidden,")
        // And of one behind another, which comes in front to ask.
        app.until("another app is in front") {
            if let finder = NSRunningApplication.runningApplications(
                withBundleIdentifier: "com.apple.finder"
            ).first {
                finder.activate(options: [.activateIgnoringOtherApps])
                AXUIElementSetAttributeValue(
                    AXUIElementCreateApplication(finder.processIdentifier),
                    "AXFrontmost" as CFString, kCFBooleanTrue)
            }
            return !app.isFront
        }
        sleep(1)
        quit.ask(app)
        app.asks("\(quit.name), behind another app,")
        app.until("\(quit.name), behind another app, brings the app in front") { app.isFront }
    }
    app.press("Save all")
    app.ends("\(quit.name), agreed to,")
    let saved = try String(contentsOf: app.file, encoding: .utf8)
    if saved.contains("Pin") || !saved.contains("Block") {
        app.fail("\(quit.name) agreed to didn't save the edit: \(saved)")
    }
    print("ok: \(quit.name)")
}
