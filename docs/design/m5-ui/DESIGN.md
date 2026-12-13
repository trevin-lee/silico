# Silico UI prototype: design notes

A clickable prototype of Silico's M5 app: open `index.html` directly (no build step, no network; three.js r149 and Inter are vendored). Use the **Prototype ▾** pill at the top right to jump between the states under review, or just use the app: almost every control does what it would do.

It follows docs/design/m5.0-app.md (§3, §4, §8, §9, §12) and the two UX studies (docs/ux/fusion.md, docs/ux/solidworks.md). Where the prototype goes past the approved design, this note says so under *Proposals beyond M5.0* and *Open questions*.

## The idea in one line

**The canvas is the part, and the timeline is the rebuild.** Everything else is quiet Rerun chrome around those two. A rebuild runs visibly *along the timeline*: each feature's icon spins while its step runs, dims while queued, and turns red if it fails. The status bar repeats the same thing in words, with Stop beside it. An agent's edit, which arrives through the file, gets its own colour (the info tone, re_ui's info blue) on the features it changed. A person can always tell three things at a glance: what is built, what is building, and who changed what.

## Screens and states

| # | State | How to reach it in the app |
|---|---|---|
| 1 | **Start page** (no document) | Launch; Home button at the far left of the app bar |
| 1b | **Blank canvas** (the alternative for no document) | Prototype ▾ › 1b |
| 2 | **Part open**: app bar, toolbar, browser, viewport with grid, view cube and triad, timeline, properties, status | Open `bracket.silico` from Recent |
| 2r | **Rebuilding**, with Stop | Any edit; Prototype ▾ › 2r sets a slow kernel so Stop (or Esc) can be tried |
| 3 | **Pad dialog** docked right, with the distance arrow in the canvas | Double-click *Legs* in the timeline |
| 3e | **Failed preview** inside the dialog | Type `8` in the dialog's Distance (both pockets then cut nothing); type `abc` for an unparseable value |
| 4 | **Selection**: hover, a selected face and edge, the filters, Select Other | Click faces and edges; Ctrl/⌘-click adds; drag on empty space for box select; right-click › Select Other |
| 5 | **Sketch mode**, a dimension being placed with its Modify box | Prototype ▾ › 5, or double-click *Bracket profile* then press D and click a line |
| 5n | **New sketch** with the line tool, inference glyphs, and live DOF | Create Sketch › pick a plane › L |
| 6a | **Failed feature** after an agent's edit | Prototype ▾ › 6a |
| 6b | **Broken reference** with candidates (hover one to see it in the canvas; *Use* re-points it) | Prototype ▾ › 6b |
| 6c | **File changed on disk**, no unsaved edits: reloaded, changes marked | Prototype ▾ › 6c |
| 6d | **File changed on disk** while you have unsaved edits: Reload / Keep mine / Show changes, and Save held | Prototype ▾ › 6d |
| 7 | **Shortcut sheet**, filterable | `?` anywhere, or *Shortcuts* in the status bar |
| 8 | **CREATE › Pattern and Mirror** (under review, below) | Open `plate-with-holes.silico` from Recent, then CREATE ▾ |
| 8a–8h | **Rectangular Pattern, Circular Pattern, Mirror**: Edit Feature, a new pattern, Suppression's boxes, the marks, a copy selected | Double-click *Corner holes*, *Boss holes*, or *Other notch* in the plate's timeline; or CREATE › a pattern |
| 9a–9f | **Sketch: a driven dimension made driving, unjoining an end, Measure** (under review, below) | Double-click *Bracket profile*, then click or right-click a dimension, a point, or a line; INSPECT › Measure |
| 10–10f | **Shell** (under review, below): MODIFY › Shell, Edit Feature, a new shell, an unstable face refused, the side flipped under a sketch, a wall too thick | Open `enclosure.silico` from Recent, then MODIFY ▾ › Shell, or double-click *Shell* in its timeline |
| 11a–11g | **Hole** (under review, below): Edit Feature on Simple, a new hole, its positions in sketch mode, standard sizes, a blind tapped hole, a custom value and a refusal, a hole that cuts nothing | Open `enclosure.silico`, then CREATE ▾ › Hole, or double-click *M3 counterbore, normal fit* |
| 12–12k | **Construction planes** (under review, below): CONSTRUCT ▾, a new Offset Plane, each method, a hinge that crosses its plane, an unstable face refused, the browser's Construction folder, Create Sketch on a plane, a sketch on one, and a mirror about one | Open `bracket.silico`, then CONSTRUCT ▾; Prototype ▾ › 12h for a bracket with three planes (double-click one to edit it), 12k for the plate's mirror |
| 13–13h | **Draft** (under review, below): MODIFY ▾, Edit Feature with Faces active, a new draft, about the bottom, the top refused, 25° too steep, the neutral face among the faces, an unstable face refused, about a construction plane | Open `tray.silico` from Recent, then MODIFY ▾ › Draft, or double-click *Draft* |
| 14–14f | **Sweep** (under review, below): CREATE ▾, Edit Feature, a new sweep, Cut, Parallel refused, a path with a corner, a sweep too tight | Open `pipe-bend.silico`, then CREATE ▾ › Sweep, or double-click *Tube* |
| 15–15e | **Loft** (under review, below): Edit Feature, a new loft, Ruled, reordered so it doubles back, Closed refused, a ring whose holes differ | Open `transition.silico`, then CREATE ▾ › Loft, or double-click *Transition* |
| 16–16e | **Coil** (under review, below): Edit Feature, a new coil with its axes to pick, its first values, turns that meet, left hand reversed, a profile on its axis | Open `spring.silico`, then CREATE ▾ › Coil, or double-click *Spring* |

Also built: the command search (`S`), File menu, context menus on the canvas, timeline and browser, What's Wrong (click the red status or the document's root), Save As, close-with-unsaved-edits, the over-defining-dimension prompt (sketch palette › *Try: dimension a defined line*), suppress, rename (F2), the rollback bar, Undo/Redo with named steps in their tooltips, visibility eyes, view cube faces/edges/corners, orthographic/perspective, grid toggle, Look At.

## Start page or blank canvas? Recommendation: the start page

Both are built so Trevin can compare (1 and 1b). **Recommended: the start page**, because:

- With no document, no command in the toolbar can act. A canvas full of disabled tools reads as broken, which is today's problem with nicer paint.
- ~~New asks for the path first (open item 30), so a blank canvas can't really be "drawn on" before a file exists.~~ *Overturned by Trevin (2026-11-01):* New opens an untitled part at once, with nothing on disk until its first save asks for a name (open item 30, overturned). The start page still puts New, Open, and Recent first, the three things that can happen next.
- It earns its place later too: it's the **Home** tab (app bar, far left), so recent parts stay one click away with documents open, as Fusion's Home and Onshape's documents page are.
- It's honest about warm start (decision 10): the status bar says *Starting the kernel and sketch solver…* then *ready*.
- It tells a new user the one non-obvious thing about Silico: agents edit the same files through `silico serve`, and there's a *Copy MCP config* button.

The blank canvas (1b) is still the right look for a **new, empty part**: grid, axes, view cube, the origin planes on Create Sketch, and one hint ("Start with a sketch") that goes away with the first feature.

## Layout

```
┌ app bar 30 ─ ●●● ⌂ ≡File 💾 ↶ ↷ │ bracket.silico* × │ +                 Prototype▾  🔍 ? ┐
├ toolbar ─ DESIGN │ SOLID [SKETCH]                                                      ┤
│           CREATE ▾ │ MODIFY ▾ │ INSPECT ▾ │ SELECT ▾ (face/edge/vertex toggles)  [Finish Sketch] │
├ BROWSER 248 ┬──────────────── canvas (grey) ──────────────────┬ PROPERTIES 296 ┤
│ ▾ bracket   │ [banner: changed on disk …]          ⌂ ▾ [cube] │ selection /     │
│  › Origin   │                                                 │ feature /       │
│  ▾ Bodies   │                part                [palette]    │ document /      │
│  ▾ Sketches │                                                 │ docked dialog   │
│             │ triad  Orthographic · Iso     [nav bar]         │ [Cancel] [OK]   │
├ TIMELINE ─ ▱ ▣ ▱ ▣ ▱ ▣ ⌐ ┃rollback                         1 error · 7 features ⚙ ┤
└ status ─ ● Rebuilt · rev 12 · 84 ms  ■Stop ⟳Rebuild │ hover/selection/coords │ Unsaved · 2 edits │ mm │ ?┘
```

