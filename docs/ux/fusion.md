# Fusion's layout and look

A study note for M5's design (M5.0): how Autodesk Fusion lays out its window and how it looks, described in Silico's words so the app's layout can be built from it, never copied (no screenshots, no Autodesk icon art). It records layout and look only; behavior follows SolidWorks (docs/ux/solidworks.md), as CLAUDE.md says. It was read on 2026-10-27 from Autodesk's Fusion help (help.autodesk.com, unversioned and kept current; its latest release notes are for build v.2706.1.14, 2026-10-20 [rel26]) and Autodesk's own blog, support, and brand pages. Each line cites its source. Where the help is silent or sources disagree, the line says so. Blogs and forums by people outside Autodesk are marked *unofficial*. The last section, kept apart, lists what `re_ui` 0.38.1, egui 0.36.2, and `egui_tiles` 0.17.1 offer for each element; it says nothing about Fusion.

"Diagram" below means the annotated interface map on [iface] (a 2026 screenshot with numbered regions). Positions read from it are marked *(diagram)*.

## The window

- Regions: Data Panel, Application Bar, Toolbar, Browser, canvas, ViewCube, Marking Menu, Navigation Bar, Timeline, and the Autodesk Assistant panel [iface].
- Application Bar, left to right: Home, Data Panel toggle, File menu, Save, Undo/Redo, open design tabs, New Design, Assistant, Extensions, Job Status, Notification Center, Help, My Profile [iface]. It spans the top of the window *(diagram)*; My Profile is at its top right [prefs].
- Toolbar: directly under the Application Bar, full width *(diagram)*.
- Browser: a panel at the top left of the canvas, titled BROWSER, with a collapse control *(diagram)*. A COMMENTS bar sits at the canvas's bottom left *(diagram)*.
- Canvas: the rest of the window; objects are selected by clicking them there [iface].
- Timeline: a bar across the bottom of the window, under the canvas *(diagram)*.
- Data Panel (note only): opens on the left of the application, toggled from the Application Bar [basics] [iface]. Out of M5 (see *Not covered*).
- Assistant panel: on the right of the canvas *(diagram)*. Out of M5.
- Marking Menu: right-click in the canvas gives a wheel of frequent commands and an overflow menu [iface].
- Dialogs and toolbars dock by dragging them over a window edge until a vertical green line appears, and undock by dragging away [dock].

## The toolbar

- Workspace menu at its left end (DESIGN in the diagram); the workspace decides which commands and data types are available [iface] [ws]. Workspaces: Design, Electronics, Generative Design, Render, Animation, Simulation, Manufacture, Drawing [ws]. M5 needs Design only.
- Tabs group the workspace's tools [iface]. Design's tabs: SOLID, SURFACE, MESH, SHEET METAL, PLASTIC, MANAGE, UTILITIES *(diagram)*.
- Contextual tabs (Sketch) appear beside the others while their command is active; contextual environments (Form) replace the tabs until exited [iface].
- Solid tab panels: CREATE, MODIFY, ASSEMBLE, CONFIGURE, CONSTRUCT, INSPECT, INSERT, SELECT *(diagram)*. The help names the Create [sfs], Modify [modify], Construct [construct], Inspect [inspect], Insert [insert], and Select [sel] panels.
- A panel shows large icons in a row with its name under them and a drop-down arrow beside the name; labels are in capitals *(diagram)*. The help gives no sizes.

## The browser

