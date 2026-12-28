# The GPUI port

Silico's app moves from egui to GPUI (Trevin's decision, 2026-12-20). GPUI is decided; this
document says how. Phase 0, the spike (`crates/silico-app-gpui`, with `crates/silico-surface`),
proves the choice: a window with the viewport drawing a body's display meshes from the command
API through silico-render, picking by name, the timeline read from `timeline`, and a test
driving it headless on Linux. It isn't the port. The port then moves the egui app over pane by
pane (section 8), and the egui app keeps shipping until the GPUI app reaches parity, when it's
removed.

Every invariant of ARCHITECTURE.md holds. The app is one client of the command API (invariant
3), the UI thread never waits (invariant 4), no C++ runs in the app process (invariant 1), there
are no `unwrap`, `expect`, or `panic!` on input paths, work is instrumented with `tracing`, and
the visuals follow the approved prototype (docs/design/m5-ui/) and Fusion while behaviour follows
SolidWorks. Only ARCHITECTURE.md's commitment to egui changes (section 11).

## 1. The source: gpui-essentials on Zed's gpui 0.3.0

- **GPUI** is Zed's own, from crates.io: `gpui =0.3.0` (zed-industries/gpui, tag v0.3.0), with
  its platform crate `gpui_platform =0.3.0` and the `font-kit` feature, without which macOS
  draws no text, and, for Linux's text system in tests, `gpui_renderer_wgpu =0.3.0`. Every GPUI
  crate is taken at exactly one version and moved in one commit, or Cargo links a second GPUI.
  There's no `package =` alias: GPUI's macros write `::gpui::` paths.
- **Components** come from gpui-essentials (Trevin's, Apache-2.0,
  https://github.com/trevin-lee/gpui-essentials): `gpui-core`, its theme, `Root`, and its
  controls, taken by git at one commit (`rev = "6dcbd3ef…"`, its #502, which moved it to
  gpui 0.3.0), never a branch. gpui-essentials pins `gpui =0.3.0` itself, so the app and its
  components link one GPUI.
- **Why** (Trevin, 2026-12-20): gpui-essentials is his, maintained for apps like this one, with
  components written to its pin; and since Zed publishes GPUI on crates.io, the pin is Zed's own
  release, with its native views (section 3), not a third party's snapshot. (The spike began on
  gpui-pre 0.3.12, a weekly snapshot, and moved when gpui-essentials did.)
- **Changes to gpui-essentials** are never pushed from Silico's work: a change Silico needs is
  written up and sent to Trevin (section 9 lists the ones known).
- **Where it's admitted:** `deny.toml` admits the gpui-essentials repository as the one git
  source (`[sources] allow-git`), bans `gpui` outside the GPUI app, silico-surface, and GPUI's
  own crates, and adds `silico-app-gpui`, `silico-surface`, and `gpui_renderer_wgpu` to `wgpu`'s
  wrappers. One advisory comes in with it, ttf-parser unmaintained, not vulnerable
  (RUSTSEC-2026-0192, through GPUI and its text crates), ignored by name with its reason, as
  eframe's were.
- **Two wgpus on Linux.** GPUI's Linux renderer is on wgpu 31 (`gpui_renderer_wgpu`), the
  viewport's `re_renderer` on wgpu 30: Cargo links both, which is the independence section 3
  wants, at the cost of building wgpu twice there. On macOS GPUI draws with Metal and only wgpu
  30 is built.
- **No C++ comes in.** GPUI's macOS platform calls the system's frameworks through `objc2`;
  `deny.toml`'s bans on `cxx`, `cxx-build`, and `link-cplusplus` cover the GPUI app as every
  other crate.

### The toolchain: Rust 1.100

GPUI tracks the latest stable Rust, and gpui-essentials pins 1.100.0 and declares
`rust-version = "1.100"` (gpui-pre's macOS crate, where the spike began, already needed 1.100's
`Option::map_or_default`), so Silico moves to Rust 1.100.0 (`rust-toolchain.toml`, the
workspace's `rust-version`). What the move brought:

- **Clippy 1.100's new lints**, fixed where they fire (`as_chunks` for a constant
  `chunks_exact`, `fill`, `first_mut`, `to_owned` for a `format!` of a literal, an import its
  glob sibling covers).
- **Cargo 1.100's build-dir layout.** Test binaries now go to
  `target/<profile>/build/<package>/<hash>/out/`, not `target/<profile>/deps/`, and so does the
  libm shim's object `third_party/occt/build.sh` builds. The worker lookup takes the build's
  directory from either (`silico_core::worker::profile_dir`), and `build.sh` finds the shim's
  object wherever it is. (Cargo has a temporary opt-out, `__CARGO_TEMPORARY_BUILD_DIR_NEW_LAYOUT_OPT_OUT`;
  it isn't used.)
- **A new OCCT build.** The toolchain is part of the OCCT build's cache key (`rustc -V`, for
  the shim), so each machine builds OCCT once more.
- **Every determinism reference is rerun** on both checked platforms (ARCHITECTURE.md,
  invariant 5): the stress test's, the sketch solver's, the oracle cases', the golden models',
  and the expressions'. Any byte that changes stops the move (section 12 has the runs).

## 2. The shape of the app

```
┌─ silico-app-gpui (one process) ───────────────────────────────────────────┐
│ GPUI window (Metal on macOS, its own renderer)                            │
│   Shell (root view) ─ documents ─ browser, viewport, properties, timeline │
│     │                    │ input element over the view (GPUI's events)   │
│     │                    │ NativeView: NSView + CAMetalLayer (beneath)    │
│     │                    ▲                                                │
│     │          ┌─────────┴─────────── viewport device (wgpu 30, its own) ─┐│
│     │          │ silico-render frame → the layer's drawable (wgpu surface)││
│     │          │ ; picking read back                                      ││
│     │          └──────────────────────────────────────────────────────────┘│
│     └► command API (Sessions) ── off the UI thread ── workers              │
└───────────────────────────────────────────────────────────────────────────┘
```

- **The shell** is the window's root view (`silico_app_gpui::Shell`), inside gpui-core's
  `Root`. It holds the open documents (`documents`), the panes' states, and the commands
  running (`Running`), and takes each answer with `try_take`, never waiting.
