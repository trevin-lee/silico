"""A throwaway: has silico-surface's quits say, on stderr, what the app's delegate is and whether
it responds to applicationShouldTerminate:, before the method is added and after, and each time
it's called. For the diagnosis alone: it reads the delegate with `unsafe` calls #800 hasn't."""
path = "crates/silico-surface/src/quit.rs"
text = open(path, encoding="utf-8").read()


def put(old, new):
    global text
    assert text.count(old) == 1, (text.count(old), old)
    text = text.replace(old, new)


put("        let added = unsafe {\n", '        told("before the method is added");\n        let added = unsafe {\n')
put("        if !added.as_bool() {\n", '        told("after it is added");\n        if !added.as_bool() {\n')
put(
    '    tracing::debug!(now, "macOS asked the app to quit");\n',
    '    eprintln!("RESULT record: applicationShouldTerminate: called, answered {now}");\n    told("as it is called");\n',
)
put(
    "#[cfg(test)]\nmod tests {\n",
    """fn told(when: &str) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    // SAFETY: a throwaway's reads of the app's delegate, on the main thread.
    let delegate: *mut AnyObject = unsafe { objc2::msg_send![&*app, delegate] };
    // SAFETY: AppKit's own, null or alive while the app is.
    let Some(delegate) = (unsafe { delegate.as_ref() }) else {
        eprintln!("RESULT record, {when}: the app has no delegate");
        return;
    };
    // SAFETY: NSObject's, of a selector.
    let responds: bool = unsafe {
        objc2::msg_send![delegate, respondsToSelector: sel!(applicationShouldTerminate:)]
    };
    let class = delegate.class().name().to_string_lossy().into_owned();
    eprintln!("RESULT record, {when}: the delegate, a {class}, respondsToSelector: {responds}");
}

#[cfg(test)]
mod tests {
""",
)
open(path, "w", encoding="utf-8").write(text)