- **Fusion's regions** (§8), docked rather than floating: the browser and properties are side panels (egui `SidePanel`s or `egui_tiles` panes), not Fusion's floating browser over the canvas. Floating panels over a 3D view steal picks and need translucency egui doesn't do well. Both panels collapse.
- **Resizable side panes** (*approved by Trevin, 2026-11-09*: "I also wanna grab the side panel and resize it"): either side pane's inner border drags, with the resize cursor over it and 3 px either side of it (egui's grab radius). The column moves by the drag's distance and the canvas takes up the difference, between the pane's least width and what leaves the canvas its own. 248 and 296 above are the defaults; the least columns, each what its content needs rounded up to the 8 px grid the defaults are on, are the browser's 200 (its deepest row's indent, caret, eye, icon, sketch prefix and mark, `Sketch12` whole, and its border: an exact fit, already on the grid) and the properties' 232 (`--pad` 12 at each side, a row's 96 px key column, the 8 px gap after it, a value column as wide as the key's, and the border: 225, which also fits the dialog footer's Cancel and OK with their key caps), and the canvas keeps 340 (a banner at its least). A narrower window takes width from the panes first, each in proportion to how far it is above its least, then from the canvas, so the panes and the canvas need 772 (200 + 340 + 232); the window's least width is the toolbar's in sketch mode, 888 (its panels and Finish Sketch, 881.5, on the 8 px grid), so at it the panes keep their defaults. A drag in a window too narrow for both chosen widths changes only the dragged pane's: while it's held the other pane keeps the width it's shown at, and on release that pane takes back its share of what the drag freed (at 800 wide, the browser dragged from 212 to 202 settles at 201 and the properties grow from 248 to 259), and widening the window restores both chosen widths. It's a deliberate trade, for Trevin to approve knowingly: the dragged border moves exactly with the pointer, and neither pane's choice is lost to a narrow window. The widths dragged to are remembered across restarts in `pane-widths`, beside `recent-documents` in the platform's app-data folder. The prototype's borders drag too (`.sash`, interact.js), but its grid doesn't model a narrower window: there the canvas alone shrinks.
- **One right panel, four jobs**: properties of the selection, of the selected feature, of the document when nothing is selected, and the feature dialog when one is open (dialogs dock right, open item 27). It never shows an empty "nothing selected" state; with nothing selected it shows the document's revision, save state, file-on-disk state, and model measures.
- **The macOS title bar is the app bar** (eframe's `with_fullsize_content_view`, as Rerun does): today's app wastes a row on the system title.

## What came from where, and why

**Fusion 360 (layout and look)**
- Application bar with File, Save, Undo/Redo, document tabs; toolbar of icon panels with capital labels and a drop-down under each (CREATE, MODIFY, INSPECT, SELECT); the contextual **SKETCH** tab, highlighted blue, with a blue **Finish Sketch** at its right end.
- Browser grouped by type (Origin, Bodies, Sketches) with an eye per row; the timeline as icons along the bottom; the ViewCube top right (faces, edges, corners clickable, drag orbits, Home); the floating navigation bar bottom centre (Orbit, Pan, Zoom, Fit, Look At, Display settings, Grid).
- Feature dialogs: label left, control right, units in the field, OK disabled while a value doesn't parse, a distance arrow in the canvas that drags the value.
- The Sketch Palette floating in the canvas (status, tool options, Show toggles, Look At).
- Navigation: wheel zooms toward the pointer, middle-drag pans, Shift+middle orbits, F6 fits, Z up.

**SolidWorks (behaviour)**
- Selection: click replaces, Ctrl/⌘ toggles, Esc or a click on empty space clears; drag on empty space box-selects edges, left-to-right window (solid outline), right-to-left crossing (dashed); X/E/V filters as toggles; **Select Other** listing what's under the pointer in order, Tab or the wheel stepping through it with the canvas highlighting each.
- Errors: red marks on the feature in the timeline and the browser and on the document's tab; a click on the document's root opens **What's Wrong**; OK still allowed on a failed preview (saves the feature with its error).
- Sketches: definition-state colours; `(–)`/`(+)`/`(?)` prefixes in the browser; the status bar showing pointer coordinates and the state; the three-way prompt for an over-defining dimension (driven / leave driving / cancel); automatic relations with Ctrl held to suppress them; click-click line chains ended by double-click or Esc.
- Esc interrupts a rebuild; Ctrl+B rebuilds; Ctrl+S saves; asterisk on an unsaved tab; Close asks.
- Solids: Trevin's decision of 2026-11-09: solids are made sketch-first, as SolidWorks makes them; the app creates no primitives, and edits those a file holds. CREATE holds Create Sketch and the sweeps alone, and no command, menu, or key makes a box, cylinder, sphere, cone, or torus; one a file holds (an agent's, through `silico serve`, or written by hand) opens its dialog from Edit Feature (a double-click, or the feature's menu), as any feature does.

**Onshape (good ideas)**
- The **rollback bar**, here a blue handle in the timeline you drag between features (Fusion's marker is out of M5, so this is flagged).
- **Hover a feature, see its geometry**: hovering a timeline item tints the faces that feature made; hovering a face outlines its feature in the timeline. Silico's element map knows every face's maker, so this is cheap and honest.
- Clean, dense feature rows and a calm document list on the start page.

**Rerun (the look)**
- re_ui 0.38.1's dark palette and tokens, Inter Medium as the only face, 24 px list rows, 11 px uppercase section headers, 1 px Gray.250 panel borders, a dark grey gradient canvas (Fusion's, Trevin's change of 2026-11-09, below; it was a black viewport), the light **primary** button (Rerun's, not blue) for OK, blue reserved for selection and "active".

**Never FreeCAD**: no task panel combo views, no workbench switcher, no tree-as-history, no modal property editor.

## Agents as equal clients

- **Disk changed, nothing unsaved** (6c): the session reloads on its own (§4). An info banner (re_ui's info blue on the banners' dark card, the reload glyph) says so, lists what changed by feature and field, and the changed features carry an info-blue dot in the timeline and browser until looked at. *Changed (Trevin, 2026-11-09):* the purple and the ± glyph didn't fit the theme; they're the info tone and the reload glyph now, the dot's light blue kept apart from the selection's saturated blue. Nothing modal; Esc dismisses the banner.
- **Disk changed with unsaved edits** (6d): an amber banner explains who could have written the file (an agent through `silico serve`, git, an editor; the app can't know which) and offers **Show changes**, **Reload, discard my edits**, and **Keep my edits…**. Keeping them holds Save (a `conflict` per decision 2) and offers Save As; the status bar keeps a *Changed on disk* chip until resolved.
- **Errors carry the agent's words**: every error card shows the structured error's code, message, elements, parameter, and suggestion, and has *Copy as JSON*, the exact object an agent gets. Selected elements show their stable name with a copy button, so a person can hand an agent "this face" in its own terms.
- **Command search** (`S`) lists the same commands MCP exposes.

## Tokens

All colours are re_ui 0.38.1 dark-theme values (resolved through `color_table.ron`) unless marked *proposal*.

| Token | Value | re_ui source | Use |
|---|---|---|---|
| canvas | `#141517` at the top to `#2a2c30` at the bottom | Fusion's dark theme (*changed*: Trevin, 2026-11-09, then darkened by him the same day; was Gray.0 `#000000`, `viewport_background`) | the viewport behind the part |
| bar / panel | `#0d0d0d` | Gray.100, `top_bar_color`, `panel_bg_color` | app bar, toolbar, side panels |
| bottom bar | `#171717` | Gray.150, `bottom_bar_color` | timeline, status |
| floating / field | `#212121` | Gray.200, `floating_color`, `text_edit_bg_color` | menus, dialogs, inputs, nav bar |
| hover | `#272626` | Gray.250, `list_item_hovered_bg` | rows; also 1 px panel borders |
| widget | `#2c2b2b` | Gray.300, `widget_inactive_bg_fill` | buttons, toolbar hover |
| stroke strong | `#525151` | Gray.350 | key caps, glyph borders |
| text subdued | `#939090` | Gray.550, `text_subdued` | labels, hints (6.4:1 on bar) |
| text | `#cfcfcf` | Gray.750, `text_default` | body |
| text strong | `#ffffff` | Gray.1000, `text_strong` | titles, values that matter |
| selection | `#186add` | Blue.500, `selection_bg_fill` | selected rows, active tool, viewport selection tint |
| on selection | `#f0f2ff` | Blue.900 | text on selection (4.6:1) |
| focus ring | `#4676ff` | Blue.525 (*proposal*: re_ui's Blue.400 `#004bc2` is ~2.5:1 on black) | keyboard focus |
| error fill | `#ab0116` | `error_fg_color` | badges, error marks' fills |
| error text | `#ff3865` | Red.550 (*proposal*: `#ab0116` is too dark for text on black) | error text and icons |
| warning | `#ff7a0c` | `warn_fg_color` | blocked features, warnings |
| alert warning | `#df7700` @ 18%, text `#ffd28a` | `alert_warning` | conflict banner |
| success | `#00da7e` | Green.700 | "Rebuilt", ready dots |
| axes X/Y/Z | `#ff6981` `#00b266` `#7a95ff` | `axis_color_x/y/z` | grid axes, triad, cube stubs |
| changed outside | `#b780ff` | Purple.600 (*proposal*) | agent/other-program changes |
| primary button | fill `#e0dfdf`, text `#272626` | `button_primary` | OK, Create, New part |

**Sketch definition states** (SolidWorks' meaning, dark-theme values): under defined `#7a95ff` (Blue.600), fully defined `#eeeeed` (Gray.900, SolidWorks' "black" on a dark canvas), over defined and unsolvable `#ff3865`, invalid `#f2c94c` (*proposal*), dangling `#b5b84a` (*proposal*), driven dimension `#827f7f` (Gray.500). Construction is dashed in its state's colour.

**Viewport**: body `#b9c0ca` under `re_renderer`'s `simple_lighting` (ambient 0.2, lights at (1,2,3) and 0.5×(−1,−3,−5), taken in view space as §10's fixed camera implies); edges `#101010` 1.5 pt; hover: white tint 28% and 3 pt white edges; selection: Blue tint 55% and 3.5 pt `#5b95ff` edges; a feature's faces on hover: Blue.800 tint 40%; candidates: `#ff7a0c`. Grid Gray `#3a3939`/`#646363` at 10/50 mm, fading out by 200 mm.

**Type**: Inter Medium only (egui has no synthetic bold; emphasis is colour). Body 12/16, −0.15 tracking; section headers 11 uppercase; titles 13; monospace 11 only for IDs and element names (*proposal*: a second font, see questions).

**Spacing**: top bar 30 (28 + 2 for traffic lights); title rows 24; list rows 24; tree indent 18; toolbar tabs 24 + panels 52; timeline 40; status 24; panel padding 12; item spacing 8; small radius 4, normal 6; toolbar buttons 30 with 20 px icons; key caps 16 high.

## egui mapping

| Part | egui / egui_tiles / re_renderer |
|---|---|
| App bar | `TopBottomPanel::top`, height 30; macOS `ViewportBuilder::with_fullsize_content_view(true)` + `with_title_shown(false)`, left inset for the traffic lights (as Rerun's top bar). Tabs: `selectable_label`s in a horizontal `ScrollArea`; the close `×` shown on hover/active |
| Toolbar | `TopBottomPanel::top`; tabs row of `selectable_label`s; each panel a `ui.vertical` with a row of `ImageButton`s (SVG icons) and a small `menu_button` label ("CREATE ▾"). Finish Sketch: a `Button` with `fill(blue)` right-aligned |
| Browser | `SidePanel::left` (resizable, collapsible to a 28 px strip) or an `egui_tiles` pane labelled for accessibility; rows from `CollapsingState` + a custom row painter (caret, eye `ImageButton`, icon, label, right-aligned meta), 24 px, hover/selected fills from tokens |
| Viewport | `CentralPanel` with an `egui_wgpu::CallbackTrait` paint callback into `re_renderer` (docs/study/viewport.md); everything drawn over it (triad, Select Other highlight, sketch, dimensions, glyphs, the distance arrow, box select) uses `ui.painter()` in screen space, as the prototype's SVG overlay does |
| View cube | Either a second small `re_renderer` view in the corner, or painter-drawn: six projected quads with text, hit-tested in 2D. Home and ▾ are small buttons beside it |
| Navigation bar | A scope over the canvas at its bottom centre (`viewport::navigation_bar`), painted as `.nav-bar` is (floating fill, a Gray.250 border, 6 radius, the `0 4px 14px` shadow), its buttons the app bar's `.ab-btn`, 26 wide (at least) by 24 high (`bar::ButtonStyle::NAVIGATION_BAR`), and Display settings' menu an egui popup above it |
| Banners | A `Frame` at the top of the central panel's `ui` (an `Area` anchored top within the canvas rect, right margin past the cube); buttons inline |
| Properties panel | `SidePanel::right` (resizable) or an `egui_tiles` pane; rows as `re_ui`'s `PropertyContent` pattern: `egui::Grid` with two columns, label `weak`, value strong |
| Feature dialog | Same right panel; `DragValue` or `TextEdit::singleline` with a unit suffix and red stroke when `parse` fails; selection boxes as framed rows with a blue left stroke when active; a bottom row (`TopBottomPanel::bottom` inside the side panel) with Cancel and OK |
| Error card | `Frame` with `alert_error` fill, an icon, a code chip (`RichText::monospace`), a `Grid` for elements/parameter, and buttons; candidates as rows whose `hovered()` sets the viewport's highlight |
| Timeline | `TopBottomPanel::bottom` at 40; a horizontal `ScrollArea` of 30 px icon buttons; marks painted at the icon's corner; the spinner is a painted arc (`ctx.request_repaint` only while a step runs); the rollback bar a thin `Sense::drag` rect; drag-to-reorder via `dnd_drag_source`/`dnd_drop_zone` |
| Status bar | `TopBottomPanel::bottom` at 24; labels, a 70 px `ProgressBar`, small buttons |
| Menus | `Response::context_menu` and `menu_button`; Select Other as a context menu whose rows set the hover highlight; Tab/wheel handled by `ctx.input` while it's open |
| Modals | `egui::Modal` (backdrop `#000000CC`, `modal_backdrop_color`) for the typed Open and Save As (the native panels' fallbacks), Close, over-define, What's Wrong |
| Shortcut sheet | `egui::Modal` with a `TextEdit` filter and three `columns` |
| Command search | An `Area` anchored top centre with a `TextEdit` and a list; arrows/Enter via `ctx.input` |
| Tooltips | `on_hover_ui` with a title, key caps, one-line description (egui's 0.5 s delay) |
| Toasts | An `Area` anchored bottom-right of the canvas, faded by `ctx.animate_value_with_time` (*as built*: each shown whole at once and faded out over the last egui `animation_time` of its time, by its own age, `crate::toast`) |
| Key caps | Painted `Frame`s (Gray.250 fill, Gray.350 stroke, 3 radius); `Modifiers::COMMAND` renders ⌘ on macOS and Ctrl elsewhere |
| Focus | egui's focus ring set to Blue.525 1 px plus a 2 px halo (`focus_halo_stroke`), focus order left to right, top to bottom: app bar, toolbar, browser, canvas, properties, timeline, status |

Nothing uses blur, gradients, or animation beyond a 200 ms view transition (egui `animate_value`; *as built*, eased by the prototype's quadratic in-out on egui's clock, `crate::transition`, as `animate_value` eases one number linearly), the step spinner, and toasts; `prefers-reduced-motion` turns the transitions off (*as built*: egui's `animation_time` at 0 does, the app having no such setting yet).

## Keyboard

The sheet (`?`) is generated from the same command registry as menus, tooltips and search, so a shortcut is never documented in one place and different in another. Highlights:

- File: ⌘N, ⌘O, ⌘S, ⇧⌘S, ⌘W. Edit: ⌘Z, ⇧⌘Z / Ctrl+Y, F2, Del, S (search).
- Rebuild: ⌘B (rebuild / resume), ⇧⌘B (everything), ⌘R (reload: the file read again, then everything rebuilt; it asks first if it would drop unsaved edits, drops nothing when the file is gone from disk, only rebuilds an untitled part, and is refused while a dialog is open (finish or cancel it first); Trevin's ask, 2026-11-09), Esc (stop).
- View: F6 fit, Home, ⌘1–⌘7 standard views (SolidWorks' numbering), ⌘8 Look At; Shift+middle orbit, middle pan, wheel zoom. Look At turns the view square to the sketch in sketch mode (its x across, its y up), and otherwise to the one flat face selected (from its outside, +z up, or +y for a face along z, as the standard views have it); with neither, it says "Look At: select a flat face first." In sketch mode, F6, Home, the standard views and Look At take the sketch's geometry in with the bodies, and fit them clear of the sketch bar and the palette (the M5.12 slice's finding, docs/walkthrough/m5.md, 2026-11-09). Outside it, they take each shown sketch in with the bodies, as Fusion's Fit takes every object shown; the origin planes, a fixed 50 mm, are left out.
- Selection (outside sketches): X faces, E edges, V vertices, H hide/show, Esc clears. A click on the timeline's empty space clears it too, and ⌘/Ctrl-click on a selected timeline item or browser row takes its feature out (Trevin's ask, 2026-11-09).
- Sketch: L line, R rectangle, C circle, A arc, P point, T trim, D Smart Dimension, X construction, hold ⌘/Ctrl for no relations, ⌘↵ Finish Sketch.
- Dialogs: ↵ OK, Esc Cancel.
- Start page: ↑ ↓ move along Recent, ↵ opens the row focused (as built: docs/design/m5.0-app.md, section 8, *The start page*).
- **Esc does the nearest thing first** (§3): ends a drag, then a sketch tool's chain, then the tool, then stops a dialog's preview, then cancels the dialog, then clears the selection, then stops the rebuild.

## Proposals beyond M5.0 (each needs a yes or no)

1. **Purple "changed outside" marks and the field-level summary** in the reload banner. The app can diff two `timeline` answers for added/removed features, but "radius 5 → 3 mm" needs either a per-feature content hash in `timeline` or a core diff command (the `textconv` driver already has the reading).
2. **Restore my version** after an automatic reload: keep the pre-reload document as one undoable step. Today a reload clears undo.
3. **Copy as JSON** on errors and **Copy name** on elements (agent hand-off).
4. **Hover-to-highlight between timeline and canvas** (Onshape), driven by the element map's makers.
5. **The rollback bar** (out of M5 per §8; built here because the brief asked for it).
6. **Command search** on `S` (Fusion's toolbox, SolidWorks' S key) listing the MCP commands.
7. **Home tab start page** with *Copy MCP config*.

## Open questions for Trevin

1. **Start page or blank canvas** for no document? Recommended: start page (above). The blank canvas stays as the empty-part look.
2. **F6 is claimed twice** in M5.0: §8 makes it Fit (Fusion), §9 makes it "filters on/off" (SolidWorks). The prototype gives F6 to Fit and leaves the filter toggle to the SELECT panel. Agree?
3. **V is claimed twice**: §8 "V toggles the selection's visibility" (Fusion) and §9 "V filters vertices" (SolidWorks). The prototype keeps V for vertices and moves hide/show to **H**. Agree?
4. **Ctrl+Q** (SolidWorks' forced rebuild) quits on macOS. The prototype uses ⇧⌘B / Ctrl+Shift+B on every platform. Agree?
5. **Error red and focus blue**: re_ui's `#ab0116` and Blue.400 fail contrast as text and focus rings on black. Use Red.550 for error text and Blue.525 for focus, keeping `#ab0116` for fills?
6. **Two colours re_ui lacks**: invalid yellow and dangling olive. Fine as constants in `theme.rs`? (The purple "changed outside" was a third, until Trevin's change of 2026-11-09 gave it the info tone.)
7. **Under-defined blue vs selection blue** in sketches: both blue. The prototype marks a picked sketch entity with a wider halo and white stroke. Or use SolidWorks' green for selected sketch entities?
8. **A monospace font** for IDs and element names (`p0000001.pad.Face(…)`): the toolkit study allows one "when something needs one". Which (JetBrains Mono, IBM Plex Mono, both OFL), or Inter with tabular figures only?
9. **Icons**: SVG through `egui_extras`' `svg` loader (resvg, offline) or painted by Silico's own code? The set here is 70 simple 20×20 strokes either way.
10. **Docked browser** instead of Fusion's floating one over the canvas. Agree?
11. **A permanent properties panel** (296 px) when no dialog is open. Fusion has none; it's where errors, measures and names live here. Keep it (collapsible)?
12. **Lighting** (§10's veto line): with `simple_lighting` fixed to the camera, faces turned away read as dark as 0.2 (see the upright's outer face from the back). Acceptable, or raise the ambient?
13. ~~**New part**: the prototype's own dialog (name + folder, path shown) or the system's save panel (`rfd`)? Both satisfy open item 30.~~ *Settled by Trevin's decision (2026-11-01), which overturns open item 30:* New asks nothing, opening an "Untitled" part at once; its first Save, and every Save As, opens the system's save panel (`rfd`). The prototype's New dialog is gone.
14. **Timeline labels**: icons only (Fusion), names on hover. Add an option to show names under the icons?

## Files

- `index.html`: the shell. `styles.css`: tokens and components.
- `js/app.js`: state, the stand-in model (health, problems, rebuild, undo), and every panel's render.
- `js/interact.js`: actions, keyboard and the Esc chain, viewport hooks, menus, Select Other, agents' edits, the prototype's states.
- `js/sketch.js`: sketch mode (states, glyphs, dimensions, Modify box, line tool with inference; selection, Driven, Unjoin, and Measure on Bracket profile).
- `js/patterns.js`: the plate (docs/design/m6.0-patterns.md section 2.2) and its stand-in core, the pattern and mirror dialogs, and the instances in the canvas.
- `js/shellhole.js`: the enclosure and its stand-in core (a shell of the box, holes at a sketch's points), `hole_sizes`' tables, the Shell and Hole dialogs, the hole's positions in sketch mode, and their arrows and marks in the canvas.
- `js/planes.js`: construction planes: their stand-in core (each method's n and d, docs/ports/construction-planes.md §7.3, and its refusals), the Construction Geometry dialog, the planes, their names, and the dialog's arrows in the canvas, and the browser's Construction folder.
- `js/forms.js`: the draft's, sweep's, loft's, and coil's samples (the tray, the pipe bend, the transition, the spring), their stand-in cores (each refusal in its port note's words), their dialogs, and their marks in the canvas (the pull's arrow, the coil's axes and arrow, the loft's order).
- `js/viewport.js`: three.js stand-in for `re_renderer` (lighting, edges in points, picking, view cube, triad, Fusion navigation).
- `js/geometry.js`: the bracket from §7, the plate, and the enclosure, face by face, with element names (a copy's in scheme 6's form; a shell's and a hole's in schemes 7's and 8's). `js/icons.js`: the icon set.
- `vendor/three.min.js` (MIT), `fonts/Inter-Medium.otf` (OFL, copied from re_ui 0.38.1, `OFL.txt` beside it).

Prototype limits: only `bracket.silico` and `plate-with-holes.silico` are modelled (the plate without its chamfer; its stand-in core cuts a hole that crosses the plate's edge but doesn't draw it, draws no copies turned about an axis that isn't vertical (their state is `null`, a ? in the marks' chip), and doesn't draw a whole body's copies); sketch mode selects, measures, and unjoins in Bracket profile only, deletes only the 5 mm and added dimensions, and unjoins one end at a time; element names are illustrative, in Silico's form; in a browser ⌘N, ⌘W and ⌘1–8 belong to the browser, so use the menus and the view cube for those; Alt-drag also orbits, for trackpads.

## Approval (2026-11-01)

Trevin: "looks good, build it". The open questions are taken as recommended above: a start page for no document; F6 Fit; H hide/show; ⇧⌘B full rebuild; brighter error red and focus blue for text; the halo for selected sketch entities; the three extra colours as theme.rs constants. The rest go to the port PRs' judgement under these defaults. The proposals that need core changes (a per-feature change summary, "Restore my version" across a reload) are designed separately before they're built.

## Changes since approval

**The canvas (Trevin, 2026-11-09).** "The background of the part shouldn't be pitch black, it looks like the void." The canvas is Fusion's dark-theme canvas instead of Gray.0: a vertical gradient, soft charcoal `#141517` along its top to a lighter `#2a2c30` along its bottom (styles.css's `--canvas-top` and `--canvas-bottom`), the dark UI around it and the grey part still standing out. Trevin darkened it the same day, after seeing it in the app: the first values, `#1e1f22` to `#3a3c41`, were "too light". The WebGL canvas is cleared transparent over it (viewport.js's `setClearColor(0x000000, 0)`, for the viewport and the start page's thumbnails), as the app paints the gradient with egui's painter under `re_renderer`'s frame, which has no background of its own there. The values are theme.rs's `VIEWPORT_BG_TOP` and `VIEWPORT_BG_BOTTOM`, one constant each, to be adjusted from a screenshot. Agents' renders (`render`'s PNGs) keep their own flat light grey: they're read for the part, not the app's look.

**The ground grid (Main, 2026-11-09).** The app paints the prototype's `buildGrid` (a line every 10 mm across the XY plane out to 200 mm, each 50 mm's stronger, each 20 mm segment's ends faded by their distance from the origin, and the X, Y, and Z axes) with egui's painter under `re_renderer`'s frame, between the canvas's gradient and the bodies, each line projected by the renderer's own projection. That's a deliberate difference from the prototype, which draws the grid in the scene, depth-tested: there its lines show over a body's part below z = 0, and over its bottom seen from below; in the app a body hides the grid wherever the body is drawn, below z = 0 or seen from below. The grid never covers a body, and is never in the picking layer, so it can't take a click meant for a face. Its offsets below the plane (the lines at z = −0.05, the axes at −0.04), which kept its depth-tested lines off the origin planes, have nothing to do there, and the app draws it at z = 0. Its fade runs along each segment on the screen, where the prototype's WebGL runs it along the line: the same seen square on, a little nearer the far end's alpha on a segment cut near the eye in a view grazing the plane. As in the prototype, it's on at first, the navigation bar's Grid shows and hides it, and a sketch open hides it (sketch.js). The display menu's *Ground grid* item, built with that menu (the prototype audit's item 11), shows and hides it too. In the app it's `crate::grid`.

**The origin planes (Worker 3, 2026-11-15; audit item 17).** The app draws the prototype's `buildPlanes` (`crates/silico-app/src/planes.rs`): XY, XZ, and YZ each the square from (−4, −4) to (46, 46) in its own (U, V), filled `#9f9f9f` at 0.08, outlined `#9f9f9f` at 0.6 one point wide, a plane hovered filled `#186add` at 0.32 and outlined `#4676ff` (theme.rs's `VIEWPORT_PLANE_*`). Unlike the ground grid, they're drawn by `re_renderer` among the bodies (`silico_render::render::Plane`, `Frame::planes`), depth-tested as the prototype's are:
- *The fill* is a mesh, unlit, its alpha in its material, so `re_renderer` draws it in its transparent phase: after every opaque face, tested against their depth and writing none, from both sides, as `MeshBasicMaterial({ transparent, side: DoubleSide, depthWrite: false })` is. A body in front of a plane hides it; a plane in front of a body tints it and hides nothing. One difference: `re_renderer` draws its lines (edges, sketch curves, the planes' outlines) before its transparent meshes and writes no depth for them, so the fill tints an edge behind it (as the prototype) but also the half of a silhouette edge's stroke beyond its faces in front of it, a sketch's curve clear of every face, and the inner half of its own outline. An edge in front of a plane lies on the faces it bounds, whose depth keeps the fill off it.
- *The outline* is a closed line strip, placed and moved toward the eye as a shown sketch's curves are (#449), alpha blended at its 0.6.
- *Neither is in the picking layer.* `re_renderer` draws every mesh and line into it with depth, whatever its ID, which would cover the faces and edges behind a plane from a pick (a sketch's curves cover what's under their stroke). So each is `re_renderer`'s own draw data wrapped so its renderer draws every phase but the picking layer's (`render/planes.rs`, `Unpicked`): a frame's picking is the same with planes as without, pixel for pixel, and a plane takes no click.

Which show is one rule for every way a plane shows. Each plane's eye shows it; they open hidden, as the prototype's `vis.planes` and Fusion's and SolidWorks' origin planes do (m5.0-app.md's "everything shows" otherwise). The Origin folder's eye is the planes', as the prototype's folder row's: open while any shows, and a click shows all three if none shows, else hides them all; its label is "Show origin planes" or "Hide origin planes", apart from the origin point's row, also named Origin. The app's origin point and axes keep their own eyes, and draw nothing yet. The origin's rows aren't faded with their eyes closed, as the prototype's plane rows aren't. A plane's browser row under the pointer draws it hovered, eye open or not: the prototype's `planeRow` lights the plane its row selects, but the app's origin rows don't select, so the pointer lights it, as a timeline item hovered lights its faces (#485). Create Sketch's pick (from the toolbar, CREATE's drop-down, the canvas's menu, or the empty part's hint) shows all three, the one under the pointer lit, or else the one whose browser row is: the prototype's `startPickPlane` (`crate::plane_pick`). A plane its eye shows is in the reach the view is clamped by, as a shown sketch's curves are, so a view zoomed in past what it allows is raised to it; one shown for a moment (its row hovered, Create Sketch's pick on) never moves the view, and is drawn only if the view as it is holds it. Each fill colour's square is uploaded once and placed for each plane by its transform, as a body's faces are. The planes are the prototype's fixed 50 mm whatever the model's size; Fusion and SolidWorks size theirs to the model, a later change.

## Under review: patterns and mirror, and three sketch items (2026-11-25)

Choices pre-decided by Fable for Trevin's approval, 2026-12-01; M2 settled by Trevin, 2026-12-01: two selections.

Drawn for Trevin's approval before M6.6 and M6.7 port the dialogs and the canvas's instances, and before the M5 port picks up the three sketch items it stopped on. Prototype states 8 to 9f show them. The m6.0 design's text is approved; what it leaves to the prototype is listed below, item by item, as **choices**. Fable read the PR, its screenshots, m6.0 (sections 4, 7, and 12), m5.0-app.md, fusion.md, solidworks.md, smart-dimension.md, and the app as built (dialog.rs, arrow.rs, panes.rs, theme.rs, tab.rs, warnings.rs), and decided each: of the 40, 29 are kept as drawn and 11 are changed, and the prototype now draws the changes. M2 is counted among the kept, since keeping it is what Fable recommends, but it's Trevin's to settle (*For Trevin: M2*, below). Each choice gives its decision and its basis.

### Patterns and mirror (M6.6, M6.7; docs/design/m6.0-patterns.md section 7)

The plate of the m6.0 design (section 2.2) is a second part: Home › Recent, or Samples, › *plate-with-holes.silico*, with its notch and mirror, corner holes (3 × 2), boss, and boss holes (4 round Z). Its chamfer is left out of the stand-in.

- **Reaching them:** CREATE ▾ holds *Pattern* (Rectangular Pattern, Circular Pattern) and *Mirror* (fusion.md, *Patterns and mirror*; m6.0 section 7, *The commands*), and the CREATE row has a button for each. Each adds its pattern at the timeline's end.
- **The dialogs** dock at the right as Pad's do: Name, INPUTS, PREVIEW with its status line and the step's cards, then Cancel and OK. Esc stops a running preview, then cancels (solidworks.md, §5). OK is off until the boxes the type needs are filled. Edit Feature (double-click in the timeline, or the feature's menu) opens on the feature's values. Rows, labels, and order are section 7's tables: Rectangular (Type, Object Type, Objects, Axis 1, Axis 2, Distribution, Quantity and Distance for each axis, Suppression), Circular (Type, Object Type, Objects, Axis, Distribution Full/Partial/Spacing, Quantity, Angle for Partial and Spacing, Suppression), and Mirror (Object Type, Objects, Mirror Plane).
- **Picks:** a feature in the timeline or the browser, or one of its faces in the canvas, goes into Objects (a face takes the feature its name begins with), a face only while Objects is the active box. X, Y, and Z under Origin, or an edge or a flat face, go into an axis; XY, XZ, and YZ, or a flat face, into Mirror Plane. One box is always active, and where a pick goes is P8's rule. What can't go in is refused in a toast that says why: a pattern, fillet, or sketch as an object (with "pick its original, or set Object Type to Bodies" for a pattern), a circle as a linear direction, a feature after the pattern, an object already in Objects, or a pick for a full box that isn't active. Two directions along one line get the gate's card (m6.0 section 4.2, "…directions are parallel…").
- **The canvas:** flip arrows from the original's anchor along each direction, numbered 1 and 2 (a circular pattern's axis dash-dotted and its sense as an arrow tagged ↻), each flipped by a click; the mirror plane as a dashed 50 mm square. With Suppression checked, a box at each instance's anchor, the original none, cleared to skip it. A copy that changes nothing has an orange ⚠ at its anchor, and one apart from the base a red mark. Each box, ring, and mark carries its instance's index in a small dark tag. Their cards are the step's own words (m6.0 sections 4.2 and 4.3): `instances_changed_nothing` as a warning with *Skip them*, and `kernel_failed` when every copy changes nothing or a copy is off the base.
- **The timeline and the browser:** each pattern is a timeline item with its type's icon, an orange badge for a warning and a red one for an error. A pattern has no browser row of its own; Body1's row carries the warning's mark. Selecting it shows its parameters (Objects, each axis, Instances, Skipped, and how many did nothing), its cards, and its health, "Built, with a warning" where it warns.
- **Copies:** a copy's face selected shows, between its measures and its name, COPY: the instance as its name writes it (`C2,1 · (2, 1)`), the pattern that copied it, and the original.

**Choices:**

- P1. The CREATE row gains Rectangular Pattern, Circular Pattern, and Mirror buttons, in the drop-down's order.
  **Changed:** Circular Pattern gets a row button too, between Rectangular Pattern and Mirror (as drawn before, it was in the drop-down only, Fusion showing its last-used pattern there). *Basis:* the prototype gives every command in CREATE ▾ and MODIFY ▾ its row button (Pad to Groove, Fillet to Intersect); as drawn, no button lit while Circular's dialog was open (8c), where 8a and 8d light theirs. fusion.md records no last-used pattern button, and the prototype doesn't do that either.
- P2. CREATE ▾ shows Pattern as a group head over its two commands, as MODIFY ▾ shows Combine, not as a fly-out.
  **Kept.** *Basis:* the prototype's MODIFY ▾ Combine head (approved). Fusion's is a fly-out (fusion.md, *Patterns and mirror*); the approved prototype already took the head in its place.
- P3. One Distribution row, then an AXIS 1 and an AXIS 2 section, each with its Quantity and Distance. A pattern whose directions differ in form shows Distribution in each section.
  **Kept.** *Basis:* m6.0 §7's table: one row for both axes, as Fusion's, and one for each axis where an agent's pattern differs. The section heads are the prototype's.
- P4. Axis 2 is optional. With it empty, its section is marked "left out" and its fields are off; a Quantity of 1 leaves it out too.
  **Kept.** *Basis:* m6.0 §7, *Quantity*: Axis 2's Quantity of 1 leaves direction 2 out, Fusion's tip (fusion.md).
- P5. Flip is a button beside each axis box (blue while reversed), as well as the canvas's arrow.
  **Kept.** *Basis:* m6.0 §7 ("a selection box each, with a flip arrow"); SolidWorks' Reverse Direction for each direction (solidworks.md §5, *Patterns and mirror*); Fusion's arrow that flips (fusion.md, *Feature dialogs*).
- P6. New icons: four squares, the first filled (Rectangular); dots on a ring (Circular); a dashed line between two mirrored shapes (Mirror).
  **Kept.** *Basis:* the prototype's icon set: 20 × 20 strokes, none of Autodesk's art (fusion.md's opening rule). They read at toolbar and timeline size in 8 and 8a.
- P7. In Edit Feature, Type is shown locked (a padlock), its tooltip saying why.
  **Kept.** *Basis:* m6.0 open decision 7(a): Type is fixed in Edit Feature. The app's rule that a control that can't act is shown off, with its reason in its tooltip.
- P8. Where a pick goes. The boxes in order are Objects, then Axis 1 and Axis 2 (or Axis, or Mirror Plane).
  1. A dialog opens with the first empty box in that order active, else Objects. One box is always active (lit). So 8a opens with Objects lit, and a pattern of one direction opens with Axis 2 lit.
  2. A pick that fits the active box goes into it. Objects takes a feature in, or out if it's already there (P9). A box of one takes the pick in place of what it held.
  3. Objects fits a feature picked in the timeline or the browser whichever box is active, and a face only while Objects is the active box. The other boxes fit what they fit before.
  4. A pick that doesn't fit the active box goes into the first other box it fits, but only if that box gains by it: Objects, if the feature isn't in it yet; an axis box or Mirror Plane, if it's empty.
  5. Otherwise it's refused in a toast, and nothing changes. For an object already there: "Corner hole is already in Objects. Click Objects, then it, to take it out." For a full box of one: "Axis 1 holds X axis. Click Axis 1, then pick, to change it." What fits no box keeps the toasts it had.
  6. After an object is added while Axis 1 (or Axis, or Mirror Plane) is empty, that box becomes active. After a box of one is filled, the first empty box becomes active; if none is empty, the box just filled stays active. Taking an object out, and clearing a box, work as they did (a box cleared by its × becomes the active one).
  7. The canvas lights under the pointer whatever any box of the dialog takes, not only the active box's kind.

  **Changed** (as drawn before, a pick went into the active box if it fitted, else the first empty box it fitted; no box was active after an axis or a plane was picked, or when Edit Feature opened, so a face picked then replaced Axis 1 or the mirror plane). *Basis:* the app as built (dialog.rs): Combine's active box is "the first left empty, if one is, else the first", a pick replaces what a box of one holds, and "then the first box left empty is the active one". Both helps are silent (solidworks.md, *Not covered*).
- P9. Picking an object already in Objects takes it out, while Objects is the active box; each chip also has a ×.
  **Kept, while Objects is the active box (P8).** *Basis:* as built, a box of names toggles an element on each click "while it's the active box" (dialog.rs, after solidworks.md §5). The chip's × is the Pad's Profile box's.
- P10. Suppression's boxes stand at the `pattern` read's anchors, on the original's sketch plane, so under a hole's top in the view shown. Each is the palette's checkbox (13 points, Gray.350 on Gray.150, blue with its tick when on), with its index under it in a small dark tag: a rect 13 high and 6 points a character plus 6 wide, radius 3, `#212121` at 0.9, its top 3 points under the box, the index in JetBrains Mono 10, `#cfcfcf`, centred.
  **Changed:** the boxes stay as drawn; each index is drawn in a small dark tag, not as bare grey text. *Basis:* Fusion's Suppression (fusion.md); the anchor is m6.0 §7's. The bare label was `#939090` on the body's `#b9c0ca`, about 1.7 to 1, and could hardly be read in 8a, 8c, and 8h. This note holds its own text to 4.6 to 1 and up.
- P11. Without Suppression, a skipped instance shows a dashed ring (radius 4.5, `#939090`, 1.2 wide, dashed 2 2) on a dark disc (radius 7, `#212121` at 0.85). The marks show while the pattern's dialog is open, or while the pattern is selected or hovered in the timeline. Every box, ring, and mark carries its index tag (P10) whenever it shows, not only in the dialog; a mirror's mark has none, since a mirror has one instance.
  **Changed:** when they show stays as drawn. The ring gets a dark disc under it; every box, ring, and mark carries its index tag whenever it shows; a mirror's mark has none. *Basis:* m6.0 §7 (the marks); the prototype's hover linking. The ring was `#9f9f9f` on the body, about 1.4 to 1. In 8f the card names instances 3 and 3,1, and the canvas's two marks didn't say which is which.
- P12. A state of `null` (the stand-in's turn about a non-vertical axis) shows a ? in the marks' 16-point chip (radius 3, `#212121`, outlined `#525151`; the ? `#939090`, 11, centred), with its index tag.
  **Changed:** the ? is drawn in the marks' chip, not bare. *Basis:* m6.0 §12, decision 5: `null` is a step that gave no verdict, so the app shows it too, not only the stand-in. Bare, it had the label's 1.7 to 1.
- P13. The flip arrows are 48 points long in the focus blue, with a numbered tag; their stroke and head are the Pad arrow's (2.5 wide, head 12 by 6). The mirror plane is a translucent square in the selection blue, 50 mm on a side, the origin planes' side, centred where the original's anchor falls on it; in the app it's drawn as an origin plane is, among the bodies and never picked (planes.rs).
  **Changed:** the arrows keep their 48 points and tags, and take the Pad arrow's stroke and head; the plane keeps its colours and becomes a 50 mm square. *Basis:* the app's one arrow (theme.rs: 2.5 wide, head 12 by 6; arrow.rs draws Pad's flip arrow "as the distance arrow is"). The plane as drawn was 72 by 36 mm, fitted by hand to the plate; the origin planes' fixed 50 mm (*The origin planes*, above) is the one size the design has.
- P14. The status line counts instances with the original, and skips ("6 instances, 1 skipped, the original counted"); a mirror's says "The original and its mirror image".
  **Kept.** *Basis:* SolidWorks' count includes the original (solidworks.md §5); the same words as the Properties pane's Instances row.
- P15. *Skip them* is on the warning's card in the dialog (it changes the draft) and on the selected pattern's card (one undo step, "Corner holes: skip 3; 3,1"). It's on the off-base error's card too, whose suggestion is also "add them to skip"; section 7 offers it for the warning only.
  **Kept.** *Basis:* m6.0 §4.2: that error's suggestion is also "add them to skip". The prototype's cards carry a button that does what their suggestion says (*Make it driven*, a candidate's *Use*). m6.0 §7 gains a line with the port.
- P16. A pattern has no browser row (Fusion's browser groups objects, not features); its warning is an orange timeline badge, as a blocked feature's is, and Body1's row carries the warning's mark (its tooltip the warning's title).
  **Changed:** both stay; Body1's row also carries the warning's mark. *Basis:* Fusion's browser groups objects, not features (fusion.md, *The browser*). As built, a body's row is marked for an error or a warning in its chain (panes.rs), as SolidWorks marks the parent of a warning (solidworks.md §5). In 8f and 8h the row was bare.
- P17. The UI names kinds in Fusion's words ("Rectangular pattern"); `linear_pattern` and `polar_pattern` appear only in names, codes, and messages, which are the core's.
  **Kept.** *Basis:* m6.0 open decision 7(a): Fusion's three commands. *Agents as equal clients*, above: a card carries the core's words, so `linear_pattern` in a message is right.
- P18. First values stay FreeCAD 1.1.3's, 2 over 100 mm and 3 over 360° (m6.0 section 7, decision 13). On the 100 mm plate, 2 over 100 mm along X puts a corner hole's only copy off the plate, so the whole pattern fails as removing nothing (state 8b); with Quantity 3, one copy of two cuts nothing and warns (8h). No source offers better values; a first distance taken from the part's size would be a guess, so it isn't proposed.
  **Kept.** *Basis:* m6.0 §7, *First values*, and §12, decision 13; M5.0's rule (FreeCAD where both helps are silent). No source gives others, and a value from the part's size would be a guess. A new pattern at these values opens on an error on any part under 100 mm (8b); they're two constants if Trevin would rather have others.
- P19. New features are named by type and count, "Rectangular Pattern2", "Circular Pattern1", "Mirror2".
  **Kept.** *Basis:* as built, Create Sketch names Sketch1, Sketch2 by count (tab.rs, "SolidWorks' and Fusion's names").
- P20. With Object Type Bodies, Objects holds Body1 at once, the part's one body.
  **Kept.** *Basis:* Fusion's Extrude takes a sketch's one profile at once (fusion.md, *Feature dialogs*); m6.0 §7, "Bodies takes one body".
- P21. A new pattern joins the timeline, selected, once its required boxes are filled: before that nothing is previewed and the status line says what's missing.
  **Kept.** *Basis:* as built, a new fillet is added once its box holds edges (dialog.rs). m6.0 §7: a row to fill keeps OK off.

### Sketch: a driven dimension made driving again (state 9a, 9b)

With no tool on, a dimension's label is picked as a curve is: a click selects it, drawn white over the selection's halo. Its right-click menu, headed with its ID (`Dimension ka00000d · driven`), has *Driven* with a tick, *Edit value…* (off while driven), and *Delete*. The Properties pane shows its value, "(55 mm) · measured" while driven, what it measures, a *Driven* checkbox, and Delete. Clearing Driven makes it drive at once where nothing else defines that length. Where the sketch is already defined there, the over-define prompt asks the reverse: *Keep it driven* (1, or Esc) or *Make it driving* (2), which leaves the sketch over defined and red. To see it drive: select the 5 mm dimension, Delete, then clear Driven on (55); the sketch is fully defined again.

Sources: SolidWorks toggles *Driven* from a sketch dimension's right-click menu and the Dimension PropertyManager's *Other › Options › Driven* checkbox, and asks whether to make a dimension driven when it would over-define (solidworks.md, §2, the first added with this note). Fusion toggles a driven dimension from the right-click menu (fusion.md, *Sketch mode*). The look is the prototype's: its menus, checkbox, and prompt.

**Choices:**

- D1. The menu item is SolidWorks' *Driven* with a tick, not "Toggle Driven".
  **Kept.** *Basis:* solidworks.md §2: the menu has *Driven*, checked while driven. The prototype's menus show a state with a tick (Display settings, the dialogs' drop-downs). fusion.md gives no label for it.
- D2. The reverse prompt has two choices and Esc, where the over-define prompt has three: here Cancel and *Keep it driven* would be the same.
  **Kept.** *Basis:* m5.0 §9: an edit that newly conflicts gets the offer; here its Cancel and its "driven" end in the same document, so they're one. SolidWorks asks the same question (solidworks.md §2).
- D3. Driving again keeps the measured value, so nothing moves.
  **Kept.** *Basis:* SolidWorks' *Driven* is a toggle of what the dimension does, not of its value (solidworks.md §2); SD2 writes the measured value where none is typed.
- D4. A driven dimension's double-click doesn't open the Modify box; a toast says it's driven and how to make it drive.
  **Kept.** *Basis:* SolidWorks: a driven dimension "cannot be modified" (smart-dimension.md §8). The prototype refuses in a toast that says why.
- D5. Dimensions, points, and curves are picked only with no tool on; Smart Dimension keeps its own picks.
  **Kept.** *Basis:* solidworks.md §1: Select is the mode when no command is active.
- D6. Delete (⌫) deletes a selected dimension (`sketch_remove`).
  **Kept.** *Basis:* solidworks.md §4, *Delete, and relations*; as built, sketch mode's Delete is `sketch_remove`.

### Sketch: unjoining an end (states 9c, 9d)

A shared point's right-click menu offers *Unjoin na000003* and *Unjoin na000004*, one for each curve that ends there, hovering each lighting the line that would come away. A line's menu offers *Unjoin this end*, for its end nearest the pointer, hovering it lighting that end. Each menu's head names its point or line by ID in the monospace type. The Properties pane offers the same: a point's ENDS list each curve with Unjoin, and a line's lists its two ends, each with the other curve's ID whole. Unjoining is `sketch_unjoin`: the curve's end becomes a new point at the same place. It's drawn as an open square round the kept point, with an orange ⚠. The detached curve, the kept curve, and their point turn under-defined blue (the detached curve's relations no longer hold the kept point), the sketch gains 2 DOF, the profile's fill goes, and the pane shows `ends_not_joined` as a warning card in the core's words, with *Join them* (`sketch_merge`), *Select pa000004*, and Copy as JSON. Finishing with the profile open leaves Legs failing and what follows it blocked, and the sketch carries the warning in the timeline (m5.0-app.md, M5.1's `timeline`) and in its browser row; Edit Sketch opens it unjoined still.

Sources: SolidWorks' *Detach Segment on Drag* lets a dragged segment's ends come away, deleting no relation (solidworks.md, §3), and a relation is deleted from the entity's PropertyManager (§4, *Delete, and relations*). Fusion draws nothing for a shared end, and parts lines there from the line's right-click menu, *Delete Coincident* (fusion.md, *Sketch mode*, from Autodesk's forum, unofficial). The core's edit and warning are M5.10's (m5.0-app.md section 7, `sketch_unjoin`; `ends_not_joined`).

**Choices:**

- U1. The command is named *Unjoin*, the core's word, rather than Fusion's "Delete Coincident": a shared end is one point in Silico, not a coincidence.
  **Kept.** *Basis:* the core's words (`sketch_unjoin`, `ends_not_joined`), which the card's *Join them* answers. The prototype's commands carry Silico's own words where they're plainer (Pad, Pocket, Union). Fusion's "Delete Coincident" is from a forum, and names a constraint a shared point isn't.
- U2. It's on both menus: a point's, naming the curve that comes away, and a line's, taking the end nearest the pointer. Hovering the line's *Unjoin this end* lights the end it means.
  **Changed:** both stay; hovering the line's *Unjoin this end* lights the end it means. *Basis:* Fusion puts it on the line (fusion.md); the point's items already light their curve. The line's item named its end by ID alone, which nothing in the canvas shows.
- U3. The unjoined pair is drawn as an open square round the kept point, with check's warning glyph beside it, since two points at one place otherwise look like one.
  **Kept.** *Basis:* no source: neither program has two points at one place to draw. It's made of the prototype's own parts (a point's square, the state's colour, check's glyph).
- U4. An unjoin is applied even though it opens the profile (as SD7 applies an edit and lets the sketch say so); the card offers *Join them*. Finished, the sketch's browser row carries the warning's mark.
  **Kept.** *Basis:* m5.0 §7, *The sketch edits*: an unjoin is refused only where its solve is worse than before, and an open profile isn't a solve. SD7 lets the sketch say so.
- U5. *Detach Segment on Drag* isn't designed here: it belongs with the drag's release (`drag_end`), later.
  **Kept.** *Basis:* it belongs with `drag_end` (solidworks.md §3). Nothing drawn here closes it off.
- U6. Sketch mode's Properties pane shows the `ends_not_joined` card, in the core's words, as every card, with Copy as JSON. That reverses the as-built note in m5.0-app.md (*The property panel in sketch mode*), where the pane draws no card for check's warnings, since an unjoin's open end otherwise shows nowhere until Finish.
  **Changed:** the card stays, and reverses the as-built note; its words become the core's, with Copy as JSON, as every card's are (one definition, used by the timeline's warning and the card). *Basis:* *Agents as equal clients*, above: every card shows the structured error. The as-built note left the card out only because the prototype had none. As drawn, the card's message and suggestion were the prototype's own, where What's Wrong shows the core's for the same warning.

### Sketch: Measure (states 9e, 9f)

INSPECT › Measure in sketch mode, or the canvas menu's *Measure*, docks Fusion's Measure dialog at the right: SELECTION 1 and SELECTION 2, each a chip and its measures, then RESULTS, *Clear selection*, and Close (Esc). For a line: Length, Angle to the sketch's x, and Δx, Δz. For a point: its position in the sketch and in the model. For two: points give the Distance and Δ; a point and a line the shortest Distance and Δ; two lines their Angle and the Minimum distance, or for parallel lines 0° and the Distance between them. The canvas draws each result in the focus blue: a dashed line between the closest points with its value, dotted Δ legs, and an arc with its angle. Hovering a result row thickens its drawing, and clicking a number copies it alone. Choosing a sketch tool closes Measure. Without Measure, the selection's measures show in the Properties pane (one member, or two with ⌘/Ctrl), and the status bar gives the common one ("na000004 · Length 45 mm").

Sources: Fusion's Measure dialog: Selection 1, Selection 2, Results, Clear Selection; a result hovered highlights its measurement in the canvas, and a value clicked is copied (fusion.md, *Measure*, added with this note). SolidWorks' Measure: one entity on its own, a point's coordinates, two entities' smallest distance, dX and dY, a click on a selected item removing it and one on empty space clearing, and the status bar's measure of the selection with Measure closed (solidworks.md, §7).

**Choices:**

- M1. Measure docks at the right as every dialog does, not Fusion's floating dialog.
  **Kept.** *Basis:* *Layout*, above: dialogs dock at the right (open item 27, approved).
- M2. Two selections, Fusion's, not SolidWorks' six. A third pick replaces Selection 2.
  **Kept as drawn: Trevin chose two, 2026-12-01.** *Basis:* below, *For Trevin: M2*.
- M3. The rows above: a line's Angle and Δ and a point's model position are SolidWorks' additions to Fusion's Length.
  **Kept.** *Basis:* solidworks.md §7 (an entity alone, a point's coordinates, the smallest distance, dX and dY); fusion.md, *Measure* (Length, the angle of two lines).
- M4. A click copies the number alone, as a field reads one: no unit, a plain hyphen for a minus, to six decimals (the document's nanometre), no grouping, each number of a row its own target ("Copies 75").
  **Changed** (as drawn before, a value was copied with its unit, "75 mm"). *Basis:* the app's fields take plain numbers only (SD9; the prototype's `parseValue` refuses "75 mm"), so a copied "75 mm" pasted into a Modify box or a dialog's field was refused. SolidWorks' Quick Copy copies with or without units (solidworks.md §7); Fusion's help doesn't say which.
- M5. Measure takes curves and points, not dimensions; a dimension picked says so.
  **Kept.** *Basis:* a dimension shows its own value. The refusal is a toast that says why, as the prototype's are.
- M6. Δ is labelled with the sketch's own axes (x and z on XZ), and a negative value's minus is a true minus. Δ runs from Selection 1 to Selection 2.
  **Changed:** both stay as shown; Δ always runs from Selection 1 to Selection 2. *Basis:* the status bar already names the sketch's axes; the app writes a shown minus as a true one (m5.0, `−12.5 mm`). As drawn, a point and a line gave Δ from the point to the line whichever was picked first, while two points gave it from the first to the second.
- M7. Measure outside sketch mode isn't changed here: the selection pane's measures, and the toast.
  **Kept.** *Basis:* out of this PR's scope. The 3D Measure should take this same dialog when it's designed.

### For Trevin: M2

**How many selections does Measure take?** SolidWorks' Measure lists up to six (solidworks.md §7). Fusion's dialog has two: Selection 1, Selection 2, and Results (fusion.md, *Measure*). The prototype draws Fusion's two (state 9e) and keeps SolidWorks' ways of letting go: a click on a pick takes it out, and a click on empty space clears both. A third pick replaces Selection 2. No source gives that last rule; Fusion's help doesn't say what a third pick does.

- **(a) Two, as drawn.** The dialog's layout is Fusion's by the rule. The core's `distance` and `angle` each take two elements, and the Properties pane already measures a pair (9f).
- **(b) Six, SolidWorks'.** The two sections become a list, and someone has to decide what three or more selections show. SolidWorks' help doesn't say (solidworks.md §7, its last line).

Fable recommends (a). It's Trevin's because it leaves a SolidWorks behavior behind, and the dialog's shape is the one part of Measure that's costly to change once ported. Look at 9e and answer "two" or "six".

### For the port, not drawn

Rules the stand-in can't show, so the port doesn't have to guess (Fable, 2026-12-01). None changes a screenshot.

- **P4.** Edit Feature writes only what the person changes. So a direction an agent wrote with a count of 1 (m6.0 §12, decision 12) stays as written until Axis 2 or its Quantity is touched.
- **P11, P12.** Every mark follows the `pattern` read's state for its instance, and nothing else.
- **P19.** M5.8's dialogs name a new feature by its type alone ("Fillet"). The patterns follow the sketches' numbered rule; the port PR should bring the two into line one way.
- **P20.** With more than one body, Objects is a box of one body, empty until one is picked, as Combine's boxes are.
- **D2.** As m5.0 §9 has it: the `set_field` is applied, the offer is judged on the read that follows, and *Keep it driven* is the offer's Cancel, an `undo`.
- **D5.** A box selection takes dimension labels as it takes curves (solidworks.md §1: a cross selection takes sketch entities and dimensions).
- **U2.** The line's end is picked as Extend picks it: the half under the pointer, an arc's by its mid-angle. An end no other curve shares shows the item off, with that as its reason.
- **U3, U6.** The mark and the card are drawn from the sketch's `ends_not_joined` warning, one for each cluster, whatever made it (an unjoin, a trim, an agent). They go when the warning does.
- **M3.** Circles and arcs aren't drawn. Fable would give a circle its Diameter and an arc its Radius (Fusion's Measure; SD1's forms), a pair with one of them the shortest Distance as a point and a line get, and two of them the distance between centres too (Fusion; SolidWorks' Arc/Circle Measurements). This needs drawing before the port reaches it. The values are worked by the core, as sketch mode's tools are, so every client gets the same ones.
- **M4.** What's copied is the value to the document's resolution, not the row's rounded text.

## Under review: Shell and Hole (2026-12-04)

Choices S1, S4, H7, H8, and H9 taken as recommended by Trevin, 2026-12-12. The dialogs themselves still wait on his look before M6.11 and M6.13 port them.

Drawn for Trevin's approval before M6.11 and M6.13 port the dialogs (docs/roadmap/m6-features.md). Prototype states 10 to 11g show them. The document's types are built and approved: `shell` (docs/ports/shell.md §7: `base`, `faces`, `thickness`, `direction`, `join`) and `hole` (docs/ports/hole.md §7.1: `base`, `sketch`, `diameter`, `head`, `extent`), with the `hole_sizes` read (hole.md §7.8). The help each follows is in docs/ux/fusion.md (*Shell*, *Hole*) and docs/ux/solidworks.md (§5, *Shell*, *Hole Wizard*), read again for these dialogs on 2026-12-04. As the rule has it, the behaviour is SolidWorks' and the layout Fusion's. The dialogs are built of #608's parts: they dock at the right as Pad's and the patterns' do, with Name, INPUTS, the type's own sections, PREVIEW with its status line and the step's cards, then Cancel and OK. Esc stops a running preview, then cancels.

The part is a third sample, `enclosure.silico` (Home › Recent): a box 80 × 50 × 20 padded from *Box outline*, shelled 5 mm inward with its top removed (*Shell*), and drilled with four M3 counterbores from *Mount points*, a sketch on the floor's inside face (*M3 counterbore, normal fit*). States 10b to 10d start from the bare box. What each row writes is in the tables; each choice below gives its recommendation and its basis, and the five that were Trevin's call (S1, S4, H7, H8, H9) are marked as he took them. Where a basis goes past what docs/ux records, it says so.

### Shell (M6.11; states 10 to 10f)

MODIFY ▾ holds *Shell* after Fillet and Chamfer, and the MODIFY row has its button (fusion.md records "Design > Solid > Modify > Shell", not its place in the menu: Fillet, Chamfer, Shell is Fusion's order, outside docs/ux). A new shell is added at the timeline's end once its Faces box holds a face; Edit Feature (a double-click, or the feature's menu) opens on the shell's values, its stored `join` included (FreeCAD's `7da9b674fc` bug, shell.md §4).

| Row | Control | Writes | Notes |
|---|---|---|---|
| Name | text field | `name` | "Shell1", "Shell2" for a new one (P19) |
| Faces | selection box of chips, always active, a count at its right | `faces`: each face's stable name in `base`'s solid, in the order picked | A click on a face of the body takes it in, and again takes it out (P9). A chip's × takes it out. A chip shows the face's label and side, its stable name in its tooltip |
| Thickness | number field, mm | `thickness` | above 0, at most 1,000,000 mm, as the gate's; the canvas's arrow drags it |
| Direction | segmented, Inside and Outside, icons with tooltips | `direction`: `inside` or `outside` | Fusion's *Both* is left out (shell.md decision 2) |
| Type | drop-down with icons: Sharp Offset, Rounded Offset; its tooltip says where a join matters | `join`: `intersection` or `arc` | Fusion's words for OCCT's joins (shell.md §7) |
| (none) | the solid feature before the shell in the timeline | `base` | as a fillet's base |

**Picks.** The canvas lights the faces in Faces in the selection blue while the dialog is open; a removed face is lit as its rim, since the rim keeps the removed face's name (shell.md §3), and a click on the rim takes it out. What can't go in is refused in a toast that says why, and nothing changes: an edge, a vertex, a feature, or an origin plane; a face the shell itself makes (its inside, `h0000001.shell.Face(G …)`), which isn't its base's; and a face whose name is unstable, in the core's words ("its name … is unstable (it came about as another element did, or is its number), so an edit could make it another element", face_plane.rs's), as M6.11's done test asks (state 10d). Faces selected before the command go in, as the app's Fillet takes selected edges (M5.8), by the same rules: an unstable or a shell's own face doesn't.

**The canvas.** The Pad's arrow (theme.rs's: 2.5 wide, head 12 by 6, the focus blue, its value in a tag) stands across the first wall the shell keeps, at its top edge where the top is open, from the box's face toward its offset: inward into the box, outward out of it. Dragging it sets Thickness in steps of 0.5 mm, as the Pad's does.

**The cards.** The step's refusals are cards in the core's words, as every card's: `invalid_input` for no face or every face, `kernel_failed` for a wall too thick to offset (state 10f), `reference_broken` with candidates for a face lost upstream. Edit Feature with Faces emptied previews the gate's refusal, its card shown and OK off, never the shell as it was; a hole whose head's values aren't typed yet keeps its last complete preview. When Direction changes while a later feature stores a name of a face the shell keeps, or of its offset (a face sketch; in the app also a fillet's or a chamfer's edge between them), an info card names it and says that it goes to the other side of the wall: *Mount points* is on the floor's offset, which outward is the floor's outside (state 10e; shell.md §3 asks the dialog to say so). Where a join matters, convex edges outward and concave ones inward (shell.md §7), is the Type's tooltip, not a hint: the dialog has no read of an edge's convexity.

**Choices:**

- S1. **Taken as recommended, (a): Trevin, 2026-12-12.** The rows run Faces, Thickness, Direction, Type, selection first.
  - (a) As drawn: the selection box first, as #608's dialogs and Pad's put theirs. SolidWorks' PropertyManager lists *Thickness*, then *Faces to remove*, then *Shell outward* (solidworks.md).
  - (b) Fusion's help's order: Type, the faces, Direction, the thicknesses (fusion.md, *Shell*; the help gives no picture of the rows).
  Recommended: (a). The help's order is its steps', not a picture of the dialog, and every Silico dialog opens on its active selection box. It's Trevin's because it's Fusion's layout that the rule otherwise follows.
- S2. Direction is a two-button segmented control with icons (the Pad's Normal and Reversed), not a drop-down; *Both* isn't shown, off or otherwise, until it's built. *Basis:* shell.md decision 2; the app shows a control off only when it can act later in the same session.
- S3. Type is a drop-down with icons, though it has two values. *Basis:* fusion.md gives *Type*'s words, not its control (a drop-down is Fusion's, outside docs/ux); a third join would be a new word, not a new control.
- S4. **Taken as recommended, FreeCAD's: Trevin, 2026-12-12.** A new shell's first values are FreeCAD 1.1.3's Thickness: 1 mm, Inside, Rounded Offset (FreeCAD's `Join` is Arc first). Neither help gives defaults. *Alternative:* Sharp Offset first, the box's look on most printed parts. Recommended: FreeCAD's, as P18 keeps FreeCAD's first values for the patterns. Trevin's because it's a value every new shell opens on.
- S5. The thickness arrow is drawn, though fusion.md left a manipulator "until Silico's dialogs have them": Pad has one now (M5.8), and Fusion's help sets the thickness "with the manipulator handles in the canvas, or … exact values".
- S6. Faces picked in the canvas are lit in the selection blue, the removed ones as their rims. *Basis:* the selection's tint is the app's one highlight for "picked". Neither help says how picked faces are drawn (outside docs/ux).
- S7. A rim keeps its removed face's name, so the canvas shows the shelled preview and the rim is picked as the face it was; no rollback to the base is drawn. *Basis:* shell.md §3 ("It is that face, cut back (SolidWorks' rim is the face it was)").

### Hole (M6.13; states 11a to 11g)

CREATE ▾ holds *Hole* after Groove, and the CREATE row has its button (fusion.md records "Design > Solid > Create > Hole"). One hole type a feature (the Hole Wizard: "add them as separate Hole Wizard features"). A new hole is added at the timeline's end once Positions holds a sketch and the head's values are filled.

| Row | Control | Writes | Notes |
|---|---|---|---|
| Name | text field | `name` | from the standard and size until typed (H8) |
| Positions | selection box holding a sketch, always active, a count of holes at its right; *Edit positions* beside it | `sketch` | Fusion's *Placement: From Sketch* only, labelled as the Wizard's tab (H12). A sketch picked in the browser or the timeline goes in, in place of the one it held; a flat face, or XY, opens a positions sketch on it while Positions is empty (H2, H3) |
| Extents | drop-down: Distance, All | `extent.type`: `blind` or `through_all` | Fusion's *Extents* less *To* (hole.md §7.9) |
| Flip Direction | the flip button beside Extents, blue while on; the canvas's arrow shows it | `extent.reversed` | #608's flip button; Fusion's steps put Flip Direction with Extents (fusion.md) |
| Hole Type | segmented, Simple, Counterbore, Countersink, icons with tooltips | `head.type`: `none`, `counterbore`, `countersink` | Fusion's words; icons, as the Pad's Direction has them |
| Hole Tap Type | drop-down: Simple, Clearance, Tapped | nothing of its own | which table fills the numbers; Taper Tapped waits (hole.md §7.9) |
| Standard | text: ISO 273 · clearance holes, or ISO 2306 · tap drills | nothing | one table for each type, as `hole_sizes` gives them |
| Size | drop-down of the table's sizes, each with its diameter | fills `diameter`, and `head` | |
| Fit | drop-down: Fine (Close), Medium (Normal), Coarse (Loose) | fills `diameter` | Clearance only; ISO 273's words, SolidWorks' in brackets (hole.md §3.1) |
| Head | text: ISO 4762 · socket head, or ISO 10642 · countersunk | fills `head` | Clearance and Tapped, with a head |
| the section | the hole drawn in section, each dimension with its value | nothing | Fusion's "dimension and settings preview" (H6) |
| Drill Point | segmented, Flat and Angle | `extent.drill_point.type` | Distance only; with All, "None · through all" (SolidWorks: no drill point through all) |
| Depth | number field, mm | `extent.depth` | Distance only; the canvas's arrow drags it |
| Diameter | number field, mm | `diameter` | |
| Tip Angle | number field, ° | `extent.drill_point.angle` | Angle only; 118° first (SolidWorks' default) |
| Depth to | segmented, Shoulder and Tip | `extent.drill_point.depth_to` | Angle only; Shoulder first (hole.md decision 3) |
| COUNTERBORE › Depth, Diameter | number fields, mm | `head.depth`, `head.diameter` | Fusion's *Counterbore Depth* and *Counterbore Diameter*, in its order, under a section head to fit the 96-point label column |
| COUNTERSINK › Diameter, Angle | number fields, mm and ° | `head.diameter`, `head.angle` | likewise; 90° from ISO 10642 |
| (none) | the solid feature before the hole | `base` | as a pocket's |

**Sizes.** Clearance and Tapped fill the diameter from `hole_sizes` (ISO 273 by size and fit, ISO 2306 by size) and the head from ISO 4762 and ISO 10642 by size, which M6.13 takes into `hole_sizes` once each row is cross-checked (hole.md §3.3); the prototype holds FreeCAD 1.1.3's `iso4762.json` and `iso10642.json` rows for them. A size with no head row (ISO 4762 has no M1) leaves the head's fields as they were, saying so. Any number may be typed over (SolidWorks' Custom Sizing): the field then carries a dot and the tooltip *Custom*, and a row under the size says how many are custom, with *Restore*, which puts the table's values back (SolidWorks' *Restore Default Values*, its yellow field the dot here). What OK writes is the numbers alone (hole.md decision 4). M6.13's done test, M6 at the normal fit, writes 6.6.

**Edit Feature** reopens on Simple with the hole's numbers, as the file holds no standard (hole.md §7.8), and an info card names the standard and size whose values they are exactly, worked again at every change, with *Use M3, normal*, which sets Hole Tap Type, Size, and Fit to them and changes no number (state 11a). Where the numbers are several sizes' (⌀21 is M18 coarse, M20 fine, and the M24 tap drill), the card names them and offers the first three, in the tables' order.

**Positions** (states 11b to 11d). A flat face, or the XY plane, picked while Positions is empty opens sketch mode on it, as the Hole Wizard's Positions tab does: the Point tool on, the sketch bar naming the hole it places ("Sketch3 · positions of M4 counterbore, normal fit"), and the hole drawn at each point and under the pointer (its widest circle filled and its bore dashed, in the mirror plane's blue: "the first sketch point and a shaded preview of the hole follow the pointer"). Points are placed, dimensioned, and related as in any sketch; with the palette's Construction on, a point is construction, drawn open, and no hole goes there. *Finish Sketch* brings the dialog back with the new sketch in Positions, its points the holes; *Cancel* brings it back without it. *Edit positions* opens the sketch in Positions the same way. The sketch is a feature before the hole, made inside the dialog's transaction: OK adds both as one undo step, and the dialog's Cancel removes both, so the text is restored byte for byte (M6.13's done test).

**The canvas.** The Pad's arrow stands at the first hole point along the hole's direction, its value the depth, and drags it, as the shell's does; with All there's none. A hole that cuts nothing carries the patterns' orange ⚠ chip at its point with the point's ID in a dark tag, as P11 marks an instance, while the dialog is open or the hole is selected or hovered in the timeline (state 11g); the card is `holes_changed_nothing` in the core's words.

**Choices:**

- H1. Fusion's order with SolidWorks' rows in it: Positions and Extents (with Flip Direction) under INPUTS; Hole Type, Hole Tap Type, Standard, Size, Fit, and Head under HOLE; the section; then Drill Point, Depth, Diameter, Tip Angle (with Depth to), and the head's under their own head, Counterbore Depth before its Diameter. *Basis:* fusion.md (*Hole*: the reference's order, Extents … Drill Point, Depth, Diameter, Tip Angle, Counterbore Depth, Counterbore Diameter, Countersink Diameter, Countersink Angle; and the steps', which put Flip Direction with Extents); solidworks.md (*Hole Wizard*: Standard, Type, Size, Fit, then Custom Sizing, then the end condition), placed where Fusion's support article puts them, under Hole Tap Type.
- H2. Positions are sketched in sketch mode, the dialog held while the sketch is open and the sketch inside the dialog's transaction; the positions sketch is a sketch of the document, shown in the browser's Sketches as any other. *Basis:* the roadmap's M6.13 ("Its positions are a sketch drawn through M5.11's sketch mode, as the Wizard's Positions tab draws them"); hole.md decision 2; SolidWorks' tabs, either first (solidworks.md).
- H3. Positions takes a whole sketch, never single points: a hole goes at every point of it that isn't construction (hole.md decision 2). Picking points one by one, Fusion's ⌘-click, isn't drawn. Positions is the dialog's one box, so it's always active (P8): a sketch picked takes the place of the one it held, said in a toast, and a face or a plane picked while it holds one is refused ("Positions holds Mount points. Clear it (×) to sketch on another face, or Edit positions to change its points."), since opening sketch mode on a stray click would be costly to undo. The chip's count is the holes, and the status line adds the construction points skipped.
- H4. The Standard row is text, not a drop-down, while each type has one table; it becomes Fusion's drop-down when a second standard (ASME B18.2.8's inch clearances) is cross-checked. *Basis:* a control with one choice can't act.
- H5. The head's values under Simple start empty, OK off until they're typed, rather than a guess (FreeCAD's ×1.6 and ×0.6 fallbacks belong to its deprecated types). Under Clearance and Tapped the size fills them.
- H6. The section is schematic, not to scale: it redraws for the head, the extent, the drill point, and Depth to, and shows each value; a row hovered or focused lights its dimension in the focus blue. In egui it's painted, as the canvas's overlay is. *Basis:* fusion.md ("Use the dimension and settings preview in the Hole dialog"); the help shows no picture of it.
- H7. **Taken as recommended, (a): Trevin, 2026-12-12.** A value typed over the table's stays when Size or Fit changes; the others follow the size.
  - (a) As drawn: kept, marked custom, until Restore.
  - (b) Reset: a new size puts every table value back.
  Recommended: (a), as a value the person typed is never thrown away silently, and the dot says it didn't follow. The Hole Wizard's help says only that the end condition's depth follows the size while *Automatically Calculate Depth* is on (solidworks.md), and nothing of Custom Sizing on a size change.
- H8. **Taken as recommended, as drawn: Trevin, 2026-12-12.** The default name, from the standard and size until a name is typed: "M3 counterbore, normal fit", "M6 clearance hole, normal fit", "M3 tap drill", "M3 countersink, tapped"; under Simple, "Hole2" by count (P19). The fit is named in SolidWorks' word (close, normal, loose), as hole.md §7.8's "M6 normal clearance hole" is, where the Fit row leads with ISO's. Edit Feature keeps the feature's name, whatever it then changes, as "once written, a name is only a name" (hole.md §7.8): a hole renamed by hand and one named by the dialog alike. *Basis:* hole.md §7.8 (named "for M6 and its fit, as a Hole Wizard feature is named for its size"); SolidWorks' tree names the type and size (solidworks.md). Trevin's because names show in every timeline and agents read them; the words are the only new text.
- H9. **Taken as recommended, (a): Trevin, 2026-12-12.** A new hole's first values are FreeCAD 1.1.3's Hole: Simple, ⌀6, Distance 25, an Angle drill point of 118° to the Shoulder (state 11b).
  - (a) As drawn, FreeCAD's, as S4 and P18 take FreeCAD's.
  - (b) Clearance, M6, Medium (Normal), through all: the Hole Wizard's way of starting from a size, and M6.13's done test's hole.
  Recommended: (a), for one rule across the dialogs; (b) is a fair alternative, since a hole is usually for a fastener. Neither help gives defaults.
- H10. The positions sketch is named by count ("Sketch3"), as Create Sketch names one (P19), not "Hole positions".
- H11. The info card on Edit Feature offers the matching size rather than opening on it, as hole.md §7.8 has the dialog reopen on Simple; where several sizes match, it offers the first three in the tables' order (clearance by size then fit, then tap drills), none chosen for the person.
- H12. The row is labelled *Positions*, the Hole Wizard's tab, not Fusion's *Placement* and *Face/Point*: with At Point left out, Fusion's two rows become one box that takes a whole sketch, which is what the Wizard's Positions tab places. *Alternative:* *Face/Point*, Fusion's word, though the box never holds a point.
- H13. Depth never follows the size: SolidWorks' *Automatically Calculate Depth* (solidworks.md) has nothing to calculate from, as no table Silico ships gives a depth (ISO 273 and ISO 2306 give diameters; the head tables a head's depth only). A thread depth would bring it with threads (hole.md §7.9).

### For the port, not drawn

- **OK** writes exactly what the typed `add_feature` would, and edits by `set_field` (M6.11's and M6.13's done tests). Edit Feature writes only what the person changes.
- **Faces** are stored by the names `selection::resolve` gives, and refused by its words; the prototype fakes an unstable name on the box's right side in state 10d, where the app reads it from the model.
- **hole_sizes** is read once when the Hole dialog opens (it takes no session); the head tables join it when M6.13 cross-checks them.
- **Positions** in the app: every sketch tool works in the positions sketch, and a line's or an arc's ends that aren't construction are holes too (hole.md decision 2); the prototype places points alone. Points are written exactly where they're placed, as any sketch's: no rounding. The positions sketch hides once the hole uses it, as a sketch a feature is built from hides.
- **A sketch used by another feature** too, picked as Positions and then edited by *Edit positions*, moves that feature's geometry as well; the port should say so on the button's tooltip.
- **The sketch bar's Finish** returns to the Hole dialog; ⌘↵ does too.

Prototype limits: the enclosure's stand-in drills along z only, so positions go on XY or a face across z; it draws an outward Rounded Offset's edges sharp, and a hole whose widest circle crosses a wall not at all; its section of a hole is schematic; and the ground grid shows through an outward shell's floor, at z = 0, as it shows through any body below it (*The ground grid*, above).

## Under review: Construction planes (2026-12-13)

Drawn for Trevin's approval before Planes 4 ports the dialog and the canvas (docs/ports/construction-planes.md, *Proposed steps*). Prototype states 12 to 12k show them. The document's type is built: `plane` (construction-planes.md §7.1: `method`, one of `offset`, `angle`, `three_points`, and `normal_to_edge`, and `reversed`), a sketch's `plane` taking `{"feature", "x", "reversed"}`, and a mirror's `plane` taking a plane's ID (§7.2), placed in the rebuild with the `plane` read (§7.3, §7.4). The help each follows is in docs/ux/fusion.md (*Construction planes*) and docs/ux/solidworks.md (§5, *Reference planes*), read on 2026-12-12; as the rule has it, the behaviour is SolidWorks' and the layout Fusion's. The dialog is built of #608's parts: it docks at the right, with Name, Type, Method, INPUTS, a Normal row, PREVIEW with its status line and the step's cards, then Cancel and OK; Esc stops a running preview, then cancels. The stand-in core places each plane by §7.3's arithmetic, so the numbers in the status line and the properties are the rebuild's.

The part is the bracket. States 12h to 12j add three planes to it: *Lid plane*, offset 20 from XY; *Ramp plane*, at 30° to the base's top about its outer top edge; and *Section*, along the upright's inner front edge at 0.25. State 12k is the plate with *Plane1*, offset −30 from YZ, and a new mirror of *Corner hole* about it. Each choice gives its recommendation and its basis, and the ones that are Trevin's call say so. Where a basis goes past what docs/ux records, it says so.

### The command and the dialog (states 12 to 12g)

The toolbar gains a CONSTRUCT panel between MODIFY and INSPECT, Fusion's order (outside docs/ux), its button Offset Plane and its menu the four commands, each with its icon: *Offset Plane*, *Plane At Angle*, *Plane Through Three Points*, *Plane Along Path*, Fusion's names (fusion.md). Each opens the one dialog, *Construction Geometry*, with Type Plane and its Method set ("Type is set to Plane and Method is set to Offset"). A new plane is added at the timeline's end once its inputs are complete; Edit Feature (a double-click on its row in the timeline or the browser, or the feature's menu) opens on its values.

| Row | Control | Writes | Notes |
|---|---|---|---|
| Name | text field | `name` | "Plane1", "Plane2" for a new one (P19) |
| Type | text: Plane | nothing | Fusion's *Type*; Axis and Point aren't built (C2) |
| Method | drop-down with icons: Offset, At Angle, Through Three Points, Along Path | `method.type` | changing it keeps each reference that fits a box of the new method (C5) |
| **Offset** › Plane | selection box | `method.from` | an origin plane, a construction plane, or a flat face |
| **Offset** › Extent | text: Distance | nothing | Fusion's *Extent*; To Object waits (§7.7) |
| **Offset** › Distance | number field, mm | `method.distance` | −1,000,000 to 1,000,000 mm, as the gate's; negative goes the other side of `from`; the canvas's arrow drags it |
| **At Angle** › Line | selection box | `method.hinge` | a straight edge, or an origin axis from the browser: the line the plane turns about (Fusion's "a linear edge or axis that will lie on the plane") |
| **At Angle** › Plane | selection box | `method.from` | what the angle is measured from (SolidWorks' At angle's plane; Fusion's page names none) |
| **At Angle** › Angle | number field, ° | `method.angle` | above −180 and below 180, as the gate's; the canvas's handle on its arc drags it |
| **Through Three Points** › Points | one selection box of three numbered chips, "N of 3" at its right | `method.points`, in order | the normal follows them by the right-hand rule; a vertex clicked again comes out, and a fourth is refused (C10) |
| **Along Path** › Path | selection box | `method.edge` | a straight or circular edge |
| **Along Path** › Distance Type | text: Proportional | nothing | Fusion's *Extent Type*; Absolute and To Object wait (§7.7) |
| **Along Path** › Distance | number field, 0 to 1 | `method.at` | at most nine decimals (decision 6); the handle on the path drags it |
| Normal | the plane's normal as text, and the flip button, blue while on | `reversed` | SolidWorks' *Flip Normal*: the plane stays where it is (decision 4). A click on the normal's arrow in the canvas flips it too |

**Picks.** The selection boxes follow P8: a pick goes into the active box if it fits there, or else the first empty box it fits, and a box filled hands on to the next empty one. The references are lit in the canvas as a selection is (the Shell's faces, S6). A pick the method can't take is refused in a toast that says why, and nothing changes: a curved face; an arc or a circle as At Angle's Line ("a plane at an angle turns about a straight line"); a feature's row; the plane itself, or a plane after it in the timeline ("a feature may use only features before it"); a fourth vertex; and a face, edge, or vertex whose name is unstable, in the core's words, as the Shell's are (state 12g). Origin planes and axes and construction planes are picked by their browser rows, and construction planes in the canvas too.

**The canvas.** Every plane is drawn at the model's box padded 5% (SolidWorks' automatic sizing), translucent with its outline, named at its corner (Fusion's names in the canvas), hovered and selected as an origin plane is; the selected plane's normal, and the dialog's, is an arrow at its middle. While the dialog is open the new plane is drawn in the preview's tone, and its method's handle stands on it: Offset, the Pad's arrow from its `from` along `from`'s normal, its value in a tag, dragged in steps of 0.5 mm; At Angle, an arc of 72 points from `from` to the plane about the hinge, a dashed wedge, and a handle at its end, dragged in steps of 1° (state 12c); Through Three Points, the numbers 1, 2, 3 at the vertices in their order (state 12e); Along Path, a handle on the path at its point, dragged in steps of 0.01 (state 12f). The normal's arrow, a click away, flips the plane.

**The cards.** The rebuild's refusals are cards in the core's words, as every card's: a hinge neither in `from` nor parallel to it (state 12d, "Plane1's hinge crosses its plane"), three points on one line, and `reference_broken` with candidates for a reference lost upstream. A plane that isn't placed is marked in the timeline and the browser, and what's on it, a sketch and the features from it, a mirror about it, is blocked, never placed elsewhere (§7.4). OK is off until the method's boxes are filled and every number is valid, and on with a rebuild's error: the plane is kept with it, and what's on it waits.

### Planes in the model (states 12h to 12k)

**The browser** gains a *Construction* folder after *Origin*, each plane a row with its eye, its method at its right, its health marked as a feature's, in timeline order (state 12h). A selected plane's properties give its method, its references (each by its label, its stable name in the tooltip), its value, Flip Normal, and a PLACED section from the `plane` read: its normal, its offset, its frame's origin, and the x a sketch on it takes (F1's token and its vector). *Hide* (H), the eye, and the feature's menu hide and show it as an origin plane's do. Suppressing a feature suppresses the planes on its elements, and what's on them, as M6.2's children are.

**Create Sketch** takes a visible construction plane in the canvas, lit as it's hovered, as an origin plane or a flat face is, whichever is nearest the eye under the pointer, a face winning a tie (state 12i), and any plane by its browser row, shown or not. The sketch sits on the plane's frame, F1's x and F2's origin, as on a face (state 12j), its bar naming the plane. A plane not placed can't take a sketch, said in a toast.

**A mirror's Mirror Plane** takes a construction plane by its row or in the canvas (decision 8; state 12k); the plane's chip has the plane's icon. The other selection boxes of the patterns, the Shell, and the Hole refuse a plane in a toast.

### Choices

- C1. **The CONSTRUCT panel** between MODIFY and INSPECT, its button Offset Plane and its menu the four commands. *Basis:* Fusion's toolbar (outside docs/ux: fusion.md records the commands, not the toolbar's order); Offset Plane is the one used most, and Fusion's panel shows it.
- C2. **One dialog, titled *Construction Geometry*, its Type shown as text.** *Basis:* fusion.md, "every plane command opens the Construction Geometry dialog with Type Plane and its Method set". Type is text, not a drop-down, while Plane is the only type built (H4's rule: a control with one choice can't act).
- C3. **Each method's rows as fusion.md lists them, At Angle with a Plane box after its Line.** Fusion's At Angle takes the line alone; SolidWorks' At angle takes a plane too, and decision 2 stores `from`. The Line comes first, as Fusion's page does. *Alternative:* Plane first, as SolidWorks' example selects it first.
- C4. **Flip Normal as the flip button on a Normal row, and the arrow in the canvas.** Fusion has no flip (fusion.md: "No plane page has a flip"); SolidWorks' *Flip Normal* is a check box. The row gives the normal as text, so a flip's effect is read, not guessed. *Basis:* #608's flip button, as the Hole's Flip Direction has it.
- C5. **Method changes in Edit Feature,** keeping each reference that fits a box of the new method (a Plane stays a Plane; At Angle's Line becomes Along Path's Path). *Basis:* fusion.md's pages say Edit Feature changes a plane's "angle or the selected edge or axis" and its points; neither help says whether the method changes, and the file stores one method a plane, so a change writes `method` whole.
- C6. **First values FreeCAD 1.1.3's: distance 0, angle 0°, and 0 along the path.** A new plane starts where its reference is, and a drag or a value moves it. *Alternative:* (b) values that show the plane apart from its reference at once: 10 mm, 45°, 0.5. Neither help gives defaults. Recommended: (a), as S4, H9, and P18 take FreeCAD's. **Trevin's call,** as S4 and H9 were.
- C7. **The size is the model's box padded 5%,** not stored (§7.1), every plane the same size. *Basis:* solidworks.md's automatic sizing ("5% larger than the bounding box"). Fusion's *Resize* (Default and Extended) waits.
- C8. **Each construction plane named in the canvas,** at its corner. *Basis:* fusion.md ("Each construction plane and origin plane … shows its name on the canvas"). The origin planes' names, and Fusion's switch for them all, wait for a display settings menu; the prototype draws the origin planes unnamed, as before.
- C9. **The browser's *Construction* folder, after *Origin*.** *Alternative:* (b) the planes inside *Origin*, after XY, XZ, and YZ, as the port note's Planes 4 row has it ("under the origin's planes"). Recommended: (a), Fusion's browser (outside docs/ux), which keeps Origin to what every part has. **Trevin's call,** since it changes the port note's row.
- C10. **Through Three Points is one box of three ordered chips,** not three boxes: a click on a vertex in it takes it out, and the order is the chips'. *Basis:* fusion.md ("select the first vertex …, the second, and the third"); one box keeps P8's rule simple, and the order is what the normal follows.
- C11. **A new plane is shown,** and stays shown until hidden. *Basis:* a plane is made to be used next, by a sketch or a mirror, and is picked in the canvas; neither help says (outside docs/ux).
- C12. **The manipulators' steps:** 0.5 mm, as the Pad's and the Shell's arrows; 1° for the angle; 0.01 for the proportion. A typed value is taken exactly.
- C13. **An unstable reference is refused in a toast,** in the core's words, as the Shell's faces are (state 12g); the box keeps what it held.
- C14. **Create Sketch takes a construction plane in the canvas only while it's shown;** a hidden one is taken from its browser row. *Basis:* what isn't drawn can't be clicked; the browser lists every plane, as it lists the origin planes.

### For the port, not drawn

- **OK** writes exactly what the typed `add_feature` would, and edits by `set_field` (Planes 4's done tests); Edit Feature writes only what the person changes. **Cancel** restores the text byte for byte.
- **The planes in the canvas** are drawn and picked from the `plane` read, not worked out by the app; a pick of a plane in `plane_pick` is a construction plane beside an origin plane and a flat face.
- **References** are stored by the names `selection::resolve` gives, and refused by its words; the prototype fakes an unstable name on the base's outer end in state 12g, where the app reads it from the model.
- **A sketch on a plane** is added with its `x` left out, so it takes the plane's `default_x` (§7.2).
- **Along Path** on an arc moves its handle along the arc as `normal_to_edge` places it (§7.3); the prototype follows the edge's display polyline.

Prototype limits: the stand-in core places planes on the final model's elements, not on each feature's base, which the rebuild uses; three points on one line can't be shown, as no three of the bracket's vertices lie on one; the camera has no roll, so on a tilted plane the sketch's x isn't to the right (state 12j: Look At in the app squares it); and the mirror's own dashed square overlaps the construction plane it mirrors about (state 12k).

## Under review: Draft (2026-12-13)

Drawn for Trevin's approval before M6.17 ports the dialog (docs/roadmap/m6-features.md; docs/ports/draft.md §7.8). Prototype states 13 to 13h show it. The document's type is built (#679): `draft` (draft.md §7.2: `base`, `faces`, `angle`, `neutral`, `reversed`), with the `draft` read giving each face's state, named, tangent, or unchanged. Its `neutral` takes a construction plane's ID too, by Fable's ruling on D7 below, built before the dialog by the draft's own step. The help it follows is in docs/ux/fusion.md (*Draft*) and docs/ux/solidworks.md (§5, *Draft*), read on 2026-12-12. As the rule has it, the behaviour is SolidWorks' and the layout Fusion's. The dialog is built of #608's parts, as the Shell's is: it docks at the right with Name, INPUTS, PREVIEW with its status line and the step's cards, then Cancel and OK; Esc stops a running preview, then cancels.

The part is a fourth sample, `tray.silico` (Home › Recent): a tray 60 × 40 with 6 mm corners, padded 15 from *Tray outline*, with *Parting plane*, a construction plane offset 7.5 from XY, and its right side picked and drafted 3° about XY with the seven sides tangent to it (*Draft*). States 13b to 13g start from the bare tray. The stand-in core insets the sides by z tan(angle), so the volume in the properties is the rebuild's: 34,427.72 mm³ drafted, 35,536.46 bare, and 36,664.61 flipped, each by Simpson's rule, exact for the tray's quadratic section. Each choice gives its recommendation and its basis; where a basis goes past what docs/ux records, it says so.

MODIFY ▾ holds *Draft* after Shell, and the MODIFY row has its button (fusion.md records "Design workspace, Solid tab, select Modify > Draft", not its place in the menu: after Shell is outside docs/ux). A new draft is added at the timeline's end once Pull Direction and Faces are filled; Edit Feature opens on its values with Faces active.

| Row | Control | Writes | Notes |
|---|---|---|---|
| Name | text field | `name` | "Draft1", "Draft2" for a new one (P19) |
| Pull Direction | selection box, and the flip button beside it, blue while on | `neutral`; the flip, `reversed` | XY, XZ, or YZ by its browser row; a construction plane by its row or in the canvas, written by its bare ID (`"neutral": "w0000001"`), its chip the plane's as the mirror's Mirror Plane has it (state 13h); or a flat face in the canvas by its stable name. Its normal is the pull, and each face turns about its line on it (draft.md decision 1). The flip is Fusion's *Flip Pull Direction* and SolidWorks' *Reverse direction* |
| Faces | selection box of chips, "+N tangent" at its right once previewed | `faces`: each face's stable name, in the order picked | A click on a face of the body takes it in, and again takes it out. A chip shows the face's label and side, its stable name in its tooltip |
| Angle | number field, ° | `angle` | above 0.005729578° and below 90°, as the gate's; 1.5° first (draft.md §7.2, FreeCAD's) |
| (none) | the solid feature before the draft in the timeline | `base` | as a fillet's base |

**Picks.** P8's rule: a pick goes into the active box if it fits, or else the first empty box it fits. A flat face picked while Pull Direction is active goes there, and Faces becomes active; a curved face goes to Faces. Faces selected before the command go into Faces, as the Shell's do. What can't go in is refused in a toast that says why: an edge, a vertex, an axis, a feature's row, and a face whose name is unstable, in the core's words (state 13g). A construction plane is refused only where the gate would refuse it, in its words ("neutral, w0000002, is w0000002 (\"Late plane\"), a plane after this one: a feature may use only features before it"), or where it isn't placed.

**The canvas.** Picked faces are lit in the selection blue, and the faces OCCT drafts with them, tangent to one picked, in a lighter blue (state 13a: the right side picked, the other seven sides lit). The pull's arrow, the Pad's, stands on the neutral plane in front of the body, along the pull: up for XY, down for the bottom face, whose outward normal is −Z (state 13c). A click on it flips the pull, as the button does.

**The cards.** The gate's refusals turn OK off, since the file can't hold the feature: no face, an angle out of range, and the neutral face among the faces (state 13f). The rebuild's are cards in the core's words with OK on, the draft kept with its error: a face parallel to the neutral plane (state 13d, the top), and an angle at which faces meet before their ends (state 13e, 25°: the tray's corners close past atan(6/15) = 21.8°).

### Choices

- D1. **The rows run Pull Direction, Faces, Angle.** *Basis:* fusion.md's reference and steps both put *Pull Direction* before the faces and the angle after them. *Type*, *Angle Mode*, *Draft Sides*, and *Tangent Chain* aren't drawn (draft.md §7.8: not until Silico builds what they choose).
- D2. **A new draft opens on Pull Direction; Edit Feature opens on Faces.** *Basis:* fusion.md ("The Draft dialog displays with Faces active so you can change the face selection"); a new one starts where Fusion's steps start.
- D3. **The flip is a button beside Pull Direction, and the arrow in the canvas.** *Basis:* fusion.md's *Flip Pull Direction* ("or click the pull direction manipulator in the canvas"); #608's flip button, as the Hole's and the planes' are.
- D4. **Tangent faces are shown, not chosen:** "+N tangent" in Faces and a lighter blue in the canvas, from the `draft` read's states; no *Tangent Chain* box. *Basis:* OCCT drafts a face's tangent chain whatever is picked (draft.md decision 4), so a box couldn't act (H4's rule). *Alternative:* the box drawn checked and off. Recommended: as drawn.
- D5. **The angle is from the pull, absolute; no *Angle Mode* row.** Fusion's default is *Relative*; OCCT's draft is *Absolute* (draft.md decision 3). The Angle's tooltip says so. *Alternative:* an *Angle Mode* row reading "Absolute" as text, so a Fusion user sees the difference. Recommended: as drawn, since §7.8 leaves the row out until *Relative* is built.
- D6. **The first angle is 1.5°,** FreeCAD 1.1.3's, as draft.md §7.2 and the M6.17 row have it. Neither help gives one.
- D7. **Taken, (b): Fable's ruling for Trevin, 2026-12-13. A construction plane as Pull Direction,** by its browser row or in the canvas, written by its bare ID, its chip the plane's (state 13h). As #679 first built it, `neutral` was `xy`, `xz`, `yz`, or a planar face's name; the plane's ID is a fourth form, its normal and point the `plane` read's, added by the draft's own step before M6.17 ports the dialog (draft.md §7.9 had listed it as a later form). SolidWorks' neutral plane takes "a planar face or a plane feature", and Fusion's *Pull Direction* "a plane or face".
  - (a) As built: origin planes and faces only, until a later step.
  - (b) A plane's ID as a fourth form of `neutral`, by addition, built before the dialog.
- D8. **A face clicked again comes out of Faces,** as the Shell's do (P9), and a chip's × takes one out. Fusion's tip has Ctrl or Command "to modify the selection set"; a plain click keeps P9's one rule across the dialogs.
- D9. **The pull's arrow stands at the front of the body on the neutral plane,** not at a picked face. *Basis:* draft.md §7.8 draws it "on the plane from `describe`'s normal"; where on the plane is outside docs/ux.

### For the port, not drawn

- **OK** writes exactly what the typed `add_feature` would, and edits by `set_field`; Edit Feature writes only what changed. **Cancel** restores the text byte for byte.
- **The tangent faces** come from the `draft` read's states (named, tangent, unchanged), not from the app's own look at the solid.
- **The arrow** is drawn from `describe`'s normal of the neutral face, or an origin plane's, or a construction plane's from the `plane` read, as the Pad's arrows are.

Prototype limits: the stand-in drafts the tray about XY, its top, its bottom, or a construction plane square to Z only (XZ, YZ, and its sides are refused in a toast that says so); any side picked drafts all eight, as the tray's sides are one tangent chain; and the volume is the tray's alone, worked by hand, not a general draft's.

## Under review: Sweep (2026-12-13)

Drawn for Trevin's approval before M6.22 ports the dialog (docs/roadmap/m6-features.md; sweep.md's M6.S5). Prototype states 14 to 14f show it. The document's types, `sweep` and `sweep_cut` (sweep.md §7 on main: `base`, `sketch`, `path`, `orientation`), are designed, the note's decisions 1 to 8 taken by Fable for Trevin, and not yet built: #673 is the kernel's request. What OK stores here is §7's, field for field. The help it follows is in docs/ux/fusion.md (*Sweep*) and docs/ux/solidworks.md (§5, *Sweep*).

The part is `pipe-bend.silico` (Home › Recent): a flange 40 × 40 × 5 (*Flange*), a circle r 4 on XY (*Tube section*), and two paths on XZ: *Bend*, up 25, round an arc r 20, and across 30, 86.42 mm in all; and *Sharp bend*, up 30 and across 35 with a 90° corner. *Tube* sweeps the section along Bend from the flange's top, joined: 8,000 + 16π(86.42 − 5) = 12,092.41 mm³ (states 14b to 14f start from the flange alone or edit *Tube*).

CREATE ▾ holds *Sweep* after Groove, and the CREATE row has its button (fusion.md records "Solid > Create > Sweep"; after Groove, with Loft after it, is Fusion's order, outside docs/ux).

| Row | Control | Writes | Notes |
|---|---|---|---|
| Name | text field | `name` | "Sweep1", … |
| Type | text: Single Path | nothing | Fusion's *Type*; the guide rail, guide surface, and solid sweeps wait (SW2) |
| Profile | selection box holding a sketch | `sketch` | a sketch whose curves close round one region |
| Path | selection box holding a sketch | `path` | another sketch, one smooth chain |
| Orientation | drop-down: Perpendicular, Parallel | `orientation`: `follow` or `fixed` | Fusion's words; SolidWorks' *Follow Path* and *Keep Normal Constant* |
| Operation | segmented, Join and Cut | `type`: `sweep` or `sweep_cut` | Cut is off with no solid before it, its tooltip saying so |
| (none) | the solid feature before the sweep | `base` | left out when there's none (sweep.md §7) |

**Picks.** Profile and Path take sketches, by their rows in the browser or the timeline; P8's rule hands Profile on to Path. A sketch selected before the command goes into Profile. A feature that isn't a sketch, and a sketch after the sweep, are refused in a toast that says why. While the dialog is open the profile is drawn in white and the path in the focus blue, shown or not.

**The cards.** The path the profile's own sketch is the gate's (OK off). The rebuild's are cards in the core's words, each naming its element: a path with a corner, naming its point and the angle (state 14e, as M6.22's row asks); a sweep too tight round an arc, naming the arc, its radius, and the profile's reach (state 14f: the flange's outline, whose side reaches the arc's axis); and Parallel along a line that runs along the profile's plane (state 14d).

### Choices

- SW1. **Profile and Path take sketches by their rows,** as `sketch` and `path` are sketch IDs (sweep.md §7). Fusion picks a sketch's profile and curves in the canvas. *Alternative:* a click on a drawn sketch's region or curve in the canvas takes its sketch too. *Recommended:* both in the port, the rows as drawn and the canvas as the Hole's Positions takes a sketch; the prototype draws the rows only.
- SW2. **Type is text, Single Path.** *Basis:* H4's rule, as the planes' Type (C2): a control with one choice can't act.
- SW3. **Orientation is a drop-down, Perpendicular first.** *Basis:* fusion.md's words and a drop-down for them; Perpendicular is FreeCAD's `Standard` and SolidWorks' *Follow Path*, the one its help's sweeps use. Neither help gives a default.
- SW4. **Operation is Join and Cut,** Cut off where there's no solid before. *Basis:* fusion.md's *Operation*, the two that are built as types; *Intersect*, *New Body*, and *New Component* wait.
- SW5. **The profile and path drawn while the dialog is open,** even if hidden. *Basis:* the Shell's rule of lighting what a box holds (S6); outside docs/ux.
- SW6. **The status line gives the path's curves and length;** the cards name what's refused. *Basis:* the patterns' and the Hole's status lines.

### For the port, not drawn

- **OK** writes what the typed `add_feature` would; **Cancel** restores the text byte for byte.
- **The path's refusals** are the rebuild's, worded by the core (sweep.md §7's table); the prototype's stand-in checks only the rules its sample shows.

Prototype limits: the stand-in sweeps a circle along a path in XZ only, Perpendicular; Parallel builds nothing that the sample allows (Bend's last line runs along the profile's plane), and its too-tight rule reads the profile's reach as its radius or half-width, not the reach toward each arc's centre.

## Under review: Loft (2026-12-13)

Drawn for Trevin's approval before M6.30 ports the dialog (docs/roadmap/m6-features.md; loft.md's M6.L4). Prototype states 15 to 15e show it. The document's types, `loft` and `loft_cut` (loft.md §7: `base`, `sections`, `ruled`, `closed`), the note's decisions 1 to 8 taken by Fable for Trevin, are built on the L3 branch, `m6-loft-feature` (no PR yet), whose writer and schema the stored JSON here matches field for field, and whose refusals' words the cards here use (`validate.rs`'s gate, `loft_sections.rs`'s rebuild); #676 is the kernel's request. The help it follows is in docs/ux/fusion.md (*Loft*) and docs/ux/solidworks.md (§5, *Loft*).

The part is `transition.silico` (Home › Recent): *Square*, 40 a side on XY; *Waist plane* and *Top plane*, offset 20 and 40 from XY (construction planes, #680); *Waist*, a circle r 14, and *Top*, a circle r 10, one on each; and *Ring*, on Top plane, a circle r 10 with a hole r 5. *Transition* lofts Square, Waist, and Top, smooth. Its columns are cut where any section has a vertex, the square's corners and the circles' vertex at 0°, never by drawing order (loft.md decision 3).

CREATE ▾ holds *Loft* after Sweep, and the CREATE row has its button.

| Row | Control | Writes | Notes |
|---|---|---|---|
| Name | text field | `name` | "Loft1", … |
| Profiles | one selection box, a table of numbered chips, each with up and down buttons and × | `sections`, in order | Fusion's profile table and *Reorder*; the numbers are the order |
| Ruled | check box, off first | `ruled` | a row of its own, since Fusion has no ruled loft (fusion.md) |
| Closed | check box | `closed` | Fusion's *Closed* |
| Operation | segmented, Join and Cut | `type`: `loft` or `loft_cut` | as the sweep's |
| (none) | the solid feature before the loft | `base` | left out when there's none |

**Picks.** Each sketch's row in the browser or the timeline adds it at the table's end; a sketch already in it is refused in a toast ("a loft takes each sketch once"), as is a feature that isn't a sketch. While the dialog is open each section's sketch is drawn in the focus blue with its number at its centre.

**The cards.** The gate's refusals turn OK off: fewer than two sections, Closed with fewer than three, and Closed while smooth (state 15d: "set ruled, or open the loft", loft.md's suggestion). The rebuild's are cards with OK on: sections whose hole counts differ (state 15e, Ring for Top), two sections on one plane, and a section the loft doubles back through (state 15c: Square moved to second, both its neighbours above it). Closed over the three stacked sections is refused the same way, since a closed loft's first section has the last as a neighbour.

### Choices

- LO1. **Reorder by up and down buttons on each row.** *Basis:* fusion.md's *Reorder* ("Click to change the order"); buttons reach by keyboard. *Alternative:* drag rows. Recommended: the buttons, and a drag in the port as well if egui's list allows it.
- LO2. **Ruled is a check box after the table, off first.** *Basis:* loft.md §7 ("their default is the smooth loft, so false is the dialog's default") and fusion.md's *What Silico takes* ("ruled as a row of its own").
- LO3. **Closed's limits are cards, not a check box turned off.** The box stays on, and the gate's card says what it needs, with OK off. *Basis:* the dialogs show why a value can't be taken, not only that it can't (the fields' refusals, the Shell's emptied Faces). *Alternative:* Closed off until three sections and Ruled. Recommended: as drawn.
- LO4. **No connectors or start points.** Corners are matched by the core (loft.md decision 3), Fusion's "predictable, repeatable way"; SolidWorks' connectors wait for a start point field (loft.md §7, *Later fields*).
- LO5. **End conditions, rails, a centerline, and Tangent Edges aren't drawn** until built (loft.md §7).

### For the port, not drawn

- **OK** writes what the typed `add_feature` would; reordering rows reorders `sections`; **Cancel** restores the text byte for byte.

Prototype limits: the stand-in matches the sections by angle about their centres, which suits these star-shaped sections; its smooth loft is a Lagrange curve through the sections, not OCCT's surface, and its volume a sum over sampled sections.

## Under review: Coil (2026-12-13)

Drawn for Trevin's approval before M6.35 ports the dialog (docs/roadmap/m6-features.md; helix.md's Helix 5). Prototype states 16 to 16e show it. The document's types are built (#674, #675): `helix` and `helix_cut` (helix.md §7.1: `base`, `sketch`, `axis`, `extent` of three forms with `reversed`, `hand`). The help it follows is in docs/ux/fusion.md (*Coil*) and docs/ux/solidworks.md (§5, *Helix and spiral, and swept threads*).

The part is `spring.silico` (Home › Recent): *Wire*, a circle r 1 at 10 on XZ, with a construction line at x = 20; and *Spring*, the wire coiled about the sketch's y axis, four turns at pitch 5, right hand: Pappus gives 2π · 10 · π · 4 = 80π² = 789.57 mm³.

CREATE ▾ holds *Coil* after Loft; it has no button on the CREATE row, as Fusion's row holds none (outside docs/ux).

| Row | Control | Writes | Notes |
|---|---|---|---|
| Name | text field | `name` | "Coil1", … |
| Profile | selection box holding a sketch | `sketch` | one region, off its axis |
| Axis | selection box, and the flip button beside it | `axis`: `x_axis`, `y_axis`, or a line's ID; the flip, `extent.reversed` | picked among dashed lines drawn in the canvas while it's active: the sketch's x and y axes and its lines, each labelled (state 16a) |
| Type | drop-down: Revolution And Height, Revolution And Pitch, Height And Pitch | `extent.type`: `height_turns`, `pitch_turns`, `pitch_height` | Fusion's words for its three helix types; Spiral waits |
| Revolutions, Height, Pitch | number fields; the one the type doesn't store shown greyed, worked from the others | the type's two | turns above 0, at most 100, nine decimals; pitch and height above 0, at most a kilometre |
| Rotation | segmented: counterclockwise and clockwise, each tooltip naming the hand | `hand`: `right` or `left` | Fusion's *Rotation*, written as the hand (fusion.md) |
| Operation | segmented, Join and Cut | `type`: `helix` or `helix_cut` | Cut off with no solid before |

**Picks.** Profile takes a sketch by its row, and Axis becomes active; Axis takes a dashed line in the canvas, and is refused anything else in a toast saying where to pick. The arrow on the chosen axis shows which way the coil advances; a click on it reverses it, as the button does.

**The cards.** Values out of range are refused in their fields. The rebuild's are cards with OK on: turns that meet (state 16c, pitch 1.5 against a profile 2 tall, in helix.md §7.4's words, as M6.35's row asks), and a profile that reaches its axis (state 16e, the x axis through the wire).

### Choices

- CO1. **The command is *Coil*,** Fusion's name, in CREATE after Loft; the file's type is `helix`, and the timeline's kind says Coil. *Basis:* the UI follows Fusion; the M6.35 row names the prototype's Coil.
- CO2. **The axis is picked in the canvas** among the profile sketch's axes and lines, drawn dashed and labelled while Axis is active. *Basis:* helix.md §7.1's `axis`, a revolve's (S6); the M6.35 row ("picked in the sketch or the canvas"). Fusion's coil is a primitive with no axis to pick. *Alternative:* a drop-down of the same lines. Recommended: as drawn, with the drop-down's words in each line's label.
- CO3. **Reverse is a flip button beside Axis, and the arrow on the axis.** *Basis:* SolidWorks' *Reverse direction* ("Extends the helix backwards from the point of origin"); #608's flip button. Fusion's coil has none.
- CO4. **The derived value is shown greyed,** worked from the two the type stores, and a typed value stays typed. *Basis:* fusion.md lists *Revolutions*, *Height*, and *Pitch* together; the file stores two (helix.md decision 4). *Alternative:* only the two stored rows. Recommended: as drawn, so a change of Type keeps the values in view.
- CO5. **Rotation is two segments, counterclockwise first, each tooltip naming the hand.** *Basis:* fusion.md's *Rotation* is a toggle between clockwise and counterclockwise; helix.md's `hand` is right or left, right counterclockwise about the advance. *Alternative:* a *Hand* drop-down, SolidWorks' thread words. Recommended: as drawn.
- CO6. **The first values are FreeCAD 1.1.3's proposal:** Height And Pitch, the pitch 1.1 × the profile's diagonal and the height 3 × that pitch, each to the nanometre, right hand (the M6.35 row; helix.md, `1d0466d6f2`). For Wire, 3.111269837 and 9.333809511, three turns: 60π² = 592.18 mm³ (state 16b). They follow the profile until a value is typed.

### For the port, not drawn

- **OK** writes exactly what the typed `add_feature` would; **Cancel** restores the text byte for byte.
- **The axes** drawn while Axis is active come from the `sketch` read's frame and lines.

Prototype limits: the stand-in coils about a vertical axis of an XZ sketch only (its y axis or a line parallel to it); its turns meet only when the pitch is at most the wire's height, without helix.md's sliver of a last turn.
