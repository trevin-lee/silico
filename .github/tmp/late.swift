// A throwaway: whether AppKit asks a delegate whose class gains applicationShouldTerminate: only
// once the app has launched with it, as winit's does, and whether setting the delegate again
// changes that.
import AppKit

setvbuf(stdout, nil, _IOLBF, 0)
let mode = CommandLine.arguments[1]

final class Delegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        let asked: @convention(block) (AnyObject, AnyObject) -> UInt = { _, _ in
            print("RESULT AppKit, \(mode): asked")
            return 0
        }
        if mode != "never added" {
            let added = class_addMethod(
                Delegate.self, NSSelectorFromString("applicationShouldTerminate:"),
                imp_implementationWithBlock(asked), "Q@:@")
            print("added: \(added)")
        }
        if mode == "added late, the delegate set again" {
            NSApp.delegate = nil
            NSApp.delegate = self
        }
        DispatchQueue.main.async {
            NSApp.terminate(nil)
            print("RESULT AppKit, \(mode): went on")
            exit(0)
        }
    }
    func applicationWillTerminate(_ notification: Notification) {
        print("RESULT AppKit, \(mode): ended")
    }
}

let delegate = Delegate()
NSApplication.shared.setActivationPolicy(.regular)
NSApplication.shared.delegate = delegate
DispatchQueue.main.asyncAfter(deadline: .now() + 30) {
    print("RESULT AppKit, \(mode): never quit")
    exit(2)
}
NSApplication.shared.run()