- **Waking.** The core's waker (`Sessions::on_change`, called off the UI thread with no lock
  held) sends on an unbounded channel; a task on GPUI's foreground (`cx.spawn`) takes each
  message, has the shell take what's come (`Shell::tend`), and notifies it to render. The taking
  isn't the render's alone, since a window that's hidden or minimized isn't rendered: a save there
  is still followed by its close, a question brings the window forward, and a quit closes it. A
  timer has it look at each idle interval too (`silico_ui::wake::IDLE_FRAME`), whose `status`
  starts the next comparison with the file on disk. The viewport's device,
  started on a thread of its own, wakes it the same way. The viewport draws a frame only when
  something it shows has changed (the model's meshes, the shown sketches, the camera, the
  selection or the hover, the pane's size or scale), a pick is asked, or a picking is awaited
  (re_renderer maps a frame's readback only as the next frame begins, so an answer comes back
  only once a later frame is drawn). It asks for the next frame
  (`Window::request_animation_frame`) only while it has work no waker will tell it of: a change
  waiting behind a submission still on the GPU, a drawable that wasn't free, the renderer
  backing off after a failed frame, faces still being uploaded, or a picking awaited (matched
  to the frame that asked, and let go after eight frames with nothing on the GPU). A mesh read
  the core refused is asked again after a delay, 250 ms doubling to 8 s, by a timer that wakes
  the shell; a new revision asks at once. An idle window draws nothing, which the spike's test
  checks.
- **The window opens a tick later.** `App::open_window` is a task in gpui 0.3.0; `main` awaits
  it on GPUI's foreground and quits, saying why, if it fails.
- **Fonts.** Inter Medium and JetBrains Mono, from `silico-font`, added to GPUI's text system
  at start (`silico_app_gpui::fonts`).

## 3. The viewport: two devices, and a native view

Trevin approved two devices (option D, 2026-12-20): GPUI keeps its own renderer, and the
viewport draws on a wgpu device of its own. How the viewport's frames reach the window changed
with gpui 0.3.0 (the coordinator's ruling, 2026-12-20): GPUI shows a platform view of the
viewport's beneath its content, and the viewport draws straight into it. No frame is copied,
converted, or handed to GPUI.

### Why two devices

The first plan was one wgpu device shared by GPUI and the viewport. It can't be done without a
fork: on macOS GPUI's window draws with its Metal renderer (`gpui_platform_apple`'s
`MetalRenderer`), not wgpu, and on Linux its wgpu context (`gpui_renderer_wgpu`, on wgpu 31) is
its own. Two devices cost a little more memory and buy (Trevin, 2026-12-20):

- **Isolation.** A viewport whose device is lost (a GPU reset, a driver fault) leaves the window
  running: its pane says so (`Fault::Lost`), the view is hidden, and every other pane goes on.
  The spike's test destroys the viewport's device and checks it; on the Mac, Ctrl+Alt+Shift+L
  does the same in the spike's window (section 12).
- **Independent pacing.** The viewport draws only when it has something new (section 2), at
  its own pace, and a slow frame (a large model's first upload) never holds a frame of the
  window's: while its last submission is unfinished it skips drawing and tries at the next
  frame, and the rest of the window paints as ever.
- **Independent upgrades.** silico-render's `re_renderer` and its wgpu (30.0.1) move when
  Silico moves them, never when GPUI's renderer does (GPUI's Linux renderer is already on wgpu
  31).

The hand-off cost two devices had under the first route (a conversion pass to NV12 and two
shared IOSurface frames each frame) is gone with the native view: the viewport's device draws
into its own drawable, and Core Animation composites it with GPUI's layer.

Picking stays on the viewport's device (`Renderer::take_picking`), resolved to names at once from
the mesh read that drew the frame, so a test picks on lavapipe with no frame shown anywhere.

### The view (macOS)

`silico-surface` (the FFI crate, section 5) makes `MetalView`: an `NSView` hosting a
`CAMetalLayer` (the layer set, then `wantsLayer`, so the layer is the view's own and AppKit keeps
it at the view's bounds). The layer is opaque, its contents kept at the top left
(`kCAGravityTopLeft`), never stretched, and its `contentsScale` set by the viewport.

- **Shown by GPUI.** `MetalView::attach` hands the view to `gpui::NativeView::new` (unsafe: the
  view must be live and in no other hierarchy, which `MetalView` keeps by attaching once). GPUI
  then owns its frame, whether it's hidden, and its order among the window's views; nothing of
  Silico's sets them. The handle is an element: the viewport's pane paints it first, so everything
  painted after it (the input element, the ViewCube, the triad, the view label, the nav bar, the
  menus, the fault) covers it. GPUI punches the view's rectangle out of its own layer, which is
  then not opaque.
- **Drawn by the viewport.** `MetalView::surface` makes a wgpu surface on the layer
  (`SurfaceTargetUnsafe::CoreAnimationLayer`; wgpu's Metal surface retains the layer). The
  viewport configures it at the pane's size in pixels (`Bgra8UnormSrgb`, sRGB, opaque, FIFO, a
  latency of two), re-configures it when the size changes, and each frame takes the next
  drawable, composites silico-render's frame into it, submits, and presents. GPUI sets neither
  the layer's `drawableSize` nor its `contentsScale`; the viewport sets both, from the pane's
  bounds and the window's scale (or `SILICO_VIEWPORT_SCALE`, for the 1x screenshots on a Retina
  screen), so a frame never stretches or blurs.
- **Full colour.** The frame is the renderer's own pixels in the layer's BGRA, with no YUV step:
  the 4:2:0 question the first route raised (a 1-pixel coloured edge losing colour) doesn't
  arise.

### Input: an element over the view

GPUI sends the mouse over a native view to the view, unless an element painted after it blocks
the mouse. The viewport takes the mouse itself: a transparent element covering the pane, painted
after the view, with `occlude()`. So every press, move, and scroll over the viewport reaches the
shell through GPUI's own events, as on Linux and in the tests, and the view never takes the mouse
or keyboard focus (a plain `NSView` doesn't accept first responder), so no key goes to it.

- **Click** (a primary press released within 3 points): its pixel picked at the next frame,
  the element selected.
- **Hover**: a move with no button held asks the next frame that has no click to pick under the
  pointer; what it finds is pre-selected (a face tinted white at 0.28, an edge outlined white,
  the egui app's look). Leaving the pane, or a new read of the model, clears it.
- **Orbit**: Shift and the middle button (Fusion's), or a drag on the ViewCube. **Pan**: the
  middle button. **Zoom**: the wheel or a trackpad's scroll, toward the pointer. Each is a primary
  drag too while the nav bar's tool for it is chosen, Zoom's about the view's centre, nearer as it
  goes up. All are the egui app's arithmetic, which both apps read from
  `silico_ui::navigate`, and a camera that makes no frame at the pane's size is refused, the
  view staying as it was. A zoom in stops at the least view the bodies allow, the point under
  the pointer kept. A drag is followed across the whole window (`Window::on_mouse_event` from
  the viewport's paint) and ends wherever it's released.
- **The nav bar's tool** is each document's own, as each tab of the egui app has its own: chosen
  by its button in place of any other, and let go by the button again or by Escape. A menu or a
  question that's open takes Escape first: the key is bound for any context, so GPUI gives it to
  the shell before a menu's or a dialog's own, and the shell closes the menu itself, wherever the
  keyboard is (Tab takes it out of an open menu, whose own Escape isn't found from outside it), and
  passes the key on for a question, or where there's no menu to close and no tool to let go
  (`Shell::escape`). Let go in the middle of a drag, the rest of that drag moves nothing and its
  release is no click. A question ends a drag that's held, as the egui app's do.
- **The views** (step 3): Fit, Home, the named views, and Look At, each worked out and eased to
  over the prototype's 200 ms by the state both apps share (`silico_ui::view_camera`), on GPUI's
  clock (`BackgroundExecutor::now`), the window asked for each frame till it's there and for none
  after. A press on the pane ends one where it was last drawn, so the press is on what's seen; the
  wheel and a drag go on from where it had reached. Where GPUI is told to reduce motion
  (`App::reduce_motion`) a view is there at once; GPUI 0.3.0 doesn't read the system's setting, so
  nothing tells it yet (section 9). A middle double-click that isn't dragged fits, as Fusion's and
  SolidWorks' do.
- **Overlays** (`silico_app_gpui::overlays`): the ViewCube, top right, with Home view and its
  menu's ▾ at its left; the triad and the view label, bottom left; the nav bar, at the foot (Orbit,
  Pan, and Zoom; Fit and Look At, as their keys do them; and Display settings); and the menus, a
  right click's (Fit, Home view, Clear selection), the ViewCube's (Home view, the named views, and
  the projection), and Display settings', over its button (the visual style, the one the renderer
  draws, and the projection). The egui app's bar ends with a Grid button, and its Display settings
  with the ground grid's switch, which its tooltip names too: this app draws no grid yet, so all
  three come with the grid (step 3's last part) rather than do nothing till then. Each occludes
  the view, so a press, a move, or the wheel on one is its own and never picks, hovers, orbits, or
  zooms; but for the triad and the label, which leave the mouse to the view. The cube and the triad
  are painted after the viewport, by the camera it has just drawn, so they're never a frame behind
  the model; the squares a click on the cube takes, and the label, are laid out before that, so a
  view that moved asks for a frame more. A part of the cube that has the keyboard and turns out of
  sight leaves it to the cube, so Tab goes on from there; whatever else goes with the keyboard
  leaves it to the nearest thing round it (`actions::install`). None of them is drawn with no
  document shown, when none could do anything (the start page comes there at step 9). The menus are
  gpui-core's `PopupMenu` in its `Popover`, in the app's colours, moved in by the arrow keys and
  closed by Escape, each key in them read from the keymap. They open as the right button is pressed,
  as gpui-core's own and macOS's do, where the egui app's open as it's let go: a right drag, which
  moves nothing in either app, opens one here, so `a_right_drag_is_no_click_…` moves with that half
  of it changed; a right press while another button drags is nothing in both. What the egui app's
  have and these don't yet: icons, keys drawn as caps, and, in the canvas's (step 3's last part),
  Select Other, Create Sketch, Clear selection's Esc, it off with nothing selected, and an
  element's own menu.
- **Keys** stay GPUI's: the view never has focus. F6 fits, Home is the named view, Ctrl+1 to
  Ctrl+7 (Cmd on macOS) the front, back, left, right, top, bottom, and isometric, and Ctrl+8 Look
  At, the egui app's keys, each an action the View menu lists too; none does anything while the
  person is asked something, or with no document. Were a later native view to take keys, its
  must-win shortcuts would use `NativeView::reserve_action`.

### Resizing

GPUI moves and sizes the view through AppKit, which lags its own content by a frame or two on a
resize: for that time part of the pane can be uncovered (the example's "catching up" strip). The
viewport hides it two ways. The window's colour behind native views is the viewport's background
(`NativeView::set_background`), and the layer keeps its last drawable at the top left, at its
size, until the next is drawn, so the strip is the background's colour, never a stretched or
blurred frame, and picks stay aligned with what's shown. The viewport's present isn't synchronized
with GPUI's (`presentsWithTransaction` stays off; turning it on would make wgpu wait on the UI
thread for each frame to be scheduled). Section 12 has what the Mac showed.

### Device loss

A lost device (its callback, `Device::set_device_lost_callback`) is kept as a fault. The viewport
stops drawing, the shell stops painting the view's element, so GPUI hides the view, and the pane
shows the fault over its background; the timeline, the status line, and every command go on. A
surface that's outdated or lost is configured again at the next frame; a drawable that can't be
had in time is drawn at a later paint.

### What could fail, and the fallback

- **Waiting on the UI thread.** wgpu's Metal surface disables `nextDrawable`'s timeout
  (`allowsNextDrawableTimeout = NO`), so taking a drawable waits for one to be free. With three
  drawables (a latency of two) and at most one frame on the GPU (the viewport doesn't draw while
  its last submission is unfinished), one is free at each paint, so the wait is nil in practice;
  if a profile ever shows one, the viewport's drawing moves to a thread of its own (the device
  and surface are `Send`), the UI thread only telling it what to draw.
- **The fallback**, if native views couldn't carry input or overlays: `Window::paint_surface`,
  which in gpui 0.3.0 still takes NV12 full range alone (`gpui_platform_apple`'s
  `metal_renderer.rs` 1216): a YUV 4:2:0 conversion pass and IOSurface frames, as the spike first
  did (its NV12 pass and IOSurface frames are in PR #756's first commits, kept on the
  repository as `refs/pull/756/head` whatever is squash-merged), or a patch of about
  40 lines to `gpui_platform_apple` adding a BGRA branch, carried as `[patch.crates-io]` (Trevin's
  call). It isn't needed: the native view carries both (section 12).

### Linux

No viewport is shown on Linux for now: `NativeView::new` fails off macOS, and the shell doesn't
make one there. The viewport draws and picks all the same (its device is its own, into a texture
nothing shows), which is what the headless tests use, and its input element is there too. Linux
is a later platform (ARCHITECTURE.md, *Platforms*); its route is a native view on Linux in GPUI
(an X11 or Wayland subsurface the viewport draws into), taken only if Zed builds it; Silico keeps
no fork.

## 4. The panes

- **The viewport** (`silico_app_gpui::viewport`). It reads `meshes` for its named view at the
  pane's pixel size, uploads each body's mesh once, draws the shown sketches' lines (from
  `sketch`, their lines and circles placed by their planes, in their state's colour), and on a
  click or a hover asks the next frame to pick a 7×7 square about the pixel; the answer (an edge
  in the square before the face under the centre, as the egui app's click) is the element's name
  from the read that drew the frame, the selection drawn back as a tinted face or an outlined
  edge, the hover as a lighter one. A stale answer (a body replaced since) asks again. A document's
  first read places its camera at the pane's named view of the bodies it read, fitted to the pane
  as it is when the answer comes: the read's own camera is of the pane as it was when it was asked,
  which a window resized meanwhile, or its side panes laid out at their kept widths, no longer is
  (the egui app takes the read's). No read after it moves it: from then on it's the person's
  (section 3), kept with whatever is under way of it while another document is shown. A model with
  nothing for a named view to fit (an empty part) opens in the isometric view of a 100 mm cube about
  the origin, with nothing said, as the egui app shows it. Both were otherwise till step 3's views:
  a view never moved followed each read, and an empty part said that it had nothing to fit. Till a
  document's first read the pane is drawn with the camera of the one shown before, and nothing
  turns it; a view asked for then is given once the read has placed it. A lost
  device, a refused frame, or a read's error is said over the pane.
  *Not yet*: the egui app reads the meshes again for the view it's zoomed to, so a curve stays
  smooth close up; this one reads for its named view alone. Nor does it read the published model,
  as the app is to (docs/design/m4.1-command-api.md, *Reading the current or the published
  model*): the meshes, the shown sketches, and the timeline are still read of the current one, as
  the spike read them, so they wait for its rebuild. They move to the published model before the
  first edits are ported (step 4).
- **Look At** (`silico_app_gpui::look_at`) reads the selected face's entry (`elements` of the
  published model, through `silico_ui::element`) as it's selected, so the turn waits for nothing,
  a rebuild included, and a file since refused leaves the faces shown measured; it turns square to
  the face from its outward normal. With no flat face selected, or one not measured yet, it says so
  in the egui app's words, in the status bar till toasts come (step 9), and till another thing is
  selected, the face is measured, the model is read again, another view asked for, or another
  document shown.
- **The timeline** (`silico_app_gpui::timeline`): `timeline`'s features in order along the bar
  at the window's foot, each a list item labelled with its name, its type, and its health (the
  egui app's words), coloured by its health, asked again when the session's revision moves
  past the one it was last asked for (so a read refused isn't asked again at every wake).
- **The status line** says what's selected, by name.
- **The window's layout** (`silico_app_gpui::window`, step 2). Fusion's: a bar along the top,
  then the browser, the canvas, and the properties side by side over the timeline, then the
  status bar. The side panes are dragged by their borders and the browser collapses to a strip,
  at the egui app's widths and kept in its file (`silico_ui::pane_widths`), read off the UI
  thread; what the person has changed wins over a file read late. The browser and the
  properties are empty till steps 5 and 6. The top bar holds the File commands and the open
  documents till the app bar comes (step 9); a switch between workspaces, once Trevin approves
  one beside Design, goes in it before the documents.
- **The documents** (`silico_app_gpui::documents`, step 2, with nothing of GPUI's in it). New,
  Open, Save, Save As, Revert, and Close, each a session of the core's, its commands taken in
  turn and never waited for; what's asked before edits are dropped or a file replaced, in the
  egui app's words (`silico_ui::words`); and a quit, which saves or drops what each document holds
  before the window closes, waits for nothing else (a document opening, or one with no edits
  closing), and stops if one
  stays open. The shell opens the platform's own file dialogs for it (`prompt_for_paths`,
  `prompt_for_new_path`; GPUI's take no filter by extension, so a file that's no document is
  picked and refused by the core). Each document keeps its view while another is shown.
  On macOS a Save As asks about a file that's there even where the dialog may have: GPUI cuts a
  third dotted part off the name the dialog gave back (`part.silico.s` is `part.silico`), so the
  dialog may have asked about another. A document closing has the shell's reads of it cancelled,
  so its close waits on no rebuild they wait for.
- **The missing workers** (`silico_app_gpui::missing`): each said in a window of its own, as
  the egui app does, and the process ends with exit 2.

## 5. The crates

- **`silico-surface`** (new, an FFI crate: its `unsafe` is AppKit's and QuartzCore's calls,
  `NativeView::new`, and wgpu's surface on a layer). The viewport's view on macOS (`MetalView`),
  empty elsewhere. It has no other job and stays small.
- **`silico-app-gpui`** (new): the GPUI app. Phase 0's spike, then the port's home; renamed
  `silico-app` when the egui app is removed.
- **`silico-ui`** (new, the port's first step): the egui app's logic that isn't egui's, moved
  out so both apps share it while the port runs. The theme's values as plain sRGB, the shortcut
  registry, the words, the timeline's steps, selection's rules, the sketch overlay's geometry
  as data (`sketch::lines`, `sketch::draw`'s shapes before they become egui's), box selection's
  arithmetic, and the dialogs' states. Much of `silico-app` is already written so (one function
  turns data into egui's shapes); what isn't is moved as each pane is ported. Step 1 moved
  the parts nothing of egui's touches. The theme's values the GPUI app draws with, each an
  `[u8; 4]` the egui app's `theme` turns into egui's colour or re-exports and the GPUI app's
  into GPUI's: Rerun's greys; the surfaces, text, selection, and state colours; the sketch
  states' colours (the under-defined one is Z's blue, so the axes came too); and the
  viewport's, the canvas's gradient among them. The words (`words.rs`, with a feature's type
  and health), which both apps say. And the timeline's steps (`step_of_each`), which the egui
  app reads and the GPUI app will once its timeline shows a rebuild running (step 4). Step 2
  moved the side panes' kept widths (`pane_widths`, over `app_data`, the files an app keeps in
  the app-data folder), what a document's path says (`files`), who to ask for a frame and how
  often to look when idle (`wake`), and the words of a save, of a refusal, and of what's asked
  before edits are dropped. The
  rest is woven through egui's types (the shortcut registry is egui's `Key`s and
  `Modifiers`, the sketch overlay's modules read `sketch::draw`'s egui shapes, selection's
  rules sit in `selection.rs` with its egui drawing), so each moves with its pane, its egui
  types replaced as it goes. Step 3's first part moved the camera arithmetic, in one place:
  `navigate` (orbit, pan, and zoom, from `silico-render`; the fits, named views, Look At, the
  projection's switch, and `screen_offset`, which turns the ViewCube and the triad, from the
  egui app) and `transition` (how a view eases to another). How a view moves comes from each app's
  own clock and motion setting (`transition::Motion`; the egui app's `motion_of`). Its second part
  moved what a viewport keeps of its view (`view_camera`: `ViewCamera`, the camera drawn, the view
  asked for, the transition under way, the least view, and the projection, given the boxes to fit
  and those drawn as arguments); the paged read of one element's entry (`element`), which the egui
  app's measures and both apps' Look At take; and what a shown sketch is fitted by, its geometry
  and its box (`sketch::geometry`, `sketch::bounds`), with the words of Fit, Home, and Look At. The
  six camera tests that need no egui (`adversarial_navigate.rs`) moved beside the arithmetic they
  test. Its third part moved what's drawn over the viewport: what a camera sees of the ViewCube,
  and which square of it gives which view (`view_cube`); the triad's axes and the view label's
  words (`triad`); their colours and sizes; and the icons (`icons`). Its fourth part moved the
  navigation bar: its tools, each its icon, its words, and its gesture (`navigation_bar`); what a
  drag does with each (`ViewCamera::dragged`); the bar's look, a bar button's, a key cap's, and a
  tooltip's (`theme`); and its words. Four sets of tests haven't moved:
  `sketch::geometry`'s are in the egui app's sketch tests, an element found by its alias in
  its `measures.rs`, the shared look's values against the prototype's in its `theme.rs`, and the
  nav bar's words in its `tests/app.rs`; all move before that app is removed (step 11).
- **`silico-render`**: both apps draw through its frame API. It holds no camera controls: the
  spike put them here (`navigate`: orbit, pan, and zoom), and step 3's first part moved them to
  `silico-ui` with the rest of the egui app's `navigate` and its view transitions, so the
  render worker holds only what it draws with, and a change to a view's arithmetic mutates and
  rebuilds none of it. `silico-render` never depends on `silico-ui`.

## 6. Tests

### The harness

GPUI's test platform (`TestAppContext`, `VisualTestContext`, with `gpui/test-support`):

- **A window drawn but shown nowhere.** Layout, prepaint, and paint run as a window's do (a
  dirty window is drawn at the end of each effect flush), so `canvas` callbacks run and the
  viewport draws its frames on its own device.
- **Text measured as a window's is.** On Linux the test platform's text system is replaced by
  cosmic-text (`gpui_renderer_wgpu::CosmicTextSystem::new_without_system_fonts`, through
  `TestAppContext::build_with_text_system`), the app's fonts added, so layout is real; the
  default measures nothing.
- **Input** through GPUI's own dispatch: `simulate_click`, `simulate_mouse_down`, `_move`,
  `_up`, `simulate_event` (a scroll), and `simulate_keystrokes`: the same events the viewport's
  input element takes over the native view on macOS.
- **The accessibility tree.** gpui 0.3.0's test windows build it once a screen reader is said
  to have connected (`VisualTestContext::simulate_accessibility_activation`), and
  `Window::debug_a11y_tree_json` gives the last frame's tree as JSON: each node's role, label,
  and children. The spike's test reads the timeline's items in order by their labels, the
  viewport's controls by role and label, and the status line's selection from it, as
  egui_kittest's tests read egui's tree. (gpui-pre 0.3.12's test windows built none; that gap is
  closed.)
- **Finding where things are drawn.** `debug_selector`s on the panes and items, read back with
  `debug_bounds` (recorded with `debug_assertions` and `test-support`) for where to click, and
  the shell's state read directly.
- **Real time.** The core's commands and the viewport's device work on threads of their own,
  so a test steps frames a few milliseconds apart until what it waits for is there, with a
  generous limit (`until`), after `executor().allow_parking()`. That's the egui tests'
  `step_until`.
- **The GPU.** The viewport's device is lavapipe in tests (`Adapter::Software`), re-executed
  with lavapipe's variables as the egui tests are (`on_lavapipe`).

The spike's test (`crates/silico-app-gpui/tests/spike.rs`) opens `tests/golden/plate-with-boss.silico`
(copied, read only) on the real kernel in the Top view, in a 1344 × 634 window, its canvas 800 × 540,
and checks:

- the timeline lists its seven features in order with their health, each drawn left to right,
  and the accessibility tree reads the same labels in the same order;
- the shown sketches' lines, each strip's points the file's placed on its plane, in the
  under-defined colour;
- the viewport idle once nothing is awaited: no frame asked for, and a repaint drawing none;
- a click where the boss's top projects selects
  `r0000001.revolve.Face(G s0000003.sketch.Edge.na000003)`, which the status line says (in the
  tree too), one on the plate's top at (−25, 10, 8) selects
  `p0000001.pad.Face(G s0000001.sketch.Face1)`, one at (−20, 15, 8) the back top edge
  `p0000001.pad.Edge(G s0000001.sketch.Edge.na000003)`, and one past the part clears it (each
  point by hand from the part's dimensions, each name by the naming rules), each change drawn;
- a picking whose answer never comes is let go, and the viewport rests, the selection as it
  was;
- the pointer resting on the boss's top hovers it, selecting nothing, and leaving the pane
  lets the hover go;
- with the plate's top selected, a primary drag past the click's slop, a click on Home, the
  scroll, the drags, and the nav bar's clicks each leave it selected;
- 200 points of scroll at the centre halve the view's height (2^(−200/200)) about the target,
  and 100 off the centre keep the point under the pointer under it; Shift and the middle button
  dragged 180 points turn the view's up from +y to +x (half a degree a point, a quarter turn
  about z); the middle button alone pans (40, 20) points' worth along the view's right and up;
  the nav bar's Orbit makes a primary drag orbit another quarter turn; the first view and
  Home's are both the plate's from the top by hand (to a millionth of a millimetre), and Home gives
  the same camera each time it's pressed;
- a right click opens the menu over the view, and its Clear selection clears the selection;
- the fillet removed through the core: the model read again, the moved camera kept, and the
  back edge still selected by its name though its number changed; the boss removed, its top's
  selection dropped;
- the viewport's device destroyed, the pane says it was lost, a click changes nothing, nothing
  more is read, and the timeline is still drawn and read;
- and the window's thread never waits on a command (`never_waits`).

`tests/shell.rs` drives the shell on the fake kernel the same way: a document that can't be
opened is the shell's problem in the core's words, the viewport draws at the scale it's given
(its frame three pixels a point at 3, where GPUI's test window is 2), and a refused mesh read is
asked again when its delay is up by the window's own timer, with no frame asked for by the test;
a body the model no longer has is let go by the device (`Renderer::holds`, a two-block document
with one block removed); each view of a block by its key, the View menu, and the right click's
menu, its camera worked by hand from the block's 40 × 20 × 10 mm and the canvas's 800 × 540; one
asked for by its key alone, drawn with no frame asked for by the test; one
eased to, on the test's clock, at 50, 100, and 200 ms, the window asking for each frame and then
resting, a press ending it and the wheel going on from it; Look At, square to a slanted normal the
fake kernel is told to give, and in words with no face selected, or one not measured yet (its read
held), the words gone with the answer in the frames the window asks for alone; the keys doing
nothing with no document or while the person is asked something; an empty part's view; the
ViewCube's faces, edges, and corners clicked where each is seen by hand, and pressed by Tab and
Enter, each view worked by hand, and the keyboard kept when the part that has it turns away; its
menu by the pointer and by the keys, the projection among
its items; with the block brought under the cube, its buttons, and its menu, nothing over it
hovered, picked, zoomed, or orbited but by a drag on the cube; the view label, which waits for a
transition to end; the navigation bar's buttons where the prototype's sizes put them by hand, their
tooltips' key caps, and their labels in order; a primary drag with each of its tools, its camera
by hand, one document's tool not another's; Escape, a menu's and a question's first and then the
tool's, in the middle of a drag too; Display settings' menu over its button, by the pointer and the
keys; and, with the block brought under the bar, nothing on it, its padding and its separator
among it, reaching the block; a block's
faces made one a frame when the upload budget is one face
(`Gpu::set_upload_budget`), the viewport asking for each frame till they're all made, as many
frames as the block has faces, with no frame asked for by the test; and a move that an element
over the viewport keeps (stopping its propagation) never turns the view, while a release there
ends the drag all the same, as a release anywhere does in SolidWorks and Fusion. And the shell's
own: the panes laid out as they were left, dragged, collapsed, squeezed, and kept; a document made,
edited, saved, opened, switched, and closed by the keys, the buttons, and the dialogs; each
question in its words, each of its buttons doing what it says, the window brought forward to ask
it; the window closed once it's answered; and a document closed while its rebuild is held on the
kernel.
`tests/overlays.rs` (Linux's alone) has GPUI's own renderer paint the ViewCube and the triad on
lavapipe, with no window, and reads the picture back: each face's fill and border, how far its
label's ink reaches on it as the font's outlines have it, the edges, the axis stubs, and the
triad's lines and letters, by hand from the prototype's numbers; and the shell itself, halfway from
one view to another, its cube and its triad turned as far, and with one of the navigation bar's
tools chosen and another hovered, the bar's colours the prototype's and its shadow a Gaussian's by
hand.
`tests/binary.rs` runs the executable alone, with no workers beside it: exit 2, naming each one
missing. On Linux it has no screen; on macOS it opens its window, so it runs only in the app's
macOS lane on GitHub's runners, behind the Metal window's opt-in (`SILICO_METAL_WINDOW=1`),
where the window closes itself (`SILICO_MISSING_CLOSES=1`) and the lane checks that it opened.
The viewport's rules that need no device are its unit tests, on a device that never starts: a
picking taken only from the frame that asked, and let go after eight paints with nothing on the
GPU, none counted while it's busy; the picking square and its centre; the tints' order; the
bodies a read drops; a read for a pane of no pixels; a document's first read placing its view,
fitted to the pane as it is when it answers, and no later one moving it, a view asked for before
it given after it, a part with nothing to fit, a view kept mid-transition while another document
is shown, a fit taking the shown sketches, and a zoom in stopped at the least the bodies and the
sketches drawn allow; and what a frame given to the device became
(`Viewport::after_draw`): one deferred while the GPU is busy keeps its click to ask at the next,
one drawn takes it and awaits its picking.

A headless window has no surface, so the window's view is tested on macOS's Metal, on GitHub's
macos-15 runner (its GPU Apple's paravirtual device), never on a developer's machine:
`tests/metal.rs`, a harness of its own (AppKit's windows are made on the main thread, which no
test harness runs a test on), listed and run only where `SILICO_METAL_WINDOW=1`. It opens the
shell in a real window on the fake kernel, Metal its adapter, and checks the block drawn into
the window's view, which is seen and is the one drawn into (`Shell::view_seen`), its surface
configured at the frame's size; the frame shown read back from the view's drawable
(`Gpu::capture_next_frame`, which makes the surface copyable only once a test asks), the block's
lit colour over a hundredth of the frame at least (the fake kernel meshes it as one triangle,
its edges through the frame's centre) and the background at its corner; a view made alone
neither seen nor drawn into till a surface is made on it, its layer's scale taken only when it's
finite and above 0 (`MetalView::set_scale`, `scale`); frames drawn as the model is read again
three times, the view neither made nor configured again; the surface configured again once it's
said outdated (`Viewport::surface_outdated`, standing in for the system's word) and at the new
size once the window is resized; and the device lost, said as `Destroyed` and the view hidden.
`.github/workflows/app-macos.yml` runs it on every change to the app, its view, or the renderer,
and then the mutants of the functions macOS alone runs, each against it: `Gpu`'s `show`,
`showing`, `reconfigure`, `shown_at`, `configured`, `configurations`, `surface_outdated`,
`capture_next_frame`, `captured`, `capture_copy`, `capture_map`, and `capture_read`;
`Viewport`'s `show_with`, `showing`, `surface_outdated`, and `capture_next_frame`; `Shell`'s
`native`, `shown_view`, and `view_seen`; and `MetalView`'s `attach`, `set_scale`, `scale`,
`surface`, `surfaced`, and `visible` (the workflow's `FUNCTIONS`), and the field deletions
cargo-mutants adds in their files. cargo-mutants mutates nothing inside a function named `new`
(runs 50842343885 and 50848713128 list no mutant of `MetalView::new` or `Viewport::new`), so
`MetalView::new` isn't among them, and `Viewport::new` keeps nothing there to test but what its
unit test covers: its device threads, only those running kept, and those that have ended joined
as another starts, by `reap`, which says each one's panic and is mutated and tested on its own;
that `new` logs what `reap` says is in no test. It fails on a miss in those functions that
`.github/mutants-triaged.txt` doesn't argue equivalent or unviable. Those Linux's mutants runs
can't catch, and this lane does, are in `.github/mutants-macos-only.txt`, each in one of those
functions (`tests/mutants-summary-test.sh` checks it against `FUNCTIONS`) and naming the Metal
test that catches it: Linux's verdict leaves them out, this one never does (both read their
lists through `.github/mutants-new.sh`, keyed by file, function, and description).

It runs in a process of its own on lavapipe, stopped and reported with what it had said (each
wait's progress) if it runs past 110 seconds, so a hang says where it hung.

### How the egui suites move

`crates/silico-app/tests` (about 71,000 lines with the unit tests in `src`) drive the egui app
through `egui_kittest`'s accessibility tree. Each moves with its pane (section 8), its
expectations kept and its driving rewritten:

| egui_kittest | GPUI |
|---|---|
| `Harness::builder().build_ui_state` | `TestAppContext::build_with_text_system`, `add_window_view` with the shell in `gpui_core::Root` |
| `get_by_label`, `query_by_role` | the tree's nodes by role and label (`debug_a11y_tree_json`), `debug_bounds(selector)` for where to press |
| `click()`, `hover()`, key events | `simulate_click`, `simulate_mouse_move`, `simulate_keystrokes` |
| `step`, `run_steps`, `step_until` | `until` (frames stepped a few ms apart) |
| `never_waits::marked()` (a wait on the UI thread fails the test) | the same marker, set on GPUI's foreground thread |
| `LavapipeRenderer` (egui's frame on lavapipe) | the viewport's own device on lavapipe; GPUI's frame by its headless renderer there (`tests/overlays.rs`) |
| snapshot of the accessibility tree | `debug_a11y_tree_json` |

The UI-neutral tests (the sketch tools, selection, box select, the arrows, the words) move with
`silico-ui` unchanged. `slice.rs`, M5.12's bracket built through the UI alone, moves last, when
every pane it drives is ported: its expectations (fingerprints, sketches, the 3MF and STEP checked
against FreeCAD) stay as they are.

## 7. gpui-core's gaps

gpui-core has `SplitView` and `Pane` (two or three panes in a row), `Collapsible`, `Accordion`,
`RovingFocus`, `Sidebar`, and the controls. Missing for Silico:

- **Docking.** No docking, tabs of panes, nested or vertical splits. Silico's layout is fixed
  (Fusion's: browser, viewport, properties in a row; the timeline under them), its side panes
  resized by dragging their borders. `SplitView` lays out a row alone, its last pane taking the
  rest, and hides a collapsed pane whole, so the split is Silico's own (`silico_app_gpui::split`:
  a row or a column, any pane filling, a fixed one, a strip in a collapsed one's place), its
  builders shaped as `SplitView`'s and `Pane`'s and nothing of Silico's in it. *Provisional*:
  Trevin may move it to gpui-essentials, which changes none of its callers.
  It leaves out what `SplitView` has and Silico doesn't use yet: a handle that takes the focus and
  is moved by the arrow keys, a double press that puts a pane back at its first size, and a
  pane's most (`max`). The keys come back before step 10, for a person without a mouse.
- **A tree view** for the browser. The nearest are `Collapsible`, `Accordion`, and
  `RovingFocus`. To be built in Silico the same way (step 5), on GPUI's `uniform_list` (virtual,
  for a long browser) with `RovingFocus` for the keys, and provisional too.
- **A tooltip with a key** and what the thing does: gpui-core's `Tooltip` is a line of text, so
  Silico's is its own (`overlays::Tip`). Its key's caps are too: gpui-core's `Kbd` centres its
  words and clips them to the cap, where the prototype's are a border lower and drawn over it.
- **A press that leaves the keyboard where it is**: `Press::focus_on_press` is of the primary
  button's alone, so the buttons that open a menu, or are pressed under one, stop every button's.
- **What a button opens.** GPUI 0.3.0 has no builder for a node's `has_popup`, so a button that
  opens a menu (Display settings, the ViewCube's ▾) says only whether it's open.
- **CSS's shadows.** `BoxShadow::blur_radius` is the deviation of GPUI's Gaussian, where CSS's is
  twice that, so the app halves the prototype's (`theme::shadow`).
- **Virtual lists** exist: `gpui-dnd`'s `virtual_list.rs`, `gpui-tables`, and GPUI's
  `uniform_list` and `list`.
- **Tabs of documents** (the app bar's tabs): `Tabs` exists in gpui-core for a tab strip; the
  documents behind it are the shell's.

## 8. The migration, pane by pane

Each step is one PR, through `/adversarial-review`, with its tests moved and passing; the egui
app keeps working throughout.

1. **`silico-ui`**: the shared logic moved out of `silico-app` (section 5), the egui app on it,
   no behaviour changed: the theme's shared values, the words, and the timeline's steps, and
   the GPUI app's copies of the values and words gone.
2. **The shell and the frame loop**: the window, the panes' layout (Fusion's, resizable,
   widths kept), the waker, the warm start, the missing-workers window, Open, New, Save, Save
   As, Revert, Close, and the file dialogs.
3. **The viewport, whole**: the navigation (orbit, pan, zoom, the ViewCube, the triad, the
   navigation bar, the view label, Look At, the eased jumps), hover pre-selection, the selection
   rules (Ctrl, the filters, Select Other), box selection, the ground grid, the origin planes,
   and the canvas's menu, hint, and arrows. In parts, each a PR a person can read: the arithmetic
   moved (section 5); Fit, Home, the named views, Look At, and the eased jumps; the ViewCube, the
   triad, and the view label; then the rest of the navigation bar (Pan, Zoom, Fit, Look At, and
   Display settings); then the selection's and the canvas's, the ground grid with its two switches
   (the bar's Grid and Display settings', section 3) among them.
4. **The timeline**: its edits (insert, move, remove), its menus and keys, its marks, hover
   linking with the canvas. Before the first edit: the meshes, the shown sketches, and the
   timeline read of the published model (section 4).
5. **The browser** (the tree view, section 7), its collapse, its menus.
6. **The properties pane** and the measures.
7. **The feature dialogs** (pad, pocket, revolve, groove, fillet, chamfer, the booleans,
   export), the modal rules.
8. **Sketch mode**: the bar, the palette, the tools, Smart Dimension, the constraint tools, the
   drags, the overlay.
9. **The rest**: the start page, the app bar, the status bar, toasts, the reload banner and
   What's Wrong, the command search, the shortcut sheet.
10. **`slice.rs`** on the GPUI app, and parity checked: every egui test moved and passing, the
    prototype's audit items as the egui app has them, and Trevin's sign-off.
11. **The egui app removed**: `crates/silico-app` and its tests, `eframe`, `egui_tiles`,
    `egui_kittest`, and their `deny.toml` entries and advisories; `silico-app-gpui` renamed
    `silico-app`; `pixi run app` opening it.

## 9. What Silico needs from GPUI and gpui-essentials

None blocked the spike; the first blocks step 4. Each is written up for Trevin, never pushed from
here:

- **A quit macOS asks for.** GPUI's app delegate has no `applicationShouldTerminate:`, so the Dock's
  Quit, a logout, or a restart ends the app with nothing asked, its unsaved edits lost; Silico's
  own Quit (its menu and Cmd+Q) and the window's close button do ask. No edit can be made in the
  window till step 4, so it's fixed before then: in GPUI, or in `silico-surface`, whose AppKit
  calls would add the method and answer it `NSTerminateCancel` while anything is unsaved.
- **Native views on Linux** (and Windows), for a viewport there: an X11 or Wayland subsurface
  GPUI places as it places an `NSView`, which the viewport's wgpu device draws into.
- **A vertical `SplitView`** and **a tree view** in gpui-core: Silico builds its own meanwhile
  (section 7).
- **The system's Reduce Motion.** GPUI keeps the setting (`App::reduce_motion`) but 0.3.0 reads it
  from no platform, so a view eases whatever the system says; the egui app has no such setting
  either. `silico-surface` could read AppKit's (`accessibilityDisplayShouldReduceMotion`).
- **Text turned or slanted.** GPUI draws text upright alone, so the words on the ViewCube's faces
  are their glyphs' own outlines, painted as paths (`skrifa`, the version GPUI brings).
- **One-axis scrolling** is still broken upstream; gpui-core's `Scroller` stands in where a pane
  scrolls one way (the browser, the properties).

## 10. Risks

- **The pin goes stale.** Zed publishes GPUI on crates.io now, so newer versions will come.
  Silico moves only when gpui-essentials does, as one change: the new pin of every GPUI crate in
  one commit, gpui-essentials' new commit, the toolchain GPUI then needs, the spike's test and
  every ported pane's tests passing, and the Mac's screenshots and native view checked again
  (its API is young: `NativeView` landed in 0.3.0). Between moves nothing in GPUI changes under
  Silico.
- **The pin breaks** (a crates.io yank, a build that fails on a new macOS or Xcode). The crates
  stay in Cargo's cache and `Cargo.lock`; a yanked version still builds from the lock. If one
  can't be built, its source is vendored into `third_party/` under its licence and taken by
  `[patch.crates-io]`, a stopgap until gpui-essentials moves; Silico keeps no fork of GPUI.
- **gpui-essentials changes under the pin.** It's taken at one commit, so it can't.
- **The native view's contract.** GPUI owns the view's frame and visibility; Silico owns the
  layer's scale and drawable. A later GPUI that set either would fight the viewport: the spike's
  `MetalView` is the one place to change.
- **A wait for a drawable** on the UI thread (section 3): nil in practice, a render thread if
  ever not.
- **Rust 1.100's Cargo** moved test binaries (fixed, section 1); later toolchains may move
  things again, which the gate finds.
- **Two text systems.** Tests measure text with cosmic-text on Linux and the app with Core Text
  on macOS, so a layout that fits on one may wrap on the other: tests assert what's drawn and
  where in order, never pixel widths.
- **Linux shows no viewport** until GPUI shows native views there (section 9).

## 11. ARCHITECTURE.md

In this PR, with Trevin's agreement (2026-12-20):

- The opening line: "an egui/wgpu UI" becomes a GPUI UI, with the viewport on wgpu.
- Invariant 3: "The egui app" becomes "The app".
- The process diagram: "egui UI" becomes "GPUI UI".
- The crate table: `silico-app` (the egui app, until the port reaches parity), and
  `silico-app-gpui` and `silico-surface`.
- *Rendering and UI*: "egui with `egui_tiles` for docking" becomes GPUI with gpui-essentials'
  components, the viewport on a wgpu device of its own drawing into a native view GPUI shows,
  with a pointer here.
- Invariant 8: `silico-surface` named an FFI crate, and what its `unsafe` covers (AppKit's and
  QuartzCore's calls, `gpui::NativeView::new`, and wgpu's surface on a layer), on Trevin's
  approval of the two-device viewport.
- *Rendering and UI*: `re_ui`'s styling scoped to the egui app, the values the GPUI app draws
  with too in `silico-ui`'s `theme` (the port's step 1; the spike copied them).
- The licence line: MIT/Apache now names GPUI and gpui-essentials among the crates, and Rerun's
  notice the egui app's theme and `silico-ui`'s.

## 12. The spike's evidence

- **The headless test** (`tests/spike.rs`) runs on lavapipe and cosmic-text, and passes on
  CI's Linux runners (gate run 50724388711, at deffbe0b), as it did on the Mac's lavapipe.
  Its first CI run failed for a cause worth keeping: re_renderer 0.38.1 maps a frame's
  picking readback only in the next `begin_frame`, so a picking is answered by the frames
  after the click, never by its own. A viewport that draws only when something changes must
  keep drawing while a picking is awaited (section 2), or no click ever selects.
- **The Mac at Retina 2x**: the window with the viewport in its native view under GPUI's
  panes; a selected back edge one device pixel wide with its name in the status bar; a sketch
  line in its state's colour; a selected face's tint ending cleanly at its boundary; hover
  pre-selection; orbit, pan, and zoom by mouse and the Orbit tool, and Home; the context
  menu and the status line over the view, taking their own input; a resize, the view
  re-fitted with no strip visible in 13 sampled frames; and the device lost
  (Ctrl+Alt+Shift+L), the pane saying so and the timeline still working. That run found the
  loss said only at the next repaint: wgpu calls the loss callback from the next poll, inside
  a paint, after the pane was laid out, and nothing asked for another frame. The callback now
  wakes the window, and the headless test waits for the fault with no frame of its own.
- **The window's view on GitHub's macos-15 runner** (`tests/metal.rs`, run 50766146042, at
  690195c3): Metal's device (Apple's paravirtual one), the block drawn into the view, the
  surface configured again when outdated and when the window is resized, and the device lost
  after the wake fix, said as `Destroyed`, the view hidden.
- **Still to run on a Mac** (on a Mac mini, not the maintainer's laptop, where test windows
  took his focus): the 1x screenshots (`SILICO_VIEWPORT_SCALE=1`, the frame drawn at a pixel
  a point and the layer scaling it), and a resize recorded at a higher frame rate.
- **The determinism references** under Rust 1.100, none of their files changed: on Linux x86
  (the gate, run 50724388711, at deffbe0b), the stress run matching `stress-reference.json`
  byte for byte, and the golden models (14 tests), sketch-stress (3), the oracle's (3), the
  expression reference (1), the kernel's STEP file (11), and its histories (1) passing in the
  test shards; on macOS ARM (GitHub's macos-15 runner, run 50724388698, at deffbe0b,
  `.github/workflows/determinism-macos.yml`, which now runs on every change to what they
  depend on), ten stress runs matching the reference byte for byte, every helix, sweep, loft,
  and draft at its values by hand, and the same 33 tests passing. Clippy 1.100 flags one loop
  in a kernel test (`needless_range_loop`), rewritten with no change to what it computes.
