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

## 1. The source: gpui-essentials on gpui-pre 0.3.12

- **GPUI** is `gpui-pre`, a weekly crates.io snapshot of Zed's GPUI (0.3.12 is
  zed@d2a4fb6), published by huacnlee, taken at exactly `=0.3.12`, with its platform crate
  `gpui-pre-platform =0.3.12` and the `font-kit` feature, without which macOS draws no text.
  In the workspace they're named `gpui` and `gpui_platform`, so GPUI's macros' `gpui::` paths
  resolve.
- **Components** come from gpui-essentials (Trevin's, Apache-2.0,
  https://github.com/trevin-lee/gpui-essentials): `gpui-core`, its theme, `Root`, and its
  controls, taken by git at one commit (`rev = "0235f579…"`), never a branch. gpui-essentials
  pins `gpui-pre =0.3.12` itself, so the app and its components link one GPUI.
- **Why** (Trevin, 2026-12-20): gpui-essentials is his, maintained for apps like this one, with
  components written to its pin, and gpui-pre is a published, pinned snapshot that Cargo can
  take from crates.io, where Zed's own GPUI is a crate of Zed's workspace with no releases. The
  comparison with upstream Zed, gpui-ce, and WGPUI was dropped when the source was decided.
- **Changes to gpui-essentials** are never pushed from Silico's work: a change Silico needs is
  written up and sent to Trevin (section 9 lists the ones known).
- **Where it's admitted:** `deny.toml` admits the gpui-essentials repository as the one git
  source (`[sources] allow-git`), bans `gpui-pre` outside the GPUI app and GPUI's own crates,
  and adds `silico-app-gpui`, `silico-surface`, and `gpui-pre-wgpu` to `wgpu`'s wrappers. Two
  advisories come in with it, both crates unmaintained, neither vulnerable: rustybuzz
  (RUSTSEC-2026-0206, through GPUI's SVG drawing) and ttf-parser (RUSTSEC-2026-0192, through
  GPUI's text and SVG crates); each is ignored by name with its reason, as eframe's were.
- **No C++ comes in.** GPUI's macOS platform calls the system's frameworks through `objc2`;
  `deny.toml`'s bans on `cxx`, `cxx-build`, and `link-cplusplus` cover the GPUI app as every
  other crate.

### The toolchain: Rust 1.100

gpui-pre-macos 0.3.12 calls `Option::map_or_default` (stable from 1.100; E0658 on 1.97.1, at
`window.rs` 896, 957, and 1068), and gpui-core declares `rust-version = "1.100"`, so Silico moves
to Rust 1.100.0 (`rust-toolchain.toml`, the workspace's `rust-version`). What the move brought:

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
│   Shell (root view) ─ viewport pane ─ status line ─ timeline pane         │
│     │                    │ paint_surface(CVPixelBuffer)                    │
│     │                    ▲                                                │
│     │          ┌─────────┴─────────── viewport device (wgpu 30, its own) ─┐│
│     │          │ silico-render frame → RGBA texture → NV12 pass → shared  ││
│     │          │ frame (IOSurface, silico-surface) ; picking read back    ││
│     │          └──────────────────────────────────────────────────────────┘│
│     └► command API (Sessions) ── off the UI thread ── workers              │
└───────────────────────────────────────────────────────────────────────────┘
```

- **The shell** is the window's root view (`silico_app_gpui::Shell`), inside gpui-core's
  `Root`. It holds the session, the panes' states, and the commands running (`Running`), and
  takes each answer with `try_take` as it renders, never waiting.
- **Waking.** The core's waker (`Sessions::on_change`, called off the UI thread with no lock
  held) sends on an unbounded channel; a task on GPUI's foreground (`cx.spawn`) takes each
  message and notifies the shell, which renders and takes what's come. The viewport's device,
  started on a thread of its own, wakes it the same way. The viewport asks for the next frame
  (`Window::request_animation_frame`) only while it has work: a read running, a submission in
  flight, faces still being made, or a picking awaited. An idle window draws nothing.
- **Fonts.** Inter Medium and JetBrains Mono, from `silico-font`, added to GPUI's text system
  at start (`silico_app_gpui::fonts`).

## 3. The viewport: two devices and a shared frame

Trevin approved this design (option D, 2026-12-20): GPUI keeps its own renderer, and the
viewport draws on a wgpu device of its own, its frames handed to GPUI through shared memory with
no CPU copy.

### Why two devices

The first plan was one wgpu device shared by GPUI and the viewport. It can't be done on gpui-pre
0.3.12: on macOS GPUI's window draws with its Metal renderer (`gpui-pre-apple`'s
`MetalRenderer`, wired into the window at `gpui-pre-macos`'s `window.rs` 1010), not wgpu, and on
Linux, where it draws with wgpu (`gpui-pre-wgpu`), its `GpuContext` is private. Sharing would take
a fork of GPUI. Two devices cost a hand-off each frame (a conversion pass and a shared texture)
and buy:

- **Isolation.** A viewport whose device is lost (a GPU reset, a driver fault) leaves the window
  running: its pane says so (`Fault::Lost`) and every other pane goes on. The spike's test
  destroys the viewport's device and checks it.
- **Independent pacing.** The viewport draws only when it has something new, at its own pace,
  and a slow frame (a large model's first upload) never holds a frame of the window's.
- **Independent upgrades.** silico-render's `re_renderer` and its wgpu (30.0.1) move when
  Silico moves them, never when GPUI's renderer does.

Picking stays on the viewport's device (`Renderer::take_picking`), resolved to names at once from
the mesh read that drew the frame, so a test picks on lavapipe with no frame shown anywhere.

### A frame's path (macOS)

1. **The frame.** silico-render draws the frame (`Renderer::prepare`, then `composite`) into a
   texture of the viewport's own, `Rgba8UnormSrgb`, cleared to the viewport's background.
2. **The conversion** (`silico_app_gpui::nv12::Nv12Pass`, a pass of its own, so the format can
   change alone). It reads the frame's bytes as stored (an `Rgba8Unorm` view of the same
   texture, so the values are sRGB-encoded, as GPUI's own textures are) and writes:
   - the luma plane, `R8Unorm` at the frame's size: Y = 0.299 R + 0.587 G + 0.114 B;
   - the chroma plane, `RG8Unorm` at half each way: each 2×2 block's average colour, Cb =
     (B − Y) / 1.772 + ½ and Cr = (R − Y) / 1.402 + ½.

   That's BT.601 full range, exactly the inverse of the matrix GPUI's `surface_fragment` applies
   (R = Y + 1.402 Cr − 0.701, G = Y − 0.3441 Cb − 0.7141 Cr + 0.5291, B = Y + 1.772 Cb − 0.886);
   a unit test round-trips the prototype's colours through it within 1e-3. GPUI samples both
   planes linearly into a non-sRGB target, so no gamma step is on either side.
3. **The shared frame** (`silico_surface::Nv12Frame`, the FFI crate). A `CVPixelBuffer` of
   `kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`, IOSurface-backed and Metal-compatible
   (`CVPixelBufferCreate` with `kCVPixelBufferIOSurfacePropertiesKey` and
   `kCVPixelBufferMetalCompatibilityKey`), each plane a Metal texture made on the viewport's
   device from the IOSurface (`newTextureWithDescriptor:iosurface:plane:`), wrapped for wgpu
   (`wgpu_hal::metal::Device::texture_from_raw`, `Device::create_texture_from_hal`). The
   conversion pass renders into those. A unit test on Metal clears both planes through wgpu and
   reads the bytes back through `CVPixelBufferLockBaseAddress`.
4. **The hand-off.** Once the submission writing a frame has finished on the viewport's queue
   (`Queue::on_submitted_work_done`, seen by a `poll` that never waits), that frame becomes the
   front, and the shell paints it: `Window::paint_surface(bounds, pixel_buffer)`, in a `canvas`
   inside the viewport's pane, which clips it to the pane.

### The rules the hand-off keeps

- **Only NV12 full range is ever made.** GPUI's `draw_surfaces` takes no other format, and one
  it doesn't take drops the whole window's frame, not just the viewport's (gpui-essentials'
  answer, 2026-12-20). silico-surface makes no other kind, and refuses an odd or oversized side
  before it makes anything (`SurfaceError::Size`).
- **Two frames.** The viewport draws into one while GPUI shows the other. A frame is written
  only when it isn't the front and nothing of GPUI's holds it: GPUI retains the pixel buffer in
  its scene and in its command buffer's completion handler until the GPU has read it, and
  `CVMetalTextureCache` holds it too, so the viewport takes its retain count as the test
  (`Nv12Frame::held_elsewhere`, a count above its own one). Both held, the frame waits for a
  later paint. There's no other synchronization: GPUI holds the texture until its command
  buffer completes, and the viewport never writes one GPUI may still sample.
  The retain count is the spike's rule; the port replaces it with an explicit hand-back if
  GPUI ever retains a buffer in a way the count doesn't show (a risk, section 10).
- **A resize** makes both frames anew at the new size (GPUI keeps its own hold on the one it
  was drawing until it's done), and nothing is shown until the first frame at the new size is
  finished: a frame's flash of the pane's fill on a resize, which the port can hide by showing
  the old frame scaled until then.
- **Sizes.** Each side is rounded up to even (the chroma plane is half each way), at least 2
  and at most 16,384, so the shared frame can overhang the pane by a pixel; the pane's content
  mask clips it.
- **Repaint.** GPUI repaints only on `cx.notify()` or `request_animation_frame()`: the viewport
  asks for a frame while a submission is in flight, and the one after it paints the new front.

### What YUV 4:2:0 costs, and the BGRA route

4:2:0 keeps luma at every pixel and colour at one sample per 2×2 block. A thin coloured line on
a grey body loses saturation and bleeds half a block: the worst cases are a 1-pixel selected edge
(blue on grey), a sketch line in its state's colour, and a selected face's tint at its boundary.
The spike's screenshots show each at 1x and on a Retina 2x screen (section 12). Trevin rules on
BGRA against YUV; the spike stays on YUV meanwhile, its conversion a pass of its own so the swap
is small on Silico's side.

GPUI has no GPU path for BGRA and no plan for one (gpui-essentials' answer, 2026-12-20). The
routes:

- **CPU (a stopgap only).** `Window::paint_image` with an `Arc<RenderImage>`: the frame read
  back each time, and the image before it dropped (`drop_image`). A copy through the CPU every
  frame.
- **A native `CAMetalLayer` under the content view.** Unsuitable: GPUI draws nothing over it, so
  no overlays (the ViewCube, the triad, the canvas's menus and hints).
- **A patch to gpui-pre-apple (gpui-essentials' pick).** A BGRA branch in `draw_surfaces`: one
  `BGRA8Unorm` texture from the `CVMetalTextureCache` and a fragment that samples it plainly,
  beside `surface_fragment`, about 40 lines, carried as `[patch.crates-io]` until GPUI takes it.

The patch, exactly, against gpui-pre-apple 0.3.12 (its crates.io source vendored into
`third_party/gpui-pre-apple`, the patch kept beside it and applied once, as OCCT's patches are):

1. In the workspace's `Cargo.toml`:

   ```toml
   [patch.crates-io]
   gpui-pre-apple = { path = "third_party/gpui-pre-apple" }
   ```

2. In `src/metal_renderer.rs`, the import: add `kCVPixelFormatType_32BGRA` to the
   `objc2_core_video` list.
3. A pipeline state beside `surfaces_pipeline_state` (the struct field, and in `new` after
   `surfaces_pipeline_state` is built, and in the struct literal):

   ```rust
   bgra_surfaces_pipeline_state: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
   ```
   ```rust
   let bgra_surfaces_pipeline_state = build_pipeline_state(
       &device,
       &library,
       "bgra_surfaces",
       "surface_vertex",
       "bgra_surface_fragment",
       MTLPixelFormat::BGRA8Unorm,
   )?;
   ```

4. In `draw_surfaces`, the format check and the textures, replacing the
   `anyhow::ensure!(pixel_format == kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, …)` and
   everything from `let y_texture = plane_texture(0, …)` to
   `surface_textures.extend([y_texture, cb_cr_texture]);` with:

   ```rust
   // SAFETY: as the YUV branch's: the size is copied from a live value.
   unsafe {
       command_encoder.setVertexBytes_length_atIndex(
           ptr::NonNull::from(&texture_size).cast(),
           mem::size_of_val(&texture_size),
           SurfaceInputIndex::TextureSize as usize,
       );
   }
   if pixel_format == kCVPixelFormatType_32BGRA {
       command_encoder.setRenderPipelineState(&self.bgra_surfaces_pipeline_state);
       let bgra = plane_texture(0, MTLPixelFormat::BGRA8Unorm)?;
       let bgra_metal = CVMetalTextureGetTexture(&bgra).context("retrieving BGRA Metal texture")?;
       // SAFETY: the one plane matches the shader's texture slot.
       unsafe {
           command_encoder
               .setFragmentTexture_atIndex(Some(&bgra_metal), SurfaceInputIndex::YTexture as usize);
       }
       surface_textures.push(bgra);
   } else {
       anyhow::ensure!(
           pixel_format == kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
           "unsupported surface pixel format: {pixel_format:#x}"
       );
       command_encoder.setRenderPipelineState(&self.surfaces_pipeline_state);
       // … the YUV branch's two plane textures and setFragmentTexture calls as they are,
       // without its setVertexBytes for TextureSize (now above) …
       surface_textures.extend([y_texture, cb_cr_texture]);
   }
   ```

   (`plane_texture` takes plane 0 of a one-plane buffer as `CVMetalTextureCache` does for a
   non-planar one; `CVPixelBufferGetWidthOfPlane` answers 0 for one, so for the BGRA branch use
   `CVPixelBufferGetWidth`/`GetHeight`: the closure gains a `planar: bool`, or the branch calls
   `create_texture_from_image` itself with plane 0 and the buffer's width and height.)
5. In `src/shaders.metal`, after `surface_fragment`:

   ```metal
   fragment float4 bgra_surface_fragment(SurfaceFragmentInput input [[stage_in]],
                                         texture2d<float> bgra_texture
                                         [[texture(SurfaceInputIndex_YTexture)]]) {
     constexpr sampler texture_sampler(mag_filter::linear, min_filter::linear);
     return bgra_texture.sample(texture_sampler, input.texture_position);
   }
   ```

On Silico's side the swap is then: silico-surface makes a `kCVPixelFormatType_32BGRA` buffer
with one `BGRA8Unorm` plane, and the viewport copies its frame into it (a texture copy, or the
frame rendered into it directly, `Bgra8Unorm` read as stored) in place of the NV12 pass. GPUI's
crates.io owner is huacnlee; the patch would go to Zed upstream and come back through a later
snapshot, after which the `[patch]` goes.

### Linux

No viewport is shown on Linux for now. gpui-pre-wgpu's renderer drops surfaces
(`PrimitiveBatch::Surfaces(_surfaces) => {}`, wgpu_renderer.rs 1639), and `paint_surface` is
macOS's and iOS's alone. The viewport draws and picks there all the same (its device is its own),
which is what the headless tests use. Linux is a later platform (ARCHITECTURE.md, *Platforms*).
Its route is an upstream change to GPUI that paints a wgpu texture as a surface (gpui#11), taken
only if Zed takes it; Silico keeps no fork.

## 4. The panes in the spike

- **The viewport** (`silico_app_gpui::viewport`). It reads `meshes` for its named view at the
  pane's pixel size, uploads each body's mesh once, draws the shown sketches' lines (from
  `sketch`, their lines and circles placed by their planes, in their state's colour), and on a
  click asks the next frame to pick a 7×7 square about the pixel; the answer (an edge in the
  square before the face under the centre, as the egui app's click) is the element's name from
  the read that drew the frame, the selection drawn back as a tinted face or an outlined edge. A
  stale answer (a body replaced since) asks again. A lost device, a refused frame, or a read's
  error is said over the pane.
- **The timeline** (`silico_app_gpui::timeline`): `timeline`'s features in order along the bar
  at the window's foot, each a list item labelled with its name, its type, and its health (the
  egui app's words), coloured by its health, read again when the session's revision moves past
  the listing's.
- **The status line** says what's selected, by name.

## 5. The crates

- **`silico-surface`** (new, an FFI crate: its `unsafe` is the Core Video and Metal calls). The
  shared frame on macOS, and its size rules on every platform. It has no other job and stays
  small; the BGRA route adds one frame kind to it.
- **`silico-app-gpui`** (new): the GPUI app. Phase 0's spike, then the port's home; renamed
  `silico-app` when the egui app is removed.
- **`silico-ui`** (proposed, the port's first step): the egui app's logic that isn't egui's,
  moved out so both apps share it while the port runs. The theme's values as plain sRGB (the
  spike copies the ones it uses into its own `theme`), the shortcut registry, the words, the
  timeline's steps, selection's rules, the sketch overlay's geometry as data
  (`sketch::lines`, `sketch::draw`'s shapes before they become egui's), box selection's
  arithmetic, and the dialogs' states. Much of `silico-app` is already written so (one function
  turns data into egui's shapes); what isn't is moved as each pane is ported.
- **`silico-render`**, unchanged: both apps draw through its frame API.

## 6. Tests

### The harness

GPUI's test platform (`TestAppContext`, `VisualTestContext`, with `gpui/test-support`):

- **A window drawn but shown nowhere.** Layout, prepaint, and paint run as a window's do (a
  dirty window is drawn at the end of each effect flush), so `canvas` callbacks run and the
  viewport draws its frames on its own device.
- **Text measured as a window's is.** On Linux the test platform's text system is replaced by
  cosmic-text (`gpui_wgpu::CosmicTextSystem::new_without_system_fonts`, through
  `TestAppContext::build_with_text_system`), the app's fonts added, so layout is real; the
  default measures nothing.
- **Input** through GPUI's own dispatch: `simulate_click`, `simulate_mouse_move`,
  `simulate_keystrokes`.
- **Finding what's drawn.** `debug_selector`s on the panes and items, read back with
  `debug_bounds` (recorded with `debug_assertions` and `test-support`), and the shell's state
  read directly.
- **The accessibility tree isn't there.** GPUI's `TestWindow` doesn't implement `a11y_init`, so
  no window in a test activates accessibility, and `Window::debug_a11y_tree_json` answers
  `None` (read in gpui-pre 0.3.12's `platform.rs` 1441 and `window.rs` 1735; gpui-core's own
  tests say the same and have their controls report themselves). The fix is small and GPUI's: a
  test window that activates accessibility at `a11y_init` (calls its activation callback), so
  the tree is built and `debug_a11y_tree_json` gives it. Until then tests find things by
  `debug_selector` and read labels from state; every control still gets its role and label
  (`role`, `aria_label`), checked by eye in macOS's Accessibility Inspector.
- **Real time.** The core's commands and the viewport's device work on threads of their own,
  so a test steps frames a few milliseconds apart until what it waits for is there, with a
  generous limit (`until`), after `executor().allow_parking()`. That's the egui tests'
  `step_until`.
- **The GPU.** The viewport's device is lavapipe in tests (`Adapter::Software`), re-executed
  with lavapipe's variables as the egui tests are (`on_lavapipe`).

The spike's test (`crates/silico-app-gpui/tests/spike.rs`) opens `tests/golden/plate-with-boss.silico`
(copied, read only) on the real kernel in the Top view and checks: the timeline lists its seven
features in order with their health, each drawn left to right; a click where the boss's top
projects selects `r0000001.revolve.Face(G s0000003.sketch.Edge.na000003)`, one on the plate's top
at (−25, 10, 8) selects `p0000001.pad.Face(G s0000001.sketch.Face1)`, and one past the part
clears it (each point by hand from the part's dimensions, each name by the naming rules); and the
viewport's device destroyed, the pane says it was lost while the timeline is still drawn and read.

### How the egui suites move

`crates/silico-app/tests` (about 71,000 lines with the unit tests in `src`) drive the egui app
through `egui_kittest`'s accessibility tree. Each moves with its pane (section 8), its
expectations kept and its driving rewritten:

| egui_kittest | GPUI |
|---|---|
| `Harness::builder().build_ui_state` | `TestAppContext::build_with_text_system`, `add_window_view` with the shell in `gpui_core::Root` |
| `get_by_label`, `query_by_role` | `debug_bounds(selector)` and state reads; the tree's own queries once test windows build it |
| `click()`, `hover()`, key events | `simulate_click`, `simulate_mouse_move`, `simulate_keystrokes` |
| `step`, `run_steps`, `step_until` | `until` (frames stepped a few ms apart) |
| `never_waits::marked()` (a wait on the UI thread fails the test) | the same marker, set on GPUI's foreground thread |
| `LavapipeRenderer` (egui's frame on lavapipe) | the viewport's own device on lavapipe; GPUI's frame isn't rasterized in tests |
| snapshot of the accessibility tree | `debug_a11y_tree_json` once test windows build it |

The UI-neutral tests (the sketch tools, selection, box select, the arrows, the words) move with
`silico-ui` unchanged. `slice.rs`, M5.12's bracket built through the UI alone, moves last, when
every pane it drives is ported: its expectations (fingerprints, sketches, the 3MF and STEP checked
against FreeCAD) stay as they are.

## 7. gpui-core's gaps

gpui-core has `SplitView` and `Pane` (two or three panes in a row), `Collapsible`, `Accordion`,
`RovingFocus`, `Sidebar`, and the controls. Missing for Silico:

- **Docking.** No docking, tabs of panes, nested or vertical splits. Silico's layout is fixed
  (Fusion's: browser, viewport, properties in a row; the timeline under them), and its side
  panes are resized by dragging their borders, which `SplitView` does in a row; the vertical
  split (viewport over timeline) and the browser's collapse to a strip are built in Silico from
  `div`s, or `SplitView` grows a vertical mode in gpui-essentials (Trevin's call).
- **A tree view** for the browser. The nearest are `Collapsible`, `Accordion`, and
  `RovingFocus`. Built in Silico on GPUI's `uniform_list` (virtual, for a long browser) with
  `RovingFocus` for the keys, or proposed to gpui-essentials as a component (Trevin's call).
- **Virtual lists** exist: `gpui-dnd`'s `virtual_list.rs`, `gpui-tables`, and GPUI's
  `uniform_list` and `list`.
- **Tabs of documents** (the app bar's tabs): `Tabs` exists in gpui-core for a tab strip; the
  documents behind it are the shell's.

## 8. The migration, pane by pane

Each step is one PR, through `/adversarial-review`, with its tests moved and passing; the egui
app keeps working throughout.

1. **`silico-ui`**: the shared logic moved out of `silico-app` (section 5), the egui app on it,
   no behaviour changed.
2. **The shell and the frame loop**: the window, the panes' layout (Fusion's, resizable,
   widths kept), the waker, the warm start, the missing-workers window, Open, New, Save, Save
   As, Revert, Close, and the file dialogs.
3. **The viewport, whole**: the navigation (orbit, pan, zoom, the ViewCube, the triad, the
   navigation bar, the view label, Look At, the eased jumps), hover pre-selection, the selection
   rules (Ctrl, the filters, Select Other), box selection, the ground grid, the origin planes,
   and the canvas's menu, hint, and arrows.
4. **The timeline**: its edits (insert, move, remove), its menus and keys, its marks, hover
   linking with the canvas.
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

None blocks the spike. Each is written up for Trevin, never pushed from here:

- **Test windows that build the accessibility tree** (gpui-pre's `TestWindow::a11y_init`), so
  tests drive the app as egui's do, through labels.
- **BGRA surfaces** on macOS, if Trevin rules for BGRA (section 3).
- **wgpu texture surfaces** on Linux (gpui#11), for a Linux viewport.
- **A vertical `SplitView`** and **a tree view** in gpui-core, or Silico builds its own
  (section 7).

## 10. Risks

- **The pin goes stale.** gpui-essentials has no plan to move off 0.3.12 (0.3.14 is out).
  Silico moves only when gpui-essentials does, as one change: the new pin, gpui-essentials'
  new commit, the spike's test and every ported pane's tests passing, and the screenshots
  checked again. Between moves nothing in GPUI changes under Silico.
- **The pin breaks** (a crates.io yank, a build that fails on a new macOS or Xcode). The crates
  stay in Cargo's cache and `Cargo.lock`; a yanked version still builds from the lock. If one
  can't be built, its source is vendored into `third_party/` under its licence and taken by
  `[patch.crates-io]`, a stopgap until gpui-essentials moves; Silico keeps no fork of GPUI.
- **gpui-essentials changes under the pin.** It's taken at one commit, so it can't.
- **The hand-off's rule.** The retain count says when GPUI holds a frame; were GPUI to hold one
  without retaining it, the viewport could write a frame being sampled (a torn frame, never a
  crash). The port adds a check (the frame GPUI last painted is never written until a later
  window frame has drawn) if the screenshots or a stress of resizes ever show a tear.
- **An unsupported surface drops the window's frame.** Only NV12 full range is ever made, by
  one constructor, and its size is checked before anything is made.
- **Rust 1.100's Cargo** moved test binaries (fixed, section 1); later toolchains may move
  things again, which the gate finds.
- **Two text systems.** Tests measure text with cosmic-text on Linux and the app with Core Text
  on macOS, so a layout that fits on one may wrap on the other: tests assert what's drawn and
  where in order, never pixel widths.
- **Linux shows no viewport** until GPUI paints wgpu textures (section 3).

## 11. ARCHITECTURE.md

In this PR, with Trevin's agreement (2026-12-20):

- The opening line: "an egui/wgpu UI" becomes a GPUI UI, with the viewport on wgpu.
- Invariant 3: "The egui app" becomes "The app".
- The process diagram: "egui UI" becomes "GPUI UI".
- The crate table: `silico-app` (the egui app, until the port reaches parity), and
  `silico-app-gpui` and `silico-surface`.
- *Rendering and UI*: "egui with `egui_tiles` for docking" becomes GPUI with gpui-essentials'
  components, the viewport on a wgpu device of its own, its frames shared with the window, with
  a pointer here.
- The licence line: MIT/Apache now names GPUI and gpui-essentials among the crates.

## 12. The spike's evidence

- **The headless test** passes on CI's Linux runners (the gate, on lavapipe and cosmic-text).
- **The Mac** draws the window with the viewport through the shared frames, at Retina 2x and at
  1x (`SILICO_VIEWPORT_SCALE=1`, the frame drawn at a pixel a point and GPUI scaling it to the
  screen), the screenshots showing a 1-pixel selected edge, a sketch line in its state's
  colour, and a selected face's tint at its boundary.
- **The determinism references** under Rust 1.100: the gate's stress run and golden,
  sketch-stress, oracle, and expression tests on Linux, and the same on the Mac.
