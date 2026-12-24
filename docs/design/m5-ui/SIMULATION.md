# The Simulation workspace in the UI prototype: design notes

**Under review: for Trevin's approval.** Nothing here is approved, and none of it is built in the app.

The prototype's Simulation workspace: a linear static stress study of one body, from choosing a material to reading the result. Open `index.html`, open `bracket.silico`, and pick **Simulation** from the menu at the toolbar's left (it reads DESIGN); or use the **Prototype ▾** pill, whose states s1 to s24 are listed under *Simulation, under review*. It draws the recommendations of docs/study/simulation-ux.md (U1 to U14 there), in the approved prototype's own components and tokens.

**The numbers are not a solver's.** They're worked by hand from beam theory for one case ([below](#sample-numbers)), and the legend says so in the prototype's purple, which is never part of the app.

## The idea in one line

**The workspace always says whether the study can run, and always says whether what's on screen is current.** Run carries a count of what stops it, and the pane beside it lists each thing with the button that fixes it. Once there are results, a change to anything that made them dims them, says what changed, and offers to run again or to undo.

## Screens and states

| # | State | How to reach it by clicking |
|---|---|---|
| s1 | **No study yet** | DESIGN ▾ › Simulation, on a part with no study |
| s2 | **New Study** | New Study, in the toolbar, the pane, or the canvas's hint |
| s3 | **The check**, with everything still to do | OK in New Study |
| s4 | **Material** | *Choose…* in the check, the MATERIAL tool, or the browser's row under Body1 |
| s5 | **Fixture** | *Add a fixture…* or the FIXTURES tool, then faces in the canvas (Left in the view menu shows the bracket's back) |
| s6 | **Force** | *Add a force…* or the LOADS tool, then a face |
| s6t | **Force on two faces**, *Per item* or *Total*, and what they come to | A second face while Force is open |
| s7, s8 | **Pressure**, **Gravity** | The LOADS tools |
| s9 | **Mesh**: its size, what that makes, and the mesh on the part | The MESH tools, or the browser's Mesh row, then *Show the mesh on the part* |
| s10 | **Ready to run** | A material, a fixture, and a load |
| s11 | **Running**, by phase, with Cancel (Esc) | Run. The pill's s11 runs slowly enough to try Cancel. Switching to Design leaves it running, in the status bar |
| s12 | **Stress** | A run that ends |
| s13, s14 | **Displacement**, **Safety factor** | The legend's rows, the toolbar's RESULT, or the browser. *Hatch below* on the safety factor's legend sets a target |
| s15 | **Probes** | Move over the part to read a value; click to leave a probe |
| s16 | **Out of date** | Double-click *Force 1*, change it, OK, then the RESULTS tab. *Undo* there makes the results current again, with nothing run |
| s17 | **Past yield** | A force of 2,000 N, then Run |
| s18 | **A sharp corner**, whose highest stress never settles | Suppress *Inside corner* in the timeline, then Run. *Halve the elements and run* shows it rise |
| s19 | **Free to move**: each free motion named, and shown moving | Change the fixture to *Slider* |
| s20 | **Mesh failed** | Mesh › Typed › 15 mm, then Run |
| s21 | **Solver failed** | Mesh › Typed › 0.4 mm, then Run |
| s22 | **A lost face** | Hold the part by a hole's face, then suppress that hole's feature in the timeline |
| s23 | **Two studies** | The STUDY panel's Copy; click a study's row to open it |
| s24 | **Room for connections** | The pill alone: it shows what comes later ([below](#room-for-connections)) |

Also built: right-click a face for Fixture, Force, and Pressure on it; right-click a study to run, copy, rename, or delete it; double-click a fixture's or a load's label in the canvas to edit it; Play, bands, the lowest value, the mesh over a result; the movement's scale; the scale's end at the highest value or at yield; and every command in the search (`S`). At the pill's foot, *Seen with* shows the whole window as someone without red, green, or blue cones would see it, and in grey.

## Choices, and what each rests on

*U* numbers are the study's recommendations, where the pages behind them are cited.

1. **The toolbar's DESIGN label becomes the workspace's menu** (Fusion's; U1). It's the one visible change outside this workspace. Entering makes nothing; leaving loses nothing.
2. **The timeline stays.** A study's face is a feature's face, so the way to fix a sharp corner or a lost face is one click away. In Design, a part's studies are one browser row, *Studies*.
3. **Setup and Results are two tabs** in the workspace (Fusion's), so each toolbar holds only what can act. Results is off until there are some.
4. **The browser holds the study** (U2): fixtures, loads, mesh, results, each result with its headline number. A study that isn't open shows its highest stress, so two can be compared at a glance.
5. **The material belongs to the body** (U3), as a row under Body1. Every study of the body uses it.
6. **The check is always on** (U4). Red stops a run and orange doesn't, as errors and warnings differ elsewhere in Silico. Clicking Run while something stops it opens the list and outlines the rows. One cause is one row: a fixture that lost its face isn't also reported as a body that can move. In Design, the *Studies* row carries the worst of its studies' marks, so a broken one is seen from there too.
7. **A free body is shown moving.** The outline slides or turns the way nothing stops, one motion at a time, each a button in the check. The words are "Slides along Y", not degrees of freedom.
8. **Kind is told by shape, and colour is left to state.** A force's arrows are long, a pressure's short; gravity is one double-headed arrow from the mark of the centre of mass; a fixed face has cones on bars, a slider cones on wheels. All are white with a dark edge, which holds on the grey body, on the selection's blue, and on every colour of the scale. Behind the part they're hollow, and an arrow seen end-on is a dot coming toward you or a cross going away. SolidWorks gives each kind a colour, the user's to change; here most colours already mean something (green healthy, red broken, blue selected), and a colour alone would fail a colour-blind reader.
9. **A load says what it comes to** (U10), under its field, as you type: "707 N at an angle · Face5 500 N, Face4 500 N", with a sentence when the faces point different ways.
10. **Fixtures and loads take faces only** in the first release. An edge or a corner has no area, so the stress under a load on one has no value to settle to. SolidWorks and Fusion both allow edges and vertices; it can be added.
11. **Results open on stress** (U6). The legend is also the switch between the three results, each with its headline number, so the smallest safety factor is on screen from the start.
12. **The highest value is labelled at its spot, and doubted where it should be** (U9): on a sharp inner corner, or along a fixture's edge, the label turns orange and says the number may keep rising with a finer mesh. When the part stands between that spot and the eye, its mark is hollow, its line is dashed, and the label says *Behind the part*; a probe's does the same.
13. **Past yield is hatched, and said** (U11). The hatch is on the part, on the scale from the yield mark up, and in the banner's words, so it never rests on a colour. A safety factor below a target is hatched the same way, and so are the faces a mesh failed on, each named beside it.
14. **Old results stay, dimmed and named** (U5): the part and its scale lose most of their colour, and the banner names each change ("Force 1: 500 N → 800 N"). Results are kept by the key of everything that made them, so an undo makes them current again.
15. **How far the part is shown bent is in words** (U8): "Movement shown 18 times larger". The undeformed outline is on.
16. **The reactions sit in one table with the loads** (U13), a row for each fixture, with what's left over as its last row.
17. **No verdict** (U12). The safety factor is a number, with what it's measured against and what it leaves out.
18. **A failure is an error like any other**: a code (`mesh_failed`, `solver_failed`, `reference_broken`), the faces and the parameter at fault, what to do, a button that does it, and *Copy as JSON*. A lost face lists its candidates, each with *Use*, as the approved error card does. A solver's own log is one click further. The two new codes' names are for the design document to settle.
19. **A run that ends opens its results only where they're looked for**: on its own study, with nothing selected and no dialog open. Anywhere else it says so in a toast, and leaves the screen as it is. Deleting a study cancels its run.
20. **A fit in Results keeps the part clear of the legend**, and opening the results fits the view again only where the legend would lie on the part.

## The colour scale

`#3c4ba2 #3865b1 #377fb6 #4098b8 #5ab2b5 #81c5a9 #a8d28f #dadf76 #fff668`, straight lines between them in sRGB, low to high. A smooth scale by default, eight flat bands on request. It's Silico's own, because it has to do four things at once:

- **Read with any colour sight.** Its lightness only rises, for normal sight and for each kind of colour blindness, so on faces lit alike a brighter colour is always a higher stress, in grey too (on the safety factor, a lower factor).
- **Stand out from the dark canvas at its low end.** Most scales start near black, which here would lose the unstressed part of the body into the background.
- **Keep clear of colours that already mean something**: the error's red, the warning's orange, the healthy green, the selection's blue, and the yellow of invalid sketch geometry.
- **Give equal steps of stress about equal steps of colour**, so it draws no edges that aren't there.

Measured, against the scales it was chosen over. Viridis, cividis, and plasma have their darkest fifth cut off, so that they too start lighter than the canvas. Differences are OKLab distances × 100; colour blindness is simulated at full severity by Machado, Oliveira, and Fernandes' 2009 matrices.

| | Lightness (L*) | Always rising, in all four kinds of sight | Two values a fifth of the scale apart, at worst | Nearest colour with a meaning |
|---|---|---|---|---|
| **This one** | 35 to 95 | Yes | 11.3 normal, 10.3 without red cones, 10.8 without green, 10.0 without blue | 5.9, the invalid sketch's yellow; 6.8, the selection's blue |
| Viridis | 33 to 91 | Yes | 7.7 | 5.2, the healthy green |
| Cividis | 31 to 91 | Yes | 9.6 | 2.2, the invalid sketch's yellow; 14.6, the warning's orange |
| Plasma | 29 to 95 | Yes | 5.2 | 2.1, the invalid sketch's yellow; 3.9, the warning's orange; 7.7, the error's red |
| The usual rainbow | Up and down | **No** | 0.7 without red cones, 1.0 without green, 1.3 without blue: two different stresses look the same | 0.3, the warning's orange |

- Neither of the two it comes nearest to can meet it on the part: sketches aren't drawn in this workspace, and a selected face isn't tinted while a result shows.
- The part is still lit, a face turned away darker by a twelfth at most, so its shape reads. That costs its brightest value a tenth of the scale, which is why the highest is also labelled, and any value read with the pointer. The value is carried to each pixel and coloured there, so every colour drawn is one the scale has before that shading.
- Its low end stands out from the canvas by a contrast of 2.4 to 1 at the canvas's dark top, 1.8 at its lighter bottom, and 1.6 there on a face turned away. That's enough to see where the part is, with its black edges, and not a reason to go darker.
- **Why not cividis**, which is close on every number: its middle is plain grey (`#807e76`), on a part that's grey before it has a result, its low end is nearer the canvas (2.0 to 1 where this one has 2.4), and its yellow is an invalid sketch's.
- **Why not a rainbow**, the familiar picture of a stress result: it has a bright band in its middle that looks like a peak and isn't, and its red and green are the pair most colour-blind people can't tell apart. The hatch does what its red is there for, and still does it in grey.

## Room for connections

Bolted joints are to be native to Silico, and contacts come with them. Their design comes first (their study is docs/study/bolted-joints.md, on its way), so nothing of theirs is drawn here but the place they'll take, in s24:

- **In the toolbar**, a CONNECTIONS panel between LOADS and MESH, with Contact and Bolted joint.
- **In the browser**, a Connections row in each study, between Loads and Mesh, each contact and joint under it as fixtures and loads are.
- **In the check**, a row of their own, for a body that nothing joins to the rest.
- **In the results**, a joint's force beside the reactions, in the same table.

The first release shows none of it: a button that can't work yet is only noise. The prototype marks it in purple, its colour for what isn't the app's. *Natural frequencies* in New Study is purple for the same reason.

## Sample numbers

The bracket is held by its back (Face8) and pushed down on its base's top (Face5, 500 N), in aluminium 6061-T6. `js/simfield.js` works out the rest by hand:

- **Bending.** The base is a cantilever 40 mm wide and 5 mm thick, its load spread evenly over the 50 mm beyond the fillet. At the fillet's toe the moment is 500 N × 25 mm = 12,500 N·mm, and 6M/(bt²) is 75 MPa.
- **The fillet's rise**, a factor of 1 + 0.18 √(t/r) = 1.18 for the 5 mm fillet: 88 MPa. It's a made-up curve of the right size, not a handbook's.
- **A sharp corner's rise** grows as the elements shrink, as a singularity's does: 137 MPa at 3 mm, 155 MPa at 1.5 mm.
- **Movement.** An evenly loaded cantilever 53 mm long, starting inside the fillet: F L³/(8EI) = 500 × 53³ / (8 × 68,900 × 416.7) = 0.324 mm at the free end. The end tilts as well, so its lower corner moves 0.325 mm, the largest on the part.
- **The holes, and the held face's lower edge,** get small rises of about the right look, made up.
- **Safety factor.** 275 MPa over 88.1 MPa is 3.12, shown as 3.1: factors are rounded down.
- **Elements, unknowns, and memory** come from a rough rule on the body's volume. The times are made up.

Every result is this one shape, scaled by the load. For any other fixture or load it's scaled by all the loads added up, whatever way they point; fixtures share the reaction by area; and the legend adds "Drawn as if held by its back and pushed on its base". The materials' values are typical handbook ones, to be checked against a source before the app ships any.

## What the screens ask of the core

Information, not an API; the design document decides the commands.

- **The check**: each row's state, code, words, and what it's about, and the free motions as directions and axes, without running anything.
- **A run**: started and cancelled as `rebuild` is, reporting its phase and how far it is; failing with the errors above.
- **A result**: the body's skin with a value at each node for each result, the movement at each node, the highest and lowest with their places, whether the highest lies on a sharp corner or a fixture's edge, and each fixture's reaction, as a force and as what it resists of a turn.
- **Whether a result is current**, and what changed since it was made, in the document's own terms.
- **A value at a point** on a face, for a probe.

## Open questions for Trevin

1. **The colour scale** above, with no rainbow offered even as an option. Agree?
2. **White symbols told apart by shape**, not SolidWorks' green and purple. Agree?
3. **The material on the body**, shared by its studies, rather than on each study. Agree?
4. **Faces only** for fixtures and loads at first. Agree?
5. **Old results kept on screen, dimmed**, rather than taken away at the first change. Agree?
6. **DESIGN as a menu**, and the timeline kept in this workspace. Agree?

## Files

- `js/simfield.js`: the colour scale, the skin as triangles, and the sample numbers.
- `js/simulate.js`: materials, the study's inputs, the check, runs and their keys, and the canvas: the coloured skin, the symbols, and the labels.
- `js/simpanels.js`: the toolbar, browser rows, panes, dialogs, legend, commands, and states s1 to s24.
- `simulate.css`: only what `styles.css` doesn't have.
- One line each in `js/app.js` asks `window.SIM` for its toolbar, rows, pane, canvas, and status; its shortcut sheet lists one more group; `js/viewport.js` gains the four functions the canvas needs, and `simulate.js` wraps its fit. The rest of the prototype is untouched.

Prototype limits: one body, always the bracket; a mesh's picture is of its skin, not a mesher's; a copied study's faces are the bracket's; a run's results are kept until the page is reloaded, and never saved. Fields take a plain number in the unit beside them: converting a typed `2 kN` (U14) isn't drawn.