- The tree's root is the design's default component; it holds Document Settings (units), Named Views (standard and custom views), Origin (origin point, X/Y/Z axes, XY/XZ/YZ planes), Analysis, Joint Origins, Relationships, Bodies, Sketches, and Construction folders [browser].
- Each row: an expand arrow, a visibility icon, the object's type icon, its name; the root also has an activation radio button [browser] *(diagram)*.
- Visibility icon: an eye, and an eye struck through when hidden (the help's own 16 px icons, `visible.png` and `hidden.png`) [vis]. Clicking it toggles the object in browser and canvas; `V` toggles the selection's visibility [vis]. The API docs still call it a "light bulb" [apivis]: older wording.
- Hidden categories set in the Navigation Bar's Object Visibility override the browser's eyes [vis].
- A fully constrained sketch shows a red lock on its icon [fully].
- *Auto hide sketch on feature creation*, Preferences > General > Design, on by default: a sketch is hidden when a feature is created from it, and stays visible with the setting off. *(Autodesk support [autohide] [sketchinvis]; the help itself wasn't found to state it.)*
- Ordering: the browser groups objects by type in folders. It isn't the feature history: in Parametric Modeling mode the history is the Timeline; in Direct Modeling mode features such as Extrude, Fillet, and Hole are listed in the browser instead [modes]. CLAUDE.md's rule settles this for Silico, since it's layout: the browser groups by type as Fusion's does, and the timeline holds the features (M5.4, docs/roadmap/m5-app.md). A failed feature's mark is error feedback, so it behaves as SolidWorks' does (docs/ux/solidworks.md), drawn with Fusion's look on its timeline entry and its browser entry.

## The timeline

- Records each feature, in order, in Parametric Modeling mode only [modes]. One icon per feature, left to right *(diagram)*. The help has no table of the icons; forum users say so too (*unofficial*, [fticons]).
- Playback buttons at its left: Move to Beginning, Previous Step, Play, Next Step, Move to End [tl]. They move the Timeline Marker, which is out of M5 (the plan's Study section).
- Options (a settings control) at its right end [tl] *(diagram)*.
- Double-click a feature, or right-click and Edit Feature, to edit it [tl]. Right-click also gives Rename, Suppress/Unsuppress, Create Group, Find in Browser, Create Selection Set [tl].
- Suppressed features are dimmed [tl]. Drag reorders features [tl] [iface].
- A small mark above a feature's icon means geometry it made is selected; the browser marks a node the same way (Autodesk's Engineering Director in the forum, not the help: [fticons]).
- Health: each item is Healthy, Warning, Error, Suppressed, Rolled Back, or Unknown, with a message for Warning and Error [health]. An Autodesk blog post speaks of "red or yellow problems": errors fail to compute, warnings still show but have lost references [errblog]. The help doesn't say how a mark is drawn (fill, outline, or badge).

## Feature dialogs

- A command dialog is a vertical stack of inputs with OK and CANCEL at the bottom [cmds].
- Position and width are shared by all commands: the next dialog opens where the user left the last one; height follows the inputs [cmds] (also an Autodesk API expert, *unofficial*: [fpos]). Per session only: a moved dialog goes back to the right when Fusion restarts (*unofficial*, [fside]).
- Default side: the help doesn't say. Forum users say dialogs open on the right; a reply from Autodesk staff in the same thread says the left (forum, conflicting: [fside]).
- OK stays disabled until the inputs are valid; an unparseable value turns red and disables OK [cmds] [inputs].
- Preview: most commands preview their result; each input change discards the last preview and builds it again [cmds].
- Field types [inputs]: value inputs with units (length, angle), with a drop-down of previous values and a Measure option; selection boxes; drop-downs (checkbox list, labelled icons, text list; Extrude's Direction, Operation, and Extents are labelled-icon drop-downs); checkboxes and toggle buttons; button rows; radio groups; sliders; spinners; collapsible groups; tabs; tables (Loft's profile list); text boxes.
- Labels sit on the left, controls on the right; an input may take the full width [inputs].
- Example, Extrude: Type, Profiles, Start, Direction, Extent Type, Distance, Taper Angle, Operation, Objects To Cut [extref]. A sketch with one visible profile is selected at once [extref].
- Example, Fillet: Type, then one row per selection set (edges, faces, or features) with its Radius Type and radius; `+` adds a set [fillet].
- In-canvas manipulators: a distance input shows an arrow in the canvas that drags its value; an angle input shows a draggable widget; a direction input shows an arrow that flips; a triad moves, rotates, and scales [inputs]. Fillet shows radius handles [fillet]. A manipulator hides while its input is hidden or disabled [inputs].
- In-canvas value boxes beside a manipulator: not described in Fusion's help. (Inventor's help describes such a box; that isn't Fusion.)

## Combine

Read on 2026-11-08 from [combine] and [combref].

- Design > Solid > Modify > Combine opens the Combine dialog. The steps: select the Target Body in the canvas, then the Tool Bodies, then choose the Operation, then OK [combine].
- Its inputs, in order [combref]:
  - **Target Body**: the body being acted on.
  - **Tool Bodies**: the bodies that change it.
  - **Operation**:
    - Join: one solid body of them;
    - Cut: the Tool Bodies' volume removed from the Target Body;
    - Intersect: the overlapping volume kept, as one body [combine].
  - **Objects To Cut**: offered when a cut is edited, to cut the bodies chosen when it was made or the bodies visible now.
  - **New Component**.
  - **Keep Tools**: keeps the Tool Bodies after the combine [combine].
- If the result is hidden behind the tool bodies in the canvas, hide those in the browser [combine].
- The help doesn't say whether a body selected before the command fills the Target Body, nor whether Tool Bodies becomes the active box once the Target Body is chosen. Its steps take them in that order.

Silico's app follows its words: the box labels Target Body and Tool Body, the second singular since each of Silico's booleans takes one tool (docs/ux/solidworks.md, *Combine*). Its commands are the prototype's Union, Subtract, and Intersect, one button each, in place of an Operation choice. It has no Keep Tools, since Silico's booleans always consume both bodies, and no New Component.

## Patterns and mirror

Read on 2026-11-09 from [rectpat], [patref], [mirref], [mirror], and [patterns], for M6.0 (docs/roadmap/m6-features.md, *Notes for docs/ux*).

- **Opening the command:** "Click Design > Solid > Create > Pattern > Rectangular Pattern". The dialog opens with its *Type* set, and a tip offers to "Select a different pattern Type on the fly to switch from a Rectangular Pattern to a Circular Pattern or Pattern On Path". Another tip: "To create a Rectangular Pattern in only one direction, set the Quantity value for Axis 2 to 1". Once directions are chosen, "two perpendicular quantity manipulators display in the canvas" [rectpat].
- **The dialog's inputs,** in order [patref]:
  - *Object Type* (Faces, Bodies, Features, Components, Construction Geometry);
  - *Objects*;
  - *Axes*, "one or more linear objects" (circular: *Axis*, "a linear or circular object");
  - *Distribution*: Extent or Spacing (circular: Full, Partial, or Symmetric);
  - *Quantity*, *Distance*, and *Direction* (One Direction, or Symmetric);
  - *Compute Type*, for Features only: Optimized, Identical, or Adjust;
  - *Suppression*: "Check to display a suppression checkbox over each pattern instance in the canvas. Uncheck instances to remove them from the pattern."

  The page doesn't say whether *Quantity* includes the original. Silico takes SolidWorks' count.
- **Mirror:** *Object Type*, *Objects*, *Mirror Plane* ("Select a plane or planar face to mirror objects across"), *Compute Option* (Features only), and *Operation* ("Select whether to create a new body or join the mirrored body with the original body") [mirref]. It's opened from *Create > Mirror* on the Solid tab [mirror] [patterns].
- **What Silico takes:** the labels and layout are Fusion's. The behavior is SolidWorks': the count includes the original, a skip goes by instance, and every pattern is a geometry pattern (docs/ux/solidworks.md, §5, *Patterns and mirror*). There's no *Compute Type* and no *Operation* (docs/roadmap/m6-features.md, open decision 7), and no Faces, Components, or Pattern on Path. The quantity manipulators wait until Silico's dialogs have manipulators.

## Shell

Read on 2026-12-03 from [shell] and [modify], for docs/ports/shell.md (docs/roadmap/m6-features.md, *Study*).

- **Opening the command:** "Click Design > Solid > Modify > Shell" [shell]. "When you shell a body, a Shell feature appears in the Timeline" [modify].
- **What it does:** "You can offset the walls of a solid body to the inside, outside, or in both directions. You can create a hollow solid body, or remove faces to form an opening" [modify].
- **The inputs,** in the order the help's steps give them (it gives no picture of the dialog's rows) [shell]:
  - *Type*: "Sharp Offset: Creates sharp offset corners", or "Rounded Offset: Creates rounded offset corners";
  - what to shell: "Faces: In the Canvas select faces to remove to create an opening and shell the body", or "Body: In the Browser, select a solid body to create a hollow body without removing faces";
  - *Direction*: "Inside: Offsets the faces toward the inside of the solid", "Outside", or "Both";
  - *Inside Thickness* and *Outside Thickness*, through "the manipulator handles in the canvas, or enter exact values".
- **Tips:** "Use Rounded Offset type to create a full or partial result that you can modify with surface tools", and "In the Extrude tool, you can use the Thin Extrude type to achieve a similar result" [shell]. The page's tip on *Tangent Chain* speaks of edges and the chamfer tool, and reads as copied from Chamfer's page, so it isn't taken for the shell's behavior.
- **The help doesn't say** which thickness rows show for which *Direction*, the defaults, or what happens when a shell fails.
- **What Silico takes:** the layout and labels are Fusion's: *Type* as `join` (Sharp Offset is OCCT's intersection join, Rounded Offset its arc), the faces picked in the canvas, *Direction*, and one *Thickness*. The behavior is SolidWorks' (docs/ux/solidworks.md, §5, *Shell*). *Both* and a hollow *Body* wait (docs/ports/shell.md, decisions 2 and 4), as does a manipulator, until Silico's dialogs have them.

## Hole

Read on 2026-12-03 from [holeref], [holecreate], and [holes], with two support articles, [holepts] and [cbcustom], for docs/ports/hole.md (M6.13).

- **What it makes:** "Hole defines a simple, counterbore, or countersink drilled hole", from "Design > Solid > Create > Hole" [holeref].
- **The dialog's inputs,** in order [holeref]: *Placement*, *Face/Point*, *References*, *Extents*, *Hole Type*, *Hole Tap Type*, *Threads Library*, *Drill Point*, *Depth*, *Diameter*, *Tip Angle*, *Counterbore Depth*, *Counterbore Diameter*, *Countersink Diameter*, *Countersink Angle*, *Flip Direction*, and *Objects to cut*.
  - *Placement*: "Select At Point (Single Hole) or From Sketch (Multiple Holes)". *References*, "Available when At Point is active. Select edges to position the hole."
  - *Face/Point*: "Enables the selection of a face or points to place holes", with "Hold Ctrl (Windows) or Command (MacOS) to select multiple points when From Sketch is active."
  - *Extents*: "Select Distance, To, or All." *Flip Direction*: "Reverses the direction of the hole."
  - *Hole Type*: "Select Simple, Counterbore, or Countersink." *Hole Tap Type*: "Select Simple, Clearance, Tapped or Taper Tapped."
  - *Drill Point*: "Select Flat, or Angle", with *Tip Angle*, "the angle of the drill point for the hole". *Depth*: "Specifies the depth of the hole."
- **Points first:** "Preselect one or more points, or a selection set, before you start the Hole command. Your selections carry into the dialog so you do not need to select them again" [holecreate]. Autodesk's article on placing holes: "Create a sketch on a face of the body. Place Points and dimension them. Finish the Sketch. Start the Hole command. Under Placement, select From Sketch. Place the holes on the desired points" [holepts].
- **In the canvas:** "Drag the center point, edge, and depth manipulator handles to move and resize the hole after you place it, or enter exact values", and "Use the dimension and settings preview in the Hole dialog to fine tune your settings" [holecreate]. "To edit a hole … right-click the hole in the browser and click Edit Hole" (the same page).
- **Sizes:** the help names no standard, size, or fit. A support article does: "The "Hole Tap Type" is set to "Clearance" which has a value based on the Standard, Fastener Type, Size, and Fit", and the counterbore's values "are greyed out" until the type is Simple [cbcustom]. Tapped holes take a thread type, size, and design, and "Check the Modeled checkbox to preview the thread" [holecreate].

**What Silico takes:** the dialog's words and order, and its diagram of the dimensions. *Placement* is From Sketch only: a hole's positions are its sketch's points, drawn in sketch mode, as the Hole Wizard's Positions tab draws them (docs/ux/solidworks.md, §5, *Hole Wizard*). *Extents* is Distance or All (Silico's `blind` and `through_all`), *Hole Type* Simple, Counterbore, or Countersink, and *Hole Tap Type* Simple, Clearance, or Tapped, the last two filling the diameters from a cited table (docs/ports/hole.md); Taper Tapped, modelled threads, and *To* wait (hole.md, *Not in M6.12*). *Objects to cut* waits for bodies.

The help doesn't give the drill point's default angle, whether the depth runs to the shoulder or the tip, whether a whole sketch can be picked or which of its points count, or what happens to a point off the body.

## Construction planes

Read on 2026-12-12 from [construct] and each plane command's page, for docs/ports/construction-planes.md.

- **One dialog:** every plane command opens the *Construction Geometry* dialog with *Type* Plane and its *Method* set: "The Construction Geometry dialog displays, Type is set to Plane and Method is set to Offset" [offplane]. The release notes date it: January 2026, "Introduced a Unified Construction Geometry workflow that consolidates planes, axes, and points"; April 2026, "Added perpendicular plane option"; July 2026, "Added offset controls during Construction Plane creation" and "Added resize controls for Construction Planes and Construction Axes" [relinc].
- **What they're for:** "Construction planes help you create sketches and bodies where planar faces do not already exist" [construct]; "Use planes as the input for other tools, like the cutting tool for the Split Body tool" [offplane].
- **An Offset on most:** "Most Construction Plane commands include an Offset input in the Construction Geometry dialog. Enter a value to offset the plane from its computed position. The Offset value is saved with the construction plane feature … Offset is not available for Midplane or Perpendicular Plane" [construct].
- **The methods,** each page's inputs in order, every one ending with *Resize* ("Default: Size the plane to fit the selected geometry", "Extended: Size the plane to fill the current view") and OK:
  - *Offset Plane* [offplane]: "In the canvas, select a face or plane to offset from"; *Extent*, "Distance: Offsets the face or plane to a distance that you specify" ("Drag the manipulator handle in the canvas, or specify an exact value") or "To Object: Offsets the face or plane to a sketch point or vertex that you select"; then *Offset*.
  - *Plane At Angle* [angleplane]: "In the canvas, select a linear edge or axis that will lie on the plane"; *Extent Type*; "Drag the Angle manipulator handle in the canvas, or specify an exact value"; then *Offset*. "To change the angle or the selected edge or axis later, select the plane in the Timeline or Browser and use Edit Feature."
  - *Plane Through Three Points* [threepts]: "select the first vertex or snap point", the second, and the third; then *Offset*. "To change any of the three locations after you create the feature, select it in the timeline or browser and use Edit Feature."
  - *Plane Along Path* [alongpath]: "select an edge, sketch line, chain of connected edges, or construction axis to use as the Path"; *Extent Type*, "Proportional — Specify the distance as a proportion of the path length", "Absolute — Specify the distance as a physical measurement along the path", or "To Object"; the result is "normal to the path at the location you chose". "Use the Proportional distance type when you want the location of the construction plane to adjust when you change the size and shape of the path."
  - *Tangent Plane* [tanplane] (a cylindrical or conical face, an optional reference, an angle), *Midplane* [midplane] ("positioned an equal distance from each face or plane you selected", no *Offset*), *Plane Through Two Edges* [twoedges] ("If a mathematical plane doesn't exist with both edges or axes, you cannot select the second edge or axis"), and *Perpendicular Plane* [perpplane], served at the old *Plane Tangent to Face at Point* page's address.
- **Names in the canvas:** "Each construction plane and origin plane (XY, XZ, YZ) shows its name on the canvas" [construct], switched by "Display Settings > Object Visibility", "Construction Plane Names or Origin Plane Names" [planenames].
- **The help doesn't say** which side a positive distance or angle goes, which *Extent* is the default, what an angle is measured from, what happens with three collinear points, or what a plane does when its reference is deleted. No plane page has a flip.
- **What Silico takes:** the dialog, *Type* Plane with its *Method*, and four methods' words and order: *Offset* (Distance only), *At Angle* (its edge or axis, then a plane it's measured from, which SolidWorks' At angle takes and Fusion's page doesn't name), *Through Three Points* (vertices), and *Along Path*'s Proportional, on one edge, written `normal_to_edge` (docs/ports/construction-planes.md, decision 2). Each plane's name in the canvas. Behaviour follows SolidWorks (docs/ux/solidworks.md, §5, *Reference planes*). *To Object*, the other methods, a chain path, and an *Offset* on every method wait (construction-planes.md, *Not in the first cut*).

## Coil

Read on 2026-12-12 from [coil] and [coilsolid], with the thread pages [holes], [thread], and [threadadd], for docs/ports/helix.md.

- **A primitive:** "The Coil tool creates a solid body in the shape of a primitive helix in Fusion", from "Design > Solid > Create > Coil" [coil]. It's placed as a cylinder is: "In the canvas, select a plane or planar face", "Place the center point of the coil", then "Place a point on circumference of the coil, or specify an exact Diameter value" [coilsolid].
- **Its rows** [coil]:
  - *Type*: "Revolution And Height", "Revolution And Pitch", "Height And Pitch", or "Spiral" ("using the same settings as the Revolution And Pitch coil type, without an Angle value");
  - *Rotation*: "Click to switch the rotation of the coil from clockwise to counterclockwise, or vice versa" (the task page says instead that it rotates the coil "90 degrees around the Y axis" [coilsolid]);
  - *Radius* (the task page's *Diameter*): "from the center of the coil to the center of the profile";
  - *Revolutions*, *Height* ("from the center of the profile at the start to the center of the profile at the end"), *Pitch* ("the elevation gain of each revolution of the helix"), and *Angle*, "the taper angle for all coil types except spiral";
  - *Section*: Circular, Square, Triangular (External), or Triangular (Internal), with *Section Position* Inside, On Center, or Outside, and *Section Size*;
  - *Operation*: Join, Cut, Intersect, New Body, or New Component.
- **Manipulators:** "Drag the Diameter manipulator handle in the canvas", and each *Type*'s own (Revolutions, Height, Pitch, Angle) [coilsolid].
- **Threads** are their own tool, "cosmetic or modeled on the geometry", with "Direction Specify to create right hand or left hand threads" [thread]; "You may want to model a thread if you are 3D printing your part" [threadadd].
- **The help doesn't say** the defaults, any limits, which way the coil rises from its plane, or what happens when the section meets itself.
- **What Silico takes:** the dialog's words and order for *Type* (its three helix types) and *Rotation*, as *Hand*, and *Operation* as the two types, `helix` and `helix_cut`. Not the primitive: the profile is a sketch's and the axis a line in it, as SolidWorks' sweep and FreeCAD's helix take them (docs/ports/helix.md, decision 1), so *Section*, *Section Position*, *Section Size*, and *Radius* aren't rows; the profile's sketch is. *Angle* and *Spiral* wait (helix.md, *Not in the first cut*).

## Draft

Read on 2026-12-12 from [modify], [draft], and [draftref], for docs/ports/draft.md.

- **What it does:** "The Draft tool applies a fixed or parting line draft angle to rotate planar faces on a solid body", "to create parts that are manufactured using an injection molding or metal casting process", and "When you add a draft, a Draft feature appears in the Timeline" [modify]. It's opened from "Design workspace, Solid tab, select Modify > Draft" [draft].
- **The dialog's inputs,** in the reference's order [draftref]:
  - *Type*: "Fixed Plane: Select a fixed plane to draft from", or "Parting Line: Select a parting tool to define a line to draft from";
  - *Pull Direction*: "Select a plane or face to define the pull direction";
  - *Angle Mode* (Fixed Plane only): "Relative: Apply the draft angle relative to the angle of the selected faces. This is the default", or "Absolute: Apply the draft angle from the Pull Direction, regardless of any existing draft on the selected faces";
  - *Parting Tool* (Parting Line only);
  - *Faces*: "Select faces to draft";
  - *Tangent Chain*: "Check to automatically select tangentially connected geometry";
  - *Flip Pull Direction*: "Click to flip the pull direction of the draft, or click the pull direction manipulator in the canvas";
  - *Angle*: "Specify the draft angle, or adjust the angle manipulator in the canvas";
  - *Draft Sides* (Fixed Plane): One Side, Two Side ("a different angle for each side"), or Symmetric ("a single angle for both sides").
- **The steps** give the same rows in the order Type, *Pull Direction* ("To flip the pull direction, click the pull direction manipulator in the canvas"), the faces, *Draft Sides*, *Angle Mode*, then the angle, and "Click OK. The draft angle displays on the solid body in the canvas" [draft].
- **Editing:** "In the Timeline or Browser, double-click the draft feature, or right-click it and select Edit Feature. The Draft dialog displays with Faces active so you can change the face selection" [draft].
- **Tips:** "Hold Ctrl (Windows) or Command (MacOS) to modify the selection set once the Draft tool preview displays on the body in the canvas", and "You can uncheck Tangent Chain if you do not want to include tangentially connected geometry when you select faces" [draft].
- **What Silico takes:** the layout and labels are Fusion's: *Pull Direction* as the neutral plane (one plane gives the pull and the line each face turns about, as Fusion's Fixed Plane and SolidWorks' neutral plane both do), *Faces*, *Flip Pull Direction* as `reversed`, and *Angle*. *Tangent Chain* picks faces in the dialog; OCCT drafts a face's tangent faces with it whatever is picked (docs/ports/draft.md, decision 4). The behaviour is SolidWorks' (docs/ux/solidworks.md, §5, *Draft*), with one difference from Fusion's default: OCCT's draft is *Absolute*, every face set at the angle from the pull whatever its tilt before, and Silico takes it so (draft.md, decision 3). *Parting Line*, *Two Side* and *Symmetric*, and the manipulators wait.
- **The help doesn't say** the default angle, its limits, what *Relative* does to a face already square to the pull (where the two modes agree), or what happens when a face can't be drafted. Its "rotate planar faces" [modify] says nothing of curved faces, which a tangent chain can hold.

## Sweep

Read on 2026-12-12 from [sweepref] and [sweephow], for docs/ports/sweep.md.

- **What it makes:** "The Sweep tool creates a solid body from a profile, planar face, or body swept along a path", from "Solid > Create > Sweep" [sweepref] [sweephow].
- **The dialog's inputs,** in order [sweepref]:
  - *Type*: "Single Path : Sweeps the selected profile along the path", *Path + Guide Rail*, *Path + Guide Surface*, or *Solid Sweep*;
  - *Profile*, *Path*, and *Chain Selection*, "Check to automatically select tangentially connected geometry";
  - *Distance*, "measured in percentage of the total distance. Range: 0.00-1.00";
  - *Taper Angle* and *Twist Angle*;
  - *Orientation*: "Perpendicular : Orients the swept body perpendicular to the path", or "Parallel : Orients the swept body parallel to the path";
  - *Operation*: Join, Cut, Intersect, New Body, New Component.
- **The help doesn't say** what the defaults are, what a path with a sharp corner does, or how a failed sweep reports.
- **What Silico takes:** the dialog's layout and words for Single Path: *Profile*, *Path*, *Orientation* (Perpendicular is `follow`, Parallel `fixed`), and *Operation* as Join or Cut (`sweep`, `sweep_cut`). *Distance*, taper, twist, guide rails, and solid sweeps wait (docs/ports/sweep.md, §7).

## Loft

Read on 2026-12-12 from [loftref] and [lofthow], with [offplane] and [construct], for docs/ports/loft.md.

- **What it makes:** "The Loft tool creates a smooth solid body that transitions between two or more sketch profiles or planar faces", from "Solid > Create > Loft" [loftref] [lofthow].
- **Profiles:** "Select the sketch, edge, or face for the profile", in a table, and "Reorder Click to change the order of the profiles in the Loft" [loftref].
- **End conditions** for the first and last profiles: Free ("No end condition applied"), Direction ("an angle measured off the sketch plane"), Tangent, Smooth, and for a point, "Sharp Transitions to a sharp point" or Point Tangent [loftref]. The how-to page names them otherwise: Connected, Direction, Connected (G0), Tangent (G1), Curvature (G2) [lofthow].
- **Rails and a centerline:** "Rails must intersect each section, and must terminate on or beyond the first and last sections"; "A centerline is a type of rail to which the Loft sections are held normal" [loftref].
- **Closed:** "Check to connect the first and last profiles to each other and create a closed loop Loft" [loftref].
- **Matching corners:** "When you loft between closed profile sections with matchable corner geometry, Fusion maps the matching corners between sections in a predictable, repeatable way. Section orientation is determined automatically based on corner geometry. This behavior applies to closed sections with matching numbers of corners" [loftref].
- **Tangent Edges:** Merge or Keep [loftref]. **Operation:** as the sweep's [lofthow].
- **Offset Plane,** where sections usually sit: "Construct > Offset Plane"; "select a face or plane to offset from"; *Distance*, "Offsets the face or plane to a distance that you specify", or *To Object*; "The Offset value is saved with the feature" [offplane]. It "Creates a construction plane at a specified distance from an existing face or plane" [construct].
- **The help doesn't say** how profiles with different numbers of corners are matched, how inner loops pair, or the defaults.
- **What Silico takes:** the profile table with Reorder, *Closed*, and *Operation* as Join or Cut (`loft`, `loft_cut`); ruled as a row of its own, since Fusion has no ruled loft; corners matched by geometry, never by drawing order, as Fusion's "predictable, repeatable way" (docs/ports/loft.md, decision 3). End conditions, rails, and the centerline wait. The Offset Plane is open decision 9's.

## Parameters

Read on 2026-12-14 from [params], [paramref], [paramedit], [paramio], [paramunits], and [dims], for M7's parameters. The pictures described are the help's own.

- **Where:** "Design > Modify > Change Parameters", which "lets you create parametric equations that drive key dimensions, quantities, and other aspects of your Fusion design" [params]; the dialog it opens is titled *Parameters* [paramedit].
- **Two kinds, grouped in the table:** *User Parameters*, "that you create in the Parameters dialog and then reference in features and other parameter expressions", and *Model Parameters*, "automatically created when you create timeline features or define dimensions in your design", such as an extrude's distance [params]. Model parameters sit under their component and feature: "expand the component and feature that you want to edit" [paramedit].
- **Favorites:** "Favorites display in a list at the top of the parameters table"; a parameter named while modelling "is automatically" added to them [params] [paramref].
- **The top of the dialog,** in the reference's order [paramref]:
  - *Sort In Timeline Order*, "to restore the list of parameters to timeline order";
  - *Filter User Parameters* and *Filter Favorite Parameters*, two filter buttons;
  - *Search*, "Type to search and filter parameters";
  - *+ User Parameter*, "Click to open a dialog and create a new User Parameter".

  *Export Parameters* and *Import Parameters* (a CSV of the user parameters) are buttons of the dialog too [paramio]; the help doesn't say where they sit.
- **The table's columns,** in order [paramref]: *Parameter*, "information to identify the parameter and the operation it belongs to"; *Name*; *Unit*; *Expression*, "the value, equation, or function"; *Value*, "the calculated value based on the expression"; *Comments*. Clicking a header sorts by it [params]. Name, Expression, and Comments are edited in their cells [paramedit].
- **The bottom:** *Automatic Compute*, "on by default", "automatically updates the design in the background as you edit parameters", unchecked "to pause updates and reduce compute time" [params]; and *Apply*, which the reference calls "Available when Automatic Compute is checked" [paramref]; since unchecking the box pauses updates, the reference may mean unchecked, and the help doesn't settle it. OK closes it, "and the design computes to reflect the changes" [paramedit].
- **Add User Parameter** is a dialog of its own: *Name* ("a unique name"), *Expression*, an optional *Comments*, and a list of *Unit* types, then OK [paramedit].
- **Names** "can contain these symbols: _ Underscore, " Double Quote, $ Dollar symbol, ° Degree symbol, µ Micro symbol" [paramref]; nothing else about letters, digits, or case.
- **Renaming:** "When you edit a parameter, the edit automatically updates anywhere it is referenced in the design. For example, if you update a parameter name, it will update in any expressions that reference it" [params].
- **A parameter made on the fly:** in a tool's value field, in the canvas's floating field or the dialog's, typing `Width=50` or `Length=Width*2` makes a named model parameter, added to Favorites [paramedit].
- **Suggestions while typing:** "Fusion automatically suggests parameters when you click inside a compatible value field and start typing" [params]. The pictures show a drop-down under the field, in the dialog (an extrude's *Distance* holding `B`) and in the canvas (`Height=2*B`): each row an icon, the parameter's name in bold, and where it comes from in grey (`Sketch1.Linear Dimension-3`), cut off with an ellipsis [params].
- **The fx toggle:** "In the parameter text field, click [the Change Parameters icon] to switch between the parameter's expression and its value" [paramedit]. Its animation shows the field holding `Width*2` with a grey italic *fx* at its right end, and a vertical ⋮ button after the field.
- **Sketch dimensions:** a dimension's value may be a number, "an existing dimension to reference it as a parameter" by clicking it, or "a mathematical expression that contains values, parameters, or a mix of both", accepted with Enter; double-clicking edits it. *Toggle Driven* turns a dimension whose "expression only references Driving dimensions" into "a static value", not recovered by toggling it back; driven dimensions may be referenced, but not in Tangent or Offset dimensions [dims].
- **Syntax** [paramref]:
  - operators `+ - % * / ^ ( )`, and `;` between a function's arguments: "do not use comma";
  - precedence, highest first: parentheses, `^`, negation, `*` and `/`, `+` and `-`;
  - constants `PI`, `E`, `Gravity` (980.665 cm/s^2), `SpeedOfLight`;
  - comparisons `> < >= <= == <>`, and `if(test; then; else)`, `and`, `or`, `not`;
  - `cos`, `sin`, `tan` and their hyperbolic forms (an angle to a unitless value), `acos`, `asin`, `atan` and theirs (unitless to an angle), `sqrt`, `sign` ("Return 0 if negative, 1 if positive"), `exp`, `floor`, `ceil`, `round` ("Any value that ends with '.5' will round away from zero"), `abs`, `max`, `min`, `ln`, `log`, `pow` ("Decimal powers rounds at eighth decimal place"), and `random()`.
- **Units:** written after a value, as in `sin(15 deg)`, `sin(PI/4 rad)`, `500 mm` [paramref]. *Unit types* lists each type with its abbreviations and symbols (Length: `mm`, `cm`, `m`, `hm`, `micron`, `in`, `ft`, `yd`, `mi`, `nauticalMile`, `mil`; Angle: `rad`, `deg`, `grad`), with *No unit* and *Text* [paramunits]. For an imported CSV, "The unit type that results from a parameter expression matches the parameter's assigned unit type" is to be checked [params].
- **Text parameters** put a parameter or an expression in braces: `Part number {PartNumber}` [params].
- **The help doesn't say** how a dimension driven by an expression is drawn in the canvas, what deleting a parameter in use does, how an invalid expression or a circular reference shows, what unit a bare number takes, or any size or colour of the dialog.

## Assembly relationships

Read on 2026-12-24 from [asmrel], [joint], [asbuilt], [jtypes], [jorigin], [editjoint], [constrain], [contact], and [grounded], for docs/roadmap/m8-assembly.md.

- **Two ideas side by side.** A joint says what two components can do: joints "define motion between components, and only leave the required degrees of freedom open to create that motion", which "differs from other approaches like constraints or mates, which lock down available degrees of freedom" [asmrel]. *Constrain Components*, newer, is Fusion's mates: *Align* (coplanar, coincident, or concentric, by what's picked), *Angle*, *Center*, and *Tangent*, in sets, each row with an offset [constrain].
- **Where they show:** the browser's *Relationships* folder, with *Joints* and *Constraints* in it, each sub-assembly's joints in its own; and the timeline. A joint has an icon in the canvas too [asmrel].
- **The joint dialog, in order** [joint]: *Type* (Joint, Constraints, or Rigid Groups) and *Joint Type* (Joint or As-Built Joint); *Component 1* and *Component 2*, each a position mode and a snap; *Flip Axis* (Flip X, Flip Z); *Motion Type*; *Degrees of Freedom (n)*, a table of the three translations and three rotations with *Motion*, *Animate*, and *Offset* columns; *Motion Limits*, with *Minimum*, *Maximum*, and *Rest*; then the preview's switches, *Solve All Relationships* among them. "Component 1 typically moves to Component 2."
- **Joint types and what each leaves free** [jtypes]: Rigid 0, Revolute 1, Slider 1, Cylindrical 2, Pin-Slot 2 (a turn about one axis and a slide along another), Planar 3, Ball 3.
- **An as-built joint** is one between components already where they belong: the two components, a type, and one joint origin; nothing moves [asbuilt].
- **A joint origin** is a coordinate system: its planar face is XY, a white side for +Z and an orange one for −Z, red and green axes for X and Y. *Simple* snaps to a face, edge, or point; *Between Two Faces* centres it; *Two Edge Intersection* puts it where two edges would meet. One may be made on its own, for joints to use later [jorigin].
- **Editing** [editjoint]: *Edit Relationship*; *Drive Joints*, exact values typed or dragged by a manipulator; *Edit Motion Limits*; *Lock Motion*; *Suppress*; *Animate Joint*, which "ignores other joints", and *Animate Joint Relationships*, which doesn't; *Go to Home Position*. A joint's kind of relationship can't be changed once made.
- **Ground To Parent:** the first component made or inserted is grounded to its parent; one made Component 1 of a joint is ungrounded [grounded] [joint]. *Pin* fixes a component where it stands instead.
- **Contact sets** stop chosen components at touch while they move, and need "more computation than a motion joint" [contact].
- **The help doesn't say** how a relationship that can't be solved is shown, how redundant ones are treated, how many decimals a position keeps, or any size or colour.

## ViewCube and Navigation Bar

- ViewCube: a cube in a corner of the canvas [cube], the top right *(diagram)* [pzo].
- ViewCube clicks: drag to orbit; a corner gives an isometric view; a named face (Front, Top, Right) an orthographic view; the Home icon the home view [cube].
- ViewCube context menu: Go Home; Camera (Orthographic, Perspective, Perspective with Ortho Faces); Set current view as Home (Fit to View, Fixed Distance); Reset Home; Set current view as [Face]; Reset [Face]; ViewCube Size (Automatic, Large, Normal, Small, Tiny) [cube].
- Navigation Bar: a floating toolbar at the bottom of the canvas [nav], centred *(diagram)*.
- Its controls, in the help's order [nav]: Orbit (Free, Constrained; shows the last used), Look At (selected face, edge, or line parallel to the screen), Pan, Zoom, Fit / Zoom Window (shows the last used), Display Settings, Grid and Snaps, Viewports.
- Display Settings [nav]: Visual Style (Shaded; Shaded with Hidden Edges; Shaded with Visible Edges Only; Wireframe; Wireframe with Hidden Edges; Wireframe with Visible Edges Only), Environment, Graphics Preset, Effects, Object Visibility, Camera (the three above), Ground Plane Offset, full screen.
- Projection default (orthographic or perspective): not documented. Forum users report no setting for it and the camera reverting to Perspective (*unofficial*: [camforum]).

## Navigation defaults

- Preset: Preferences, General, "Mouse setup (pan, zoom, orbit)": Fusion (default), Alias, Inventor, PowerMill, SolidWorks, Tinkercad [prefs]. A 2024 Autodesk blog post calls it "Pan, Zoom, Orbit Shortcuts" [pzo].
- Fusion preset: zoom rolls the wheel (or Ctrl+Shift+middle drag); pan holds the middle button; orbit holds Shift and the middle button [prefs] [keys]. Orbit about a point: Shift+click+middle button [keys].
- SolidWorks preset as Fusion lists it: zoom Shift+wheel, pan Ctrl+middle (Cmd on macOS), orbit middle [prefs]. Navigation follows Fusion (M5.6); SolidWorks' own defaults aren't recorded.
- F6 fits the view [prefs]; double-clicking the wheel zooms to fit [pzo].
- Options named in the blog: reverse zoom direction, camera pivot (window centre or the part's focal point), trackpad gestures [pzo]. Whether zoom goes toward the cursor is not documented.
- Default modeling orientation: Z up; Y up is an option needing a restart [prefs].
- "Animate view transitions" animates named-view and sketch-view changes [prefs].

## Sketch mode

- Enter: Solid tab, Create Sketch, then pick an origin plane, a work plane, or a planar face [csk]. Edit: right-click the sketch in the browser or timeline, Edit Sketch [esk].
- The Sketch contextual tab and its Finish Sketch button are highlighted blue while the sketch is open [esk]. Its panels include Create (Sketch Dimension) [dims] and Constraints [cons]; constraints are visible by default [esk].
- Finish: Finish Sketch on the Sketch tab, or Marking Menu, Sketch, Finish Sketch [fin].
- Sketch Palette: a floating palette in the canvas [pal]. Top: Status: Under-Constrained or Status: Constrained [under]. Then the active tool's options, then: Linetype (Construction, Centerline), Look At, Sketch Grid, Snap, Slice, Show Profile, Show Points, Show Dimensions, Show Constraints, Show Construction Geometries, Show Projected Geometries, 3D Sketch [pal]; Find Under-Constrained, Compute Sketch, AutoConstrain [under].
- Colours: new geometry is blue, centerlines orange; fully constrained geometry turns black [fully] [dims]. Closed profiles have a blue shading (Show Profile) [pal].
- Points: an unconstrained end point is a white dot; spline fit points are grey; a point-to-point coincidence shows nothing; a point-to-curve coincidence shows the coincident glyph [coinc].
- Constraint glyphs: small icons beside the constrained curves (Horizontal/Vertical, Coincident, Tangent, Equal, Parallel, Perpendicular, Fix, Midpoint, Concentric, Collinear, Symmetry, Curvature) [cons] [fully] *(the example image)*. Their art isn't copied here.
- Dimensions: drawn in the canvas, with arrows and extension lines *(the example image)*; double-click to edit; Enter accepts [dims]. Driven dimensions are toggled from the right-click menu [dims].
- Over-constrained colour: not described in Fusion's help. (M5.11 colours by SolidWorks' states anyway.)
- Lines sharing an end: Fusion shows no coincident constraint where two or more lines share an end. To part them, right-click the line, not the point, and choose *Delete Coincident* (Autodesk's forum, *unofficial*: [delcoinc]).

## Measure

Read on 2026-11-25 from [measure], for sketch mode's Measure (docs/design/m5-ui/DESIGN.md, *Under review*).

- Inspect > Measure opens the Measure dialog. Select an object, and *Selection 1* expands with what fits it: an edge's Length, a face's Area and Loop Length, a circular edge's Diameter or Radius [measure].
- A second object expands *Selection 2*, then *Results*: how the two lie, such as the distance between two parallel faces, the angle between two angled lines or faces, or for two circular objects the distance between their centres with the minimum and maximum distances [measure].
- *XYZ Delta* sets the coordinate system of the XYZ measurements, or None. *Clear Selection* (a restart icon) clears the selections [measure].
- Tips: *Secondary Units* shows a second unit in parentheses. A result hovered highlights its measurement in the canvas, and a value clicked is copied. *Show Snap Points* shows snap points on a face, edge, or sketch curve [measure].
- Not documented: what a sketch line, arc, circle, or point shows on its own.

## Selection look

- Pre-highlight: entities valid for selection pre-highlight under the cursor [cmds]. Colours: not published. The style is a setting: "Selection display style" (Preferences, Graphics) and Selection Effect: Normal, Fast, Simplified, None (Display Settings) [prefs] [nav].
Lines below marked *behavior* are Fusion's, kept for reference only: selection behaves as SolidWorks' does (docs/ux/solidworks.md, §1), and where they differ, SolidWorks' governs.

- *Behavior.* Window selection is the default mode; others are Freeform (2) and Paint (3) [sel].
- *Behavior.* Window: drag left to right takes objects wholly inside; right to left takes objects inside or crossed. The area inside fills with a translucent colour [sel].
- *Behavior.* Freeform: [sel] says clockwise is window and counterclockwise crossing; [selmodes] says left-to-right and right-to-left, as for the rectangle. Conflict, unresolved.
- *Behavior.* Ctrl (Cmd) adds or removes; Shift only adds [sel]. Click and hold opens a depth list of the objects under the cursor [selobj].
- *Behavior.* Filters: Select, Selection Filters, a checklist (Bodies, Body Edges, Body Faces, Body Vertices, Sketch Curves, Sketch Points, Sketch Profiles, Work Geometry, and more) with Select Through [selfilt]. Priorities: Body, Face, Edge, Component, one at a time [selprio].
- The Select icon on the toolbar shows the current mode [selmodes].

## The look, as Autodesk publishes it

- Themes: Dark Blue, Light Gray, Fusion Classic, and Match Device Theme (September 2025) [rel25]; "Match OS" became the default in November 2025 [rel25] [themes]. Classic is to retire once the new themes match it [themes].
- Font: Autodesk's brand hub says its proprietary Artifakt "should also be used inside our product interfaces" [type]. It's licensed to Autodesk's employees and suppliers only [type], so Silico can't ship it. Fusion's help doesn't name its UI font.
- Colours, sizes, spacing, and density: not published. No help page, release note, or blog post read gives a hex value, panel width, row height, or font size.
- Autodesk's design system, Weave, publishes theme data under Apache-2.0 [weave]. No Autodesk page says Fusion's themes are that data, so this note takes no values from it.

## What `re_ui` 0.38.1 and egui 0.36.2 offer

Read from Rerun's source at tag `0.38.1` (`crates/viewer_support/re_ui`: `src/design_tokens.rs`, `src/lib.rs`, `src/list_item/list_item.rs`, `data/{dark,light}_theme.ron`, `data/color_table.ron`), egui 0.36.2 (`src/style.rs`, `src/containers/panel.rs`, `src/containers/frame.rs`, `src/memory/theme.rs`), and `egui_tiles` 0.17.1 (`src/behavior.rs`). Colours are the RON aliases resolved through the colour table, dark / light. Rows marked *re_viewer* are Rerun's viewer's own choices, not `re_ui`'s. A setting set by `re_ui` lands through `re_ui::apply_style_and_install_loaders`, which writes both themes' `egui::Style`.

| Fusion element | Setting | Value |
|---|---|---|
| Theme, Match OS default | `egui::Options::theme_preference` | `ThemePreference::System` by default; `re_ui` sets `fallback_theme = Dark` |
| UI font | `DesignTokens::set_fonts` (the family) and `set_text_styles` (the sizes), both private, applied by `apply_style_and_install_loaders` | Inter Medium (bundled, OFL-1.1); Body, Button, Monospace 12 px; Heading 16 px; token line height 16 px |
| Application bar | `DesignTokens::top_bar_height()`, `top_bar_margin()`, `top_panel_frame()`; `top_bar_color` | 28; 8 x 0; `#0d0d0d` / `#e0dfdf` |
| Toolbar buttons | `large_button_size`, `large_button_icon_size`, `small_icon_size` | 22, 12, 14 (no ribbon widget in `re_ui`) |
| Browser panel | `egui::Panel::left(..)`: `default_size`, `min_size`, `resizable` | egui: 200, 96, resizable; *re_viewer* blueprint panel: `min(0.35 w, 200)`, min 120 |
| Browser rows | `re_ui::list_item::ListItem`; `DesignTokens::list_item_height()` | 24 |
| Tree indent | `ListItem` children: `small_icon_size.x + text_to_icon_padding()`; `spacing.indent` | 14 + 4 = 18; `re_ui` sets `indent` 14 (egui 18) |
| Row hover / selected | `list_item_hovered_bg`; `visuals.selection.bg_fill` | `#272626` / `#eeeeed`; `#186ADD` both |
| Panel title (BROWSER) | `title_bar_height()`, `list_header_font_size()` | 24, 11 |
| Visibility eye | `re_ui::icons::VISIBLE`, `INVISIBLE` | Rerun's own SVGs |
| Timeline bar | `egui::Panel::bottom(..)`; `bottom_panel_frame()`, `bottom_bar_color` | egui: not resizable, min 20; margin 8 x 0; `#171717` / `#ffffff`; *re_viewer* time panel: collapsed 29, expanded `clamp(0.25 h, 150, 250)` |
| Error / warning marks | `visuals.error_fg_color`, `warn_fg_color`; `icons::ERROR`, `WARNING` | `#AB0116`, `#FF7A0C` both |
| Docked dialog | `egui::Panel::right(..)` | egui: 200; *re_viewer* selection panel: `min(0.45 w, 300)`, min 120, max 0.65 w |
| Floating dialog | `egui::Window` (`anchor`, `resizable`, `collapsible`); `window_fill`, `window_corner_radius`, `window_shadow` | `floating_color` `#212121` / `#ffffff`; 6; offset 0,15, blur 50 |
| Dockable panes | `egui_tiles::Behavior`: `tab_bar_height`, `gap_width`, `min_size` | 24, 1, 32 |
| Dialog rows | `re_ui::list_item::PropertyContent` (label left, value right); `re_ui::re_form` | as list items, 24 high |
| Value fields | `spacing.interact_size.y`; `visuals.text_edit_bg_color` | 15 (egui 18); `#212121` / `#eeeeed` |
| Invalid value | `visuals.error_fg_color` | `#AB0116` |
| OK / Cancel | `DesignTokens::button_primary`, `button_secondary`; `modal_button_width` | 50 |
| Item spacing | `spacing.item_spacing`; `button_padding`; `menu_spacing` | 8 x 8 (egui 8 x 3); 1 x 0 (egui 4 x 1); 1 (egui 2) |
| Margins | `view_padding()`, `panel_margin()`; egui `Frame::side_top_panel` | 12; 12 x 0; 8 x 2 |
| Corners | `small_corner_radius()`, `normal_corner_radius()` | 4, 6 |
| UI selection colour | `visuals.selection.bg_fill`; `selection.stroke` | `#186ADD`; `#f0f2ff`, width 2 (both themes) |
| Viewport hover / selection outline | `re_view::outline_config`: hover from `widgets.active.fg_stroke`, selection from `selection.stroke` | `text_strong` (`#ffffff` / `#000000`), width 2; `#f0f2ff`, width 2 |
| Window-select fill | nearest token `highlight_color` (no direct match) | `#186ADD` at alpha 120 / `#c2ccff` |
| Canvas background | `viewport_background` | `#000000` / `#ffffff` |
| Sketch axes (red X, green Y in [fully]'s image) | `axis_color_x`, `axis_color_y`, `axis_color_z` | `#ff6981`, `#00b266`, `#7a95ff` / `#ff3865`, `#009e5a`, `#5a81ff` |
| Scroll bars, tooltips | `spacing.scroll.bar_width`; `tooltip_width` | 6; 600 |

## Conflicts and gaps

- Freeform selection direction: clockwise/counterclockwise [sel] against left/right [selmodes].
- Shift on a click: Fusion's adds to the selection [sel]; SolidWorks' reverses selection through transparency, and Shift with a box adds (docs/ux/solidworks.md, §1). SolidWorks governs; M5.7 takes it from there. Fusion's Ctrl-click removing an item fills a gap SolidWorks' help leaves, for M5.0 to decide.
- Dialogs' default side: right (forum users) against left (one forum reply) [fside]; the help is silent.
- The visibility icon: an eye in the help [vis], a "light bulb" in the API docs [apivis].
- Not documented: projection default, zoom toward the cursor, selection and pre-highlight colours, the timeline's error and warning drawing, an over-constrained sketch colour, in-canvas value boxes, and every size, colour, and spacing value.

## Not covered

- The Timeline Marker and rolling back (out of M5, per the plan).
- The Data Panel, Fusion Home, the web client, hubs, projects, comments, and collaboration badges.
- The Autodesk Assistant panel and the Marking Menu's contents.
- Workspaces other than Design, and tabs other than Solid and Sketch.
- Assemblies: activation, Edit In Place, inserting a component, rigid groups, motion links, and interference (the pages cited under *Assembly relationships* are all that was read).
- Render environments, visual effects, multiple viewports, the grid's look.
- Keyboard shortcuts beyond navigation.
- Behavior of any tool (docs/ux/solidworks.md).
- Parameters: how a sketch dimension driven by an expression is drawn in the canvas (forum posts say it shows an "fx:" prefix, but the Autodesk Community thread found refused to load, HTTP 403, and no help page says so); what deleting a parameter that others use does (the API's `UserParameter.deleteMe` page, cited by search results, now returns 404); how an invalid expression or a circular reference shows in the dialog or the canvas; what unit a number written without one takes; where *Import* and *Export Parameters* sit; and the dialog's sizes and colours.

[iface]: https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GS-THE-FUSION-INTERFACE.htm
[basics]: https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GS-BASIC-OPERATIONS.htm
[ws]: https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GS-WORKSPACES.htm
[prefs]: https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GUID-878489CD-3A23-4303-8450-C2F4F8E410B1.htm
[keys]: https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GUID-F0491540-0324-470A-B651-2238D0EFAC30.htm
[nav]: https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GS-NAVIGATION-BAR.htm
[cube]: https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GS-VIEWCUBE.htm
[browser]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Designs/files/GUID-38F2A3B4-CE01-4375-A21D-4CC9A743B2A1.htm
[vis]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Designs/files/ASM-VISIBILITY.htm
[modes]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Designs/files/ASM-DESIGN-MODELING-MODES.htm
[tl]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Designs/files/ASM-USE-TIMELINE.htm
[sfs]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CREATE-SOLID-FROM-SKETCH.htm
[modify]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-MODIFY-SOLID-BODY.htm
[construct]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-TOOLS.htm
[inspect]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-INSPECT-TOOLS.htm
[insert]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-INSERT-TOOLS.htm
[extref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-EXTRUDE.htm
[fillet]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-FILLET-SOLID.htm
[combine]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-COMBINE.htm
[combref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-COMBINE.htm
[measure]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-MEASURE.htm
[delcoinc]: https://forums.autodesk.com/t5/fusion-design-validate-document/how-do-you-delete-coincident-constraints/td-p/5638019
[rectpat]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-9622573F-06FA-462F-AFA7-97CD0C7AA0C9.htm
[patref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-PATTERN.htm
[mirref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-MIRROR-DIALOG.htm
[mirror]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-77CE43FF-47C6-429A-B872-BA80B348CCC3.htm
[patterns]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-PATTERNS.htm
[shell]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-83A14252-0009-42AA-AE7E-435F595DE41B.htm
[draft]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-83C650C2-E602-4BBC-AC9A-AB9A96F07B72.htm
[draftref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-DRAFT.htm
[holeref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-3A76B269-8C8D-437B-8F4A-85D0B2BBA492.htm
[holecreate]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-0DFCBD4F-5130-4CC9-B1A7-23C88147752A.htm
[holes]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-HOLE-THREAD.htm
[holepts]: https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-place-holes-on-a-specific-point-in-Fusion-360.html
[cbcustom]: https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-set-custom-counterbore-diameter-and-depth-in-Fusion.html
[relinc]: https://help.autodesk.com/cloudhelp/ENU/Fusion-ReleaseNotes/files/FIC-REL-NOTES-INC.htm
[offplane]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-OFFSET-PLANE.htm
[angleplane]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-PLANE-AT-ANGLE.htm
[tanplane]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-TANGENT-PLANE.htm
[midplane]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-MIDPLANE.htm
[twoedges]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-PLANE-THROUGH-TWO-EDGES.htm
[threepts]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-PLANE-THROUGH-THREE-POINTS.htm
[perpplane]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-PLANE-TANGENT-TO-FACE-AT-POINT.htm
[alongpath]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-PLANE-ALONG-PATH.htm
[planenames]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-CONSTRUCT-PLANE-NAMES.htm
[coil]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-COIL.htm
[coilsolid]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-COIL-SOLID.htm
[thread]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-C37E8172-DE94-4EB0-AFE3-9D3172328441.htm
[threadadd]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-7BD8CD24-27C1-4427-8499-29CC6827B902.htm
[sel]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-SELECTION.htm
[selobj]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-SELECT-OBJECTS.htm
[selmodes]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-SELECTION-MODES.htm
[selfilt]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-SELECTION-FILTERS.htm
[selprio]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-SELECTION-PRIORITY-FILTERS.htm
[csk]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/SKT-CREATE-3D-SKETCH.htm
[esk]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/GUID-0EEF7073-6CDE-4E31-AF1A-0811F969F031.htm
[fin]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/SKT-FINISH-SKETCH.htm
[pal]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/GUID-4183A4B7-E002-4396-AD5A-7FF3C8B2F33A.htm
[under]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/SKT-FIND-UNDERCONSTRAINED.htm
[fully]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/SKT-FULLY-DEFINE-CONSTRAIN-SKETCH.htm
[coinc]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/GUID-685B9D79-E3BC-4EB8-AA4E-096A34E94249.htm
[cons]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/SKT-CONSTRAINTS.htm
[dims]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Sketch/files/SKT-CREATE-DIMENSIONS.htm
[cmds]: https://help.autodesk.com/cloudhelp/ENU/Fusion-360-API/files/Commands_UM.htm
[inputs]: https://help.autodesk.com/cloudhelp/ENU/Fusion-360-API/files/CommandInputs_UM.htm
[health]: https://help.autodesk.com/cloudhelp/ENU/Fusion-360-API/files/fusion_FeatureHealthStates.htm
[apivis]: https://help.autodesk.com/cloudhelp/ENU/Fusion-360-API/files/fusion_Sketch_isVisible.htm
[rel26]: https://help.autodesk.com/cloudhelp/ENU/Fusion-ReleaseNotes/files/FIC-REL-NOTES-INC.htm
[rel25]: https://help.autodesk.com/cloudhelp/ENU/Fusion-ReleaseNotes/files/FIC-REL-NOTES-2025.htm
[dock]: https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-dock-undock-toolbars-and-dialog-boxes-in-Fusion-360.html
[autohide]: https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/How-to-adjust-automatic-visibility-of-sketch-in-Fusion-360.html
[sketchinvis]: https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Sketch-becomes-invisible-after-extruding-it-in-Fusion-3560.html
[pzo]: https://www.autodesk.com/products/fusion-360/blog/quick-tip-pan-zoom-orbit-preferences/
[errblog]: https://www.autodesk.com/products/fusion-360/blog/quick-tip-fixing-errors-in-your-design/
[themes]: https://www.autodesk.com/products/fusion-360/blog/a-fresh-look-for-fusion-dark-and-light-mode-are-now-here/
[type]: https://brand.autodesk.com/visual-system/typography/
[weave]: https://github.com/Autodesk/hig
[fticons]: https://forums.autodesk.com/t5/fusion-support-forum/timeline-icons/td-p/10938599
[fpos]: https://forums.autodesk.com/t5/fusion-api-and-scripts-forum/the-way-to-control-command-dialog-positioning/m-p/12956032
[fside]: https://forums.autodesk.com/t5/fusion-design-validate-document/how-to-pin-menus-to-a-new-location/td-p/13152904
[camforum]: https://forums.autodesk.com/t5/fusion-design-validate-document/default-camera-view-keeps-switching-to-quot-perspective-quot/m-p/12740420
[sweepref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-REF-SWEEP.htm
[sweephow]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-SWEEP-SOLID.htm
[loftref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-EC6CECCD-55C1-4B08-95E4-5B1EEDE78D07.htm
[lofthow]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-LOFT-SOLID.htm
[params]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-MODIFY-PARAMETERS.htm
[paramref]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/GUID-76272551-3275-46C4-AE4D-10D58B408C20.htm
[paramedit]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-MODIFY-CHANGE-PARAMETERS.htm
[paramio]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-IMPORT-EXPORT-PARAMETERS.htm
[paramunits]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/DSN-REF-PARAMETERS-UNITS.htm
[asmrel]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-JOINTS.htm
[joint]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-CREATE-JOINT.htm
[asbuilt]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-CREATE-AS-BUILT-JOINT.htm
[jtypes]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/GUID-8818AE31-958A-4A59-989B-9875A174C67A.htm
[jorigin]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-JOINT-ORIGIN.htm
[editjoint]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/GUID-C0DCB65B-87F6-43AC-8A62-CC68B27EEB6E.htm
[constrain]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-CONSTRAIN-COMPONENTS.htm
[contact]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-CONTACT-SETS.htm
[grounded]: https://help.autodesk.com/cloudhelp/ENU/Fusion-Assemble/files/ASM-GROUND-TO-PARENT.htm
