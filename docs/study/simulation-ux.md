# Simulation, as SolidWorks and Fusion have it

A study note for Silico's simulation workspace, whose first release is a linear static stress study of one solid body, with natural frequencies next. It records what SOLIDWORKS Simulation does (behaviour) and what Fusion's Simulation workspace looks like (layout and visuals), as CLAUDE.md's rule has it, and never FreeCAD's UX. The UI prototype (docs/design/m5-ui/) is drawn from it. It decides nothing: what it recommends is in section 11, and what a document would have to hold is listed in section 10 for the design document to settle.

CalculiX, the mesher, and FreeCAD's FEM module will have notes of their own.

**Sources**, all read on 2026-12-24:

- The SOLIDWORKS 2027 Design Help's Simulation book (help.solidworks.com/2027, English, the current release, as docs/ux/solidworks.md uses). Every page cited was also read in the 2026 help. Two differ, neither in anything said here: the mesh page's warning on distorted elements, and a note on the plot settings page that discrete plots are slower. Keys start with `sw-`.
- Autodesk's Fusion help for Simulation (help.autodesk.com, unversioned, kept current). Keys start with `f-`.

Each line gives its page's key; the links are at the end. Text in quotation marks is the help's own. Nothing here comes from a forum, a reseller, or a running copy of either product: where the help is silent, the line says so.

## In brief

- **A study is a set-up kept with the model.** A document holds several. SolidWorks gives each a tab under the canvas and a tree of its own; Fusion gives each a node in the browser, one of them active. Both copy a study in one command.
- **The flow is the toolbar, left to right:** material, fixtures, loads, mesh, run, results. Neither product makes the user mesh first: running an unmeshed study meshes it.
- **Faces are the default pick for everything.** Fixtures and forces also take edges and vertices; pressure takes faces only; gravity takes a direction.
- **What stops a run is small and plain:** no material, a property missing that the study needs, no fixture or load where one is needed. Neither help lists these in one place, and they don't agree on a body that's free to move (section 5).
- **Neither product solves a study while it's being set up.** A run is a command, it goes on in the background, and it can be cancelled.
- **A change never deletes results.** They stay on show, marked as out of date, until the next run. A change of geometry or of mesh settings also makes the mesh out of date; a change of load, fixture, or material doesn't.
- **A result is a colour plot on a deformed shape whose scale is exaggerated and says so.** SolidWorks scales the largest movement to 10% of the model's largest dimension.
- **The traps are the help's own warnings:** a stress at a sharp corner that never settles, a body not held, a safety factor taken as a promise, and units.
- **Fusion's safety factor colours fail colour-blind users**, since red against green is what tells a part below its target from one that meets it [f-sf-light], and SolidWorks ships a colour scale "optimized for red-green color-blind users" [sw-chart] as an option, not the default. Silico should have one scale that everyone can read (section 11, U7).

## 1. The workspace and the study

### Entering and leaving

| | SolidWorks | Fusion |
|---|---|---|
| Where | An add-in: a Simulation CommandManager tab, and a tab for each study under the graphics area [sw-tree] | The workspace menu at the toolbar's left end: "Click and expand the workspace menu, then select Simulation" [f-flow] |
| The first time | *New Study* on the CommandManager opens its PropertyManager [sw-newstudy] | "A New Study dialog appears automatically, the first time you switch a model to the Simulation workspace" [f-flow] |
| What changes | The study's tree shows under the FeatureManager tree [sw-tree] | The toolbar becomes the study's: a Setup tab [f-setup], and a Results tab [f-results-tab]. The browser shows the studies [f-browser] |
| Leaving | The help doesn't describe it | The help doesn't describe it. Design is an entry of the same menu |

- Fusion's commands "are specific to each study type and change as you switch from one study type to another. To set up a study, work your way along the toolbar" [f-flow].
- Fusion's Setup tab, in order: Study, Simplify, Materials, Constraints, Loads, Contacts, Display, Solve, Manage, Inspect, Select [f-setup]. Its Results tab: Result Tools, Compare, Deformation, Display, Inspect, Solve, Manage, Select [f-results-tab].

### What a study is

- SolidWorks: "The Simulation study tree organizes an analysis study." A structural study has Fixtures, External Loads, and Connections folders, with Mesh and Results beside them; "Each restraint or load condition is represented by an icon in the Simulation study tree" [sw-tree] [sw-fixloads].
- Fusion: "A simulation study is the container for all the boundary and setup up conditions you need to set" [f-studies]. In the browser each study is a node whose default name holds a number and its type, and under it its materials, load case, contacts, mesh, and results [f-browser]. "loads, including gravity, and constraints are stored together in a Load Case" [f-loadcase].
- A study's results are files beside the model, never in it: SolidWorks saves "the results of each study" to a database file named from the document and the study [sw-fund].

### More than one, and copying one

- Both take several studies a document [sw-tree] [f-studies].
- SolidWorks' *Copy Study* asks for a name, a type, *Include Mesh*, and *Include Results*. The copy "is populated with all admissible loads and boundary conditions from the source study" [sw-copy].
- Fusion's *Clone Study* is a right click on the study. It "instantly creates new studies for the same simulation model, with the same study settings as the original study", and its page gives the reason: "set up the first study completely then clone it and make changes to your cloned study, such as different loads" [f-clone]. The clone has no results until it's solved [f-clone-task].
- Fusion renames by a double click, activates by a radio button that shows only on hover, shows the active one in bold, and deletes by a right click or the Delete key [f-studies].
- Running several: SolidWorks' *Run Specified Studies* lists each study with its Mesh Status ("OK or Out of Date") and Results Status ("OK, Failed, Running, or Out of Date") [sw-runspec]. Fusion's Solve dialog lists every study with a checkbox and its status [f-solve].

### Kinds of study

- SolidWorks' New Study lists 12 types under four headings; Static "to calculate the response of models on which loads are applied slowly", Frequency "to calculate the natural frequencies and mode shapes of models" [sw-study-pm].
- Fusion's New Study dialog has an icon for each type; choosing one shows "an image of a result, and a brief description of that study type" [f-newstudy].

## 2. The flow

| Step | SolidWorks | Fusion | What a user can leave out |
|---|---|---|---|
| Material | Taken from the part: "By default, the software uses the material assigned to parts in the CAD system" [sw-mat]; the study may use another | The design's, unless the study overrides it [f-mat] | Nothing: a study with none doesn't run |
| Fixtures | *Fixtures* folder, right click, or the CommandManager [sw-apply] | Structural Constraints [f-constraint] | Static studies need enough to hold the body [sw-input] |
| Loads | *External Loads*, the same [sw-force-pm] | Structural Loads [f-load] | "At least one" type of loading for a static study [sw-input]; none for frequencies [sw-freq-input] |
| Mesh | "If you run a study before meshing it, the software meshes the model and runs the study" [sw-running] | Made on solving, or by *Generate Mesh* [f-mfa] | The whole step |
| Run | *Run* on the CommandManager, or on the study [sw-running] | *Solve* [f-solve] | |
| Results | The default plots appear in the Results folder; a double click shows one [sw-static] | The Results tab opens by itself: "when you first solve a study, the results appear automatically" [f-job] | |

SolidWorks' static analysis assumes loads "applied slowly and gradually until they reach their full magnitudes", and that "if you double the loads, the response of the model (displacements, strains, and stresses), will also double" [sw-linear]. That holds only while the material obeys Hooke's law and the movement is small [sw-linear]. A user who doesn't know this reads a stress above yield as a real stress (section 9).

## 3. The set-up commands

### Material

- SolidWorks: a study "must define all material properties required by the associated analysis type". In the Material dialog, "A red description indicates the property is mandatory based on the active study type and the material model. A blue description indicates an optional property." [sw-mat]
- What a linear static study needs [sw-input]: Young's modulus always. "Poisson's Ratio (NUXY) is assumed to be zero if not defined" (Silico shouldn't copy that: a missing value should be said, not assumed). Density only for gravity or spin. "Compressive, tensile, and yield strength are used by failure criteria to assess failure. They are not used in calculating stresses."
- A frequency study needs density: "Note that density is a required material property" [sw-freq-input].
- Three ways to give one [sw-mat]: the part's, one from a library, or values typed by hand.
- Changing it in the study "does not update the material used in the CAD system" [sw-mat]. Fusion's study material also overrides the design's, with a drop-down for each component [f-mat].
- Fusion marks an unusable material with a yellow exclamation mark, the reason on hover ("One or more specified properties are missing or outside of allowable limits"), lets the user choose it anyway, and then won't solve [f-mat].
- Fusion's dialog also has a *Safety Factor* column: Yield Strength or Ultimate Tensile Strength, for each material [f-mat].

### Fixtures

| | SolidWorks (Fixture PropertyManager) | Fusion (Structural Constraints) |
|---|---|---|
| Kinds | *Standard:* Fixed Geometry, Immovable, Roller/Slider, Fixed Hinge. *Advanced:* Symmetry, Cyclic Symmetry, Use Reference Geometry, On Flat Faces, On Cylindrical Faces, On Spherical Faces [sw-apply] | One dialog, *Type:* Fixed, Pin, Frictionless, Prescribed Displacement, Remote [f-constraint-types] |
| Fixed | "sets all translational degrees of freedom to zero" for solids; vertices, edges, or faces; "no reference geometry is needed" [sw-fixed] | Three axis buttons say which directions are held. "By default, all directions are fixed, so all buttons are selected" [f-fixed] |
| Sliding on a plane | Roller/Slider: the face "can move freely into its plane but cannot move in the direction normal to its plane" [sw-apply] | Frictionless [f-constraint-types] |
| Turning about an axis | Fixed Hinge: "a cylindrical face can only rotate about its own axis" [sw-apply] | Pin: radial, axial, tangential, each on or off [f-pin] |
| Picks | Vertices, edges, and faces [sw-fixed]. The help doesn't say whether one fixture may mix them | "you cannot mix entity types in a single constraint application" [f-constraint] |

- On a solid, Fixed and Immovable are the same thing: a solid's nodes have three translations and no rotations [sw-fixed] [sw-rbm]. Silico has solids only, so one word is enough.
- SolidWorks lists what holds a solid and what doesn't. One vertex: no. A straight edge: no, "it can rotate about the fixed edge". One face: yes. Three faces square to each other, each held along its normal: yes [sw-rbm].

### Force

| | SolidWorks (Force/Torque) | Fusion (Structural Loads, *Type* Force) |
|---|---|---|
| Direction | *Normal* (faces only), or *Selected direction*: a face, edge, plane, or axis gives it, then a value along each of its directions [sw-force-pm] | *Normal*, *Angle* (from the last face's normal), or *Vectors* (Fx, Fy, Fz) [f-force] |
| Default direction | The help doesn't say | Planar faces Normal, curved faces Angle, edges and vertices Vectors [f-force] |
| Picks | Faces, edges, vertices, reference points | Faces, edges, vertices, of one kind |
| Value on several picks | "The specified force value is applied to each selected vertex, edge, face or beam" [sw-force]. The PropertyManager has *Per item* and *Total*; Total shares it by area or length, one kind of pick only [sw-force-pm] | Shared: "distributed, on a prorated basis, among all selected faces or edges". *Force Per Entity* gives each the whole value [f-force] |
| Reverse | A negative value, along an edge [sw-force-pm] | *Flip Direction* [f-load] |
| Units | SI, English, Metric, chosen in the dialog [sw-force-pm] | N, dyne, pound-force, and others [f-load-dialog]; *Override Units* in the dialog [f-load] |

- **The two disagree on several picks,** and it changes the answer: 100 N on each of three faces pointing the same way is 300 N under SolidWorks' *Per item*, and 100 N in Fusion. Whichever Silico takes, the dialog has to say the total.
- "if you apply a force that is normal to a full cylindrical face, the vector sum of the applied forces is zero" [sw-force]. A Normal force on a hole does nothing useful, and neither product warns of it.
- Fusion can keep a force to a circle within a face (*Limit Target*) [f-force]; in SolidWorks a face can be split first (*Splitting a Face*, listed at [sw-fixtures]).

### Pressure

- SolidWorks: *Normal to selected face*, or *Use reference geometry* for another direction; faces only for solids; a value in the chosen unit; nonuniform by an equation [sw-pressure-pm]. "The equivalent force magnitude generated by pressure is equal to the pressure value times the area of the face" [sw-pressure].
- Fusion: the same dialog as Force with its Type changed; faces only [f-load] [f-load-dialog].
- Neither help says whether a positive value pushes on the face or pulls. SolidWorks shows arrows as the value is typed (*Show preview*) [sw-pressure-pm].

### Gravity

- SolidWorks: pick a planar face, a plane, or an edge for the direction, and *Apply Earth's gravity* fills in the value; *Reverse direction* [sw-gravity-pm]. "make sure to specify the density" [sw-gravity].
- Fusion: gravity is a switch, not a thing to add. "Gravity is turned off by default for a new structural simulation study" [f-gravity-toggle]. On, "A yellow arrow displays at the center of the global coordinate system"; 9.807 m/s² [f-gravity]. *Edit Gravity* sets direction and size [f-gravity-edit].
- Both need a density, and Fusion says a body without one just isn't affected [f-gravity].

### Glyphs in the canvas

- SolidWorks draws a symbol for each fixture and load. Its options set one *Symbol size* and a colour for each kind, and *Preview symbols by default* shows them while the PropertyManager is open [sw-symbols]. Each PropertyManager also has its own colour, size, and *Show preview* [sw-force-pm]. The Fixed symbol draws "arrows ... for translations" and "discs ... for rotations" [sw-fixed]. The help doesn't give the default colours.
- Fusion's help describes gravity's yellow arrow [f-gravity] and no other glyph. It has no page on their colours.
- Fusion's *DOF View* paints each body by how well it's held: red not at all, yellow partly, cyan "potentially", green fully [f-dof].

## 4. The mesh

- SolidWorks' Mesh PropertyManager: a slider from Coarse to Fine, "The leftmost position (Coarse) sets the global element size to twice the default. The rightmost position (Fine) sets the global element size to half the default" [sw-mesh]. Under *Mesh Parameters*, in a unit the dialog sets: maximum and minimum element size, elements in a circle, growth ratio. The default mesher is the blended curvature-based one; the standard one takes a single size, suggested "based on the model volume and surface area" [sw-mesh].
- *Draft Quality Mesh* uses 4-node solids; the default, high quality, uses 10-node ones [sw-mesh] [sw-mesh-default]. The help's guidance is draft "for a quick evaluation" and high "for final results and for models with curved geometry" [sw-mesh-default].
- Fusion sizes as a share of the model: average element size 10% (5 to 10% recommended), minimum 20% of that, 60° at most of a curve an element, neighbours within 1.5 times each other, curved elements on [f-mesh].
- Fusion says what the choice costs: "Finer meshes take longer to solve (because there are more elements) but produce better results." [f-mesh]
- *Is the mesh fine enough?* Fusion: solve again with a finer one until the stress changes by "less than 1% or 2%", compared "on a consistent vertex of the original geometry", not at the maximum, wherever it moved to [f-converge]. An "overly coarse mesh results in underpredicted stresses" [f-converge]. Fusion can do the loop itself (Adaptive Mesh Refinement, off by default) [f-adaptive]; so can SolidWorks [sw-static].

## 5. Checks before a run

### SolidWorks: What's Wrong, and separate tools

- *What's Wrong* lists the study's errors and warnings: Type, Feature, Description, and a filter for each. "When there is an error with the study, you need to fix the error in order to run the study. When there is a warning with a feature, you can still run the study or view existing results." [sw-wrong]
- An error icon sits on the study and on the feature at fault; a warning icon on Results or Mesh "indicates that the results are not current or up-to-date" [sw-wrong].
- *Simulation Evaluator* checks that every body has a material, that Poisson's ratio isn't above 0.5, that the mesh's volume matches the model's, and that there's disk space for results [sw-evaluator].
- *Underconstrained Bodies* finds each free motion before a run: "Select one of the listed degrees of freedom (for example, Translation 1 or Rotation 1) to view an animated translation or rotation of the underconstrained bodies. A green arrow in the graphics area points to the direction of free movement" [sw-under]. An option runs it by itself [sw-detect]. With nothing free it says "the model is fully constrained" [sw-under].

### Fusion: one Pre-check behind the Solve button

- Solve's icon always shows the state [f-precheck]: red, "there are issues with the study inputs, and the study cannot be solved"; orange, "potential issues. The study can be solved, but the solver may issue warnings or errors"; green, "there are no issues". A click opens the list.
- It promises no more than it does: "The pre-check only validates that the standard inputs are present in the analysis. Always review inputs to ensure that intended simulation is being solved." [f-precheck]

### What stops a run and what warns

This is Silico's list, for one solid body and a static study. The last column says how much of each row the help backs; neither help has such a list, and a row marked *Silico's* is this note's own judgement.

| | Stops | Warns | Basis |
|---|---|---|---|
| No material, or no elastic modulus | x | | [sw-input] [f-mat] |
| No density, with gravity on | x | | *Silico's:* a load asked for would do nothing. SolidWorks says "make sure to specify the density" [sw-gravity]. In Fusion gravity just doesn't affect the body [f-gravity] |
| No yield strength | | x: no safety factor | *Silico's*, as the stress and the movement don't need it. Fusion won't solve with such a material: "the material strength must be specified for structural stress analyses" [f-mat]. SolidWorks solves, and greys the component in the safety factor plot: "not calculated for components that have no stress limit defined" [sw-fos] |
| Poisson's ratio of 0.5 or more | x | | [sw-evaluator] gives above 0.5 as invalid; at 0.5 the elastic equations divide by zero |
| Nothing held, or a motion left free | x | | *Silico's,* since with one body nothing else can hold it. SolidWorks says to stabilize the body "before you proceed with the analysis" [sw-under], and that its way round, soft springs, is "recommended NOT to use" in a final study [sw-rbm]. Fusion's check only warns: of "partially constrained groups", where contact holds the parts [f-tut-partial], and of no constraints at all, where its own way round, *Remove rigid body modes*, is on [f-tut-free]. It recommends that one [f-rigid], within limits [f-rigid-guide] |
| No load | x | | "At least one" [sw-input] |
| Loads that balance to nothing (a normal force on a whole hole) | | x | *Silico's,* from [sw-force]'s remark; neither product warns |
| A load or fixture whose face is gone | x | | *Silico's,* as every broken reference is an error there. Neither help says. SolidWorks' error icon is for a feature that "is invalid" [sw-wrong]; Fusion marks a load that "needs to be positioned in the model" with a warning [f-loadcase] |
| A sharp inner corner, or a load on an edge or a vertex | | x: the stress there won't settle | *Silico's.* SolidWorks finds these after a run [sw-hotspot] [sw-singular]; neither product warns before one |
| Not meshed yet | | | Neither: a run meshes it [sw-running] |

Neither help prints the messages word for word. The wording in the prototype is Silico's own.

## 6. Running

- SolidWorks: "When you run one or multiple Simulation studies, they run as background processes" [sw-running]. A solver window shows progress, memory, elapsed time, "degrees of freedom, number of nodes, number of elements", and warnings [sw-running]. Hovering over a running study's tab shows its status [sw-running].
- Fusion solves in the cloud. *Job Status* opens by itself and may be closed: one row a study, opening to "individual progress bars for each phase of the solution (such as Upload, Mesh, Solve, and Receive)" [f-job].
- Cancel, in Fusion: "During certain phases of the solution, you can cancel the analysis" [f-job]. SolidWorks' page doesn't say how to cancel.
- Success: Fusion opens the results by itself the first time [f-job]; SolidWorks makes the default plots, or updates the ones that exist [sw-static-default].
- Failure in the mesher: SolidWorks "gives a message and stops"; its *Failure Diagnostics* "lists and highlights the faces and edges that caused the failure" [sw-meshfail]. With its standard mesher it can try again by itself with elements 0.8 times the size (*Automatic trials*) [sw-mesh]. Fusion's advice is to remove slivers and short edges, then adjust the sizes [f-mesh-guide].
- Failure in the solver: Fusion's *Details*, then *Solve Details*: "solver errors and warnings, what is triggering the warnings, what you can do to resolve the issues" [f-job] [f-details]. SolidWorks keeps the solver's messages behind a right click on Results [sw-running].

## 7. What goes stale

SolidWorks draws the line [sw-remesh]:

| Change | Mesh | Results |
|---|---|---|
| Geometry | out of date | out of date |
| Mesh size, or a mesh control | out of date | out of date |
| Material | kept | out of date |
| A load or a fixture, added, changed, or removed | kept | out of date |
| The study's own options | kept | out of date |
| How a plot looks (range, scale, units) | kept | kept |

The last line follows from the plot options being the plot's own [sw-chart]; the help's list doesn't name it. The help contradicts itself on the mesh: "Any change in meshing options" needs a new mesh, and "Modifying options in the Mesh PropertyManager" doesn't [sw-remesh]. The table takes the first, for the options that change the mesh.

- **Out-of-date results stay on show.** SolidWorks: "you can still run the study or view existing results" [sw-wrong]. Fusion: "If the results are outdated, a warning icon appears, and the background color is highlighted in yellow" on the Results node, only "after" the study was solved once [f-browser].
- Running a study with an out-of-date mesh remeshes first, unasked [sw-remesh].
- Neither says which change did it. Silico can: the timeline and the `diff` command know (section 11, U5).
- "Loads and fixtures are fully associative and automatically adjust to changes in geometry" [sw-fixloads]. The help doesn't say what happens to a load whose face is gone, beyond the error mark.

## 8. Results

### The kinds

| Result | SolidWorks | Fusion |
|---|---|---|
| Stress | von Mises, principal, normal, shear, intensity; at nodes or by element [sw-stressplot] | von Mises, 1st to 3rd principal, normal, shear [f-stress] |
| Displacement | resultant (URES), and X, Y, Z [sw-static-default] | Total, X, Y, Z [f-results] |
| Safety factor | a wizard: criterion, limit, then the plot or "Areas below factor of safety" [sw-fos] | first of the results: yield over von Mises stress, or ultimate strength over the 1st principal stress [f-results] [f-sf-calc] |
| Reactions | a list for picked faces and the whole model [sw-reaction] | a plot, and a table for the picked entities [f-reactions-table] |
| Shown first | The default plots are options; the page lists no default [sw-static-default] | Safety factor [f-results] |

- von Mises stress "is always positive" [f-stress], so it says nothing of tension or compression.
- Displacement comes "for nodes only" [sw-dispplot]. "Not all displacement necessarily causes stress" [f-disp].

### Safety factor

- SolidWorks: "Factor of Safety (FOS) = σlimit / σvonMises", the limit the yield strength in most cases, or the ultimate strength, or the user's own, times a multiplication factor [sw-vm] [sw-fos]. That is one of four criteria: maximum von Mises, maximum shear (Tresca), Mohr-Coulomb, and maximum normal stress. *Automatic* takes the material's own, or Mohr-Coulomb if it has none [sw-fos].
- **The limit and the stress go together.** Yield strength is held against von Mises stress, and suits ductile metals. Ultimate strength is held against the 1st principal stress, and suits brittle materials [f-sf-calc]. Ultimate over von Mises is neither.
- "Areas of the FOS plot with values larger than 100 are shown with the color of the 100 value" [sw-fos], since the factor goes to infinity where the stress goes to nothing. The number worth reading is the smallest one, and SolidWorks shows it in its wizard's *Safety result* box [sw-fos].
- *Areas below factor of safety* paints the part below a chosen value red and the rest blue [sw-fos].
- Fusion's default is a three-colour plot: red below 2, green from 2 to 4, blue above 4, both limits the user's to change [f-sf-limits]. Beside it a panel says what that means and lists next steps [f-sf-light].
- Fusion declines to promise: "Autodesk, Inc. cannot dictate what safety factor you should achieve in your design work" [f-sf-info].
- Below 1, "Some sort of failure will occur (either permanent deformation or breakage)" [f-sf].

### Reactions

- What they're for: "The reaction forces in a particular direction should be equal in magnitude and opposite in direction to the total load applied in the same direction. Therefore, you can check reactions to verify that the model setup is correct." [f-reactions]
- Both list X, Y, Z, and the resultant, for the picked entities; SolidWorks lists the entire model's beside them [sw-reaction] [f-reactions-table].
- Solids have no rotational freedom, so moments are worked out from the nodes' forces, about a point that has to be named: the centroid of the picked entities in Fusion [f-reactions-table], the chosen coordinate system's origin in SolidWorks [sw-reaction].
- The total isn't sensitive to the mesh; one node's share is [f-reactions].

### The legend and its range

- Both draw a colour bar beside the model, with the result's name and unit, and the study and deformation scale beside it (SolidWorks' *Show plot details* [sw-chart]).
- Range: SolidWorks' is automatic or typed (*Max*, *Min*), with a colour of the user's choice for what lies outside it [sw-chart]. Fusion's has a slider and a box at each end, spreads the whole colour range over what's chosen, and always shows "The actual maximum and minimum result values" at the ends [f-legend-range].
- Colours: SolidWorks has Default, Rainbow, Grayscale, User Defined (up to 9), and "Optimized for Colorblindness"; 2 to 24 colours; *Flip*; and *Specify color for values above yield limit*, for von Mises stress [sw-chart]. Fusion's *Result Settings*, at the result's name over the legend: the number of colours (up to 256), units, a threshold slider, and for the safety factor which of its three plots [f-result-settings]. What lies outside a narrowed range is drawn as a wireframe [f-legend-hide].
- A double click on SolidWorks' legend opens its options [sw-chart].

### The deformed shape

- SolidWorks: *Automatic* scales "the largest deformation to 10% of the largest dimension of the smallest box that surrounds the model"; *True scale*; *User defined* [sw-stressplot].
- Fusion: Undeformed, Actual, and Adjusted at 0.5, 1 (the default), 2, and 5 times [f-deform].
- SolidWorks can lay the undeformed shape over it, as a translucent model (*Superimpose model on the deformed shape*) [sw-plotset].

### The highest and lowest, and probes

- SolidWorks: *Show min annotation* and *Show max annotation*, each a label with a leader [sw-minmax]. Fusion: *Show Min/Max* [f-minmax].
- SolidWorks' *Probe*, at a location: "the nearest node or element number, the value of the plotted result, and the global coordinates"; on selected faces or edges: sum, average, maximum, minimum, RMS; saved as CSV [sw-probe].
- Fusion's surface probe: the value follows the pointer, and a click leaves a tag, as many as wanted. "Changing the result updates the surface probe information" [f-probe].

### Animation

- SolidWorks: play, pause, stop, frames, speed; once, looping, or back and forth; saved as a video [sw-animate]. For a static study it's interpolated: "results are linearly interpolated for several frames" [sw-animate].
- Fusion: a bar along the canvas's bottom with the same controls, back and forth by default [f-animate-task].

### A report

- SolidWorks publishes a document with chosen sections: description, assumptions, model, study properties, units, materials, loads and fixtures, mesh, reactions, results (an image of each plot), conclusion [sw-report] [sw-report-sections].
- Fusion writes one HTML file: a cover, project details, and the studies with their set-up and results [f-report] [f-report-dialog].

### Natural frequencies (the next release)

- Loads and fixtures are optional; density isn't [sw-freq-input]. A load that puts the part in tension raises its frequencies, and one in compression lowers them [sw-freq]. SolidWorks counts loads always ("their effect will be considered") [sw-freq]; Fusion ignores them unless *Compute Preloaded Modes* is on [f-mfa]. A body with no fixture shows six rigid-body modes first, at 0 Hz [sw-rigidmodes].
- The number of modes is the setting that matters; 8 is Fusion's default [f-settings]. Others narrow it: the frequencies closest to a value, or up to one [sw-freq-input]; a frequency range [f-settings].
- The result is a list of modes with their frequencies in hertz [sw-modes] and a shape for each. Fusion puts the list in a drop-down over the legend ("Mode 1: 440 Hz") [f-freq].
- **A mode shape's size means nothing.** "The mode shape amplitudes have no units and they do not depict actual displacements" [sw-mode]; Fusion's legend shows no unit for it [f-modal-disp]. There's no stress and no safety factor to show.

## 9. Known traps

1. **A stress that never settles.** At a sharp inner corner, at a fixture's edge, and under a load on a point, "the stress value keeps increasing with mesh refinement ... and is diverging theoretically to infinity" [sw-singular]. A real concentration, at a hole or a fillet, "will converge to a limit value given that the mesh is sufficiently refined" [sw-singular]. The largest number on the legend is often the false one. The help's cures: fillet the corner (a real "sharp corner" "will always have a small fillet radius"), put loads on faces, refine and compare, and ignore a spot far from what matters, since by St. Venant's principle it's wrong only locally [sw-singular].
2. **A body that isn't held.** Balanced loads aren't enough: "Even when the loads acting on a model are balanced, the solution is not statically stable without constraints" [f-rigid]. A solver then fails, or gives a huge movement. One hole held as a hinge leaves a spin free; a face that's fixed leaves none [sw-rbm].
3. **Too much held.** SolidWorks: "in the real world there are no" infinitely stiff "supports or fixtures" [sw-hotspot]. A fixed face makes the part look stiffer than it is and puts a false peak along its edge.
4. **A safety factor misread.** It's a strength over a stress, for the loads typed, at the most stressed point the mesh resolves. It says nothing of fatigue, impact, buckling, wear, or a wrong load [f-sf-choice]. Colouring one as safe is a claim the program can't make [f-sf-info].
5. **Stress past yield read as real.** The study is linear: past the yield strength the real part gives way, so the stress shown is too high and the movement too small. (The help says only that the material must obey Hooke's law [sw-linear].) SolidWorks' only sign is an optional colour above yield [sw-chart].
6. **The deformed shape taken as real.** It's exaggerated by default in both products. The scale is a small line beside SolidWorks' legend [sw-chart], and a drop-down in Fusion [f-deform-task].
7. **Units.** N, kN, and lbf; MPa and psi; SolidWorks lets each dialog and each plot have its own [sw-units]. A load typed as 500 in the wrong unit is still a plausible picture. Density and elastic modulus are where a consistent-units solver goes wrong silently.
8. **A force on several faces** meaning each or in all (section 3).
9. **A colour scale from the peak.** With one hot spot the rest of the part is a single colour. Both products let the user narrow the range for this [sw-chart] [f-legend-range].
10. **Old results read as new** (section 7).
11. **A mesh too coarse to see the stress.** It gives a lower peak, never a warning: "an overly coarse mesh results in underpredicted stresses" [f-converge]. One run can't show it; a second, finer one can.

## 10. What a document would have to hold

A list of information, not a format. The design document decides the format, what is stored and what is worked out, and what goes with git. Everything that decides a result is in the document. Meshes and results aren't (ARCHITECTURE.md's invariant 6: rebuildable caches, never committed), nor is how they're looked at.

| For | Information |
|---|---|
| A study | An ID, a name, its kind (static; frequencies later), its body, and its place among the studies |
| A material | On the body or on the study (section 11, U3): a name, elastic modulus, Poisson's ratio, density, yield strength, ultimate strength if known, each with its unit, and where it came from (a library's entry and its version, or typed by hand), so a library's update can't change an old study unseen |
| A fixture | Its kind (fixed; sliding; hinged), the faces, edges, or vertices it holds, by stable name, as a fillet's edges are, and which directions it holds |
| A force | The faces, edges, or vertices, by stable name; its size; its direction (normal, an axis, a named edge's or face's, or components) and sense; whether the size is each pick's or the total |
| A pressure | The faces; its size; its sense |
| Gravity | On or off; its size; its direction and sense |
| Connections, later | What joins one body to another: contacts and bolted joints (section 13), as their own study and design have them |
| Mesh | Its element size, or a coarseness; whether it's draft or high quality; local sizes later |
| The study's options | The safety factor's criterion with its limit (yield over von Mises, ultimate over the 1st principal stress), and a target if the user sets one. For frequencies: how many modes, and whether loads count |
| How results are looked at | Probably nothing in the document: range, scale, and the shown result are a view, as the camera is. A probe the user wants kept is the exception to settle |
| A run's result | Nothing. What a cache needs beside it: the key of everything that made it (the body, material, loads, fixtures, mesh settings, those of the study's options that the solver sees, and the mesher's and solver's identities), so old results are known as old, and are current again when an undo brings the inputs back |

- Sizes would take expressions, as features' fields do (docs/design/m7.0-parameters.md), in kinds M7 doesn't have: force, stress, density, acceleration.
- A document has no material today, on a body or anywhere, so `mass_properties` gives volume and no mass. A material on the body would give it one.
- A face that's gone leaves its fixture or load `reference_broken` with candidates, never re-pointed, as a fillet's edge is.

## 11. What this suggests for Silico

Each takes SolidWorks' behaviour and Fusion's look unless it says otherwise. The prototype draws them; the maintainer and the design document decide.

- **U1. The workspace is the toolbar's menu** (Fusion's), and entering it makes nothing: with no study it shows how to start one. Leaving it loses nothing; a run goes on.
- **U2. Studies are browser nodes** (Fusion's) with fixtures, loads, mesh, and results under each, and connections (contacts and bolted joints) later, between the loads and the mesh. SolidWorks' tabs would be a second strip under the canvas, where the timeline is.
- **U3. The material is the body's**, chosen in the study's dialog, so mass is right everywhere and two studies can't disagree by accident. Both products let a study override it. That can come later: the document would gain a field, not change one.
- **U4. The check is always on.** Run's own mark shows the state, and a list beside it names each thing that stops a run, and each that only warns, with a button that opens what fixes it. It combines Fusion's icon and SolidWorks' *What's Wrong*, and both words stay as they are used in Silico today: errors stop, warnings don't. The body's free motions are found and shown moving, as SolidWorks' tool does, without asking.
- **U5. Old results stay, dimmed and named.** The legend and a banner say they're from before a change and what changed. An undo that brings the inputs back makes them current again, with nothing run.
- **U6. Results open on von Mises stress**, as an engineer's first question of a static study; the safety factor is one click away with its smallest value beside its name. Fusion opens on the safety factor. The help doesn't say what SolidWorks opens on.
- **U7. One colour scale, readable by everyone:** one whose lightness only rises, so it reads in grey and with any colour blindness. Not a rainbow, and no red-amber-green for safety.
- **U8. The scale of the deformed shape is on the legend in words** ("shown 24 times larger"), automatic as SolidWorks' is, 10% of the largest dimension.
- **U9. The peak is pointed at, and doubted where it should be.** SolidWorks has the full tool: *Stress Hot Spot Diagnostics* finds elements whose stress jumps from their neighbours', greys them, then refines the mesh at the sharp edges two or three times and plots whether the stress settles [sw-hotspot]. A first release can do the part that needs no second run. The highest value has a label at its spot. When it lies on a sharp inner corner or a fixture's edge, the label says it may keep rising with a finer mesh.
- **U10. A force on several faces says its total.** SolidWorks' *Per item* and *Total*, with what they come to in words under the field: the vector sum, so faces pointing different ways, or a whole hole, show what's left.
- **U11. Past yield is said, not only coloured:** "Past the yield strength of 275 MPa: a linear study's numbers don't hold there."
- **U12. No verdicts.** Silico never says a part is safe. It says the smallest factor, where it is, and what it's measured against.
- **U13. Reactions sit beside the loads they should balance**, so a wrong set-up shows itself.
- **U14. Units are one system:** N, mm, MPa, kg/m³, each written in its field; a value typed with another unit is converted where it's typed, as the sketch's Modify box does today and feature dialogs will from M7.

## 12. Conflicts and gaps in the help

- Fusion's two pages on the deformation scale disagree. One gives the factor for *Adjusted* as "0.5 * (the bounding box diagonal length) / (the maximum displacement magnitude)" [f-deform], which would move a part by half its own size. The other gives 5.0% of the model's size [f-deform-task]. The second is plausible; Silico takes SolidWorks' 10% either way.
- SolidWorks' force page says a value is applied to each pick [sw-force], and its PropertyManager has both *Per item* and *Total* [sw-force-pm]. It doesn't say which is on at first.
- SolidWorks' page on remeshing contradicts itself on mesh options (section 7).
- SolidWorks' help doesn't give the default plots, the default symbol colours, or how to cancel a run.
- Neither help shows the words of an error.
- SolidWorks counts Poisson's ratio above 0.5 as invalid [sw-evaluator]. Exactly 0.5 is as unsolvable for these elements, and its page doesn't say so.

## 13. Not covered

Assemblies and contacts, connectors other than bolts, shells and beams, symmetry, thermal loads, buckling, fatigue, nonlinear studies, remote loads, bearing loads, torque, prescribed displacements, load cases, comparing studies side by side, shape optimisation, simplifying a model for its study, strain as a result, cutting planes through the results, and stress along a line. Most are in both products; Fusion has no shells, and beams only as bolts [f-elements]. Hinged and sliding fixtures, torque, and a cutting plane are the first a user of one part would miss.

### Bolted joints: wanted, and studied elsewhere

Bolted joints are to be native to Silico (Trevin, 2026-12-24). Another study, which will be in docs/study/bolted-joints.md, takes up what they ask for and how they're drawn; the design document decides, as it does for this note. In this note's reading they need more than one body, and contact between bodies, so they come after this workspace's first release, which leaves connections a place (section 11, U2). SolidWorks' help speaks of "grounded bolts" too, on [its 2026 page on study reports](https://help.solidworks.com/2026/english/SolidWorks/cworks/c_Study_Reports.htm), so a bolt from one part to ground may be a case for that study to look up. What this note's reading found of them:

**Fusion's *Bolt Connector*** (Setup tab, Constraints panel) "adds a bolt to your model without having to model it" [f-bolt]. It works in static, modal, buckling, and nonlinear static studies [f-bolt-about]. It asks for, in order [f-bolt]:

| Input | What it takes |
|---|---|
| *Location for Bolt Head* | "a circular edge at the end of a hole". The bolt's axis goes through the circle's centre, square to its plane |
| *Bolt Subtype* | *With Nut* or *Threaded Hole* |
| *Location for Nut* | An edge or a face "that is perpendicular to the bolt axis"; a face "must contain a hole that is concentric with the bolt axis" |
| *Location for Threads* | "a cylindrical face that is concentric with the bolt axis" |
| *Usable Thread Length* | Optional, for a threaded hole. With a nut, "the bolt length is determined automatically and cannot be altered" |
| *Head Washer*, *Nut Washer* | Each optional, with its own height; its diameter can't be set |
| *Pre-load Type* | *Axial*, a force; or *Torque*, a tightening torque "and also the friction coefficient in the Torque Coefficient field", which it "converts ... to an equivalent axial pre-load force"; the page gives no formula. The preload is optional |
| *Material Properties* | Optional: one is assigned already. Another from the library, or, with *User Defined* on, the elastic modulus, Poisson's ratio, and thermal expansion typed in |

- It won't take a wrong face for the nut or the threads: "The software prevents you from selecting an invalid face for either of these parameters" [f-bolt].
- The *Torque Coefficient* needs care (this note's remark, not the help's): the usual rule, torque = K × preload × diameter, takes a nut factor K, which isn't a friction coefficient, and a diameter, which the page never asks for.
- Its washers only make the bolt longer. They don't spread the load, and "the visualization of the bolt suggests this effect", which "the actual calculations do not consider" [f-bolt-about].
- **It leaves a trap to the user.** The contact made by default between the bodies is *Bonded*, and "in most cases the contact between bodies held together by bolts should be Separation"; "it is important to manually update contacts" [f-bolt]. Left bonded, the joint is glued, and the bolt carries almost nothing (this note's reading, not the help's words).
- **That contact changes the kind of solve.** In a static study, contact that can slide or separate "is a nonlinear effect", and "the solution becomes iterative" [f-static], so a joint set up as advised is no longer one linear solve. A modal study won't take it: "Only Bonded contact and Offset Bonded contact is permitted for modal analyses" [f-mfa].
- The page names no bolt diameter, size, or grade, and no check of the bolt's own strength.
- The bolt is a line (beam) element, the only one Fusion has [f-elements]. Its advice is typically to take the modelled fasteners out of the study and use connectors instead; "The exception is when a specially designed fastener is the focus of the analysis" [f-simplify].
- For one part alone, one way the help gives is a fixed constraint at each bolt, its reaction compared with the bolt's strength: it "should not be high enough to shear the bolts or to break them in tension" [f-reactions]. The comparison is by hand, and it leaves preload out (both this note's reading). The first release can do that much.

**SolidWorks' *Bolt* connector.** Its PropertyManager's page wasn't read for this note, so what it asks for isn't recorded here. The pages that were read say where it sits:

- A connector "simulates the behavior of a mechanism without having to create detailed geometry": "rigid, spring, pin, bolt, elastic support, link, spot weld connectors, and bearing connectors" [sw-fixloads].
- Contacts and connectors are in the study tree's *Connections* folder [sw-tree] [sw-mesh-default], and right-clicking *Connections* is one way to the tool that finds free motions, which counts connectors among what holds a body [sw-detect].
- A bolt connector can leave "head and nut imprints", which its help counts among "split or imprinted surfaces" [sw-mesh-default].
- *Pin/Bolt Check* is one of the plots a user can set as a study's default [sw-static-default], and its report has the connectors' definitions and forces [sw-report-sections].

## Sources

SOLIDWORKS 2027 Design Help, Simulation:

- [sw-animate] [Animation PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDH_HELP_ANIMATE.htm)
- [sw-apply] [Applying a Restraint](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDC_HELP_RESTRAINTS.htm)
- [sw-chart] [Chart Options PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDH_HELP_PLOT_CHARTOPT.htm)
- [sw-copy] [Copy Study PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/hidd_copy_study.htm)
- [sw-detect] [Detecting Underconstrained Bodies](https://help.solidworks.com/2027/english/SolidWorks/cworks/r_detection_rigid_body_modes.htm)
- [sw-dispplot] [Displacement Plot PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/HIDD_HELP_DISPPLOTTYPE.htm)
- [sw-evaluator] [Simulation Evaluator](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_simulation_evaluator.htm)
- [sw-fixed] [Fixed](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Fixed.htm)
- [sw-fixloads] [Fixtures and Loads](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Fixtures_and_Loads.htm)
- [sw-fixtures] [Fixtures](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_fixtures.htm)
- [sw-force] [Force](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Force.htm)
- [sw-force-pm] [Force/Torque PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDC_HELP_LOAD_FORCE.htm)
- [sw-fos] [Performing a Factor of Safety Check](https://help.solidworks.com/2027/english/SolidWorks/cworks/t_Performing_Factor_of_Safety_Check.htm)
- [sw-freq] [Frequency Analysis](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Frequency_Analysis.htm)
- [sw-freq-input] [Required Input for Frequency Analysis](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Required_Input_for_Frequency_Analysis.htm)
- [sw-fund] [SOLIDWORKS Simulation Fundamentals](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_sw_simulation_fundamentals.htm)
- [sw-gravity] [Gravity](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Gravity.htm)
- [sw-gravity-pm] [Gravity PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDC_HELP_LOAD_GRAVITY.htm)
- [sw-hotspot] [Stress Hot Spot PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/hidd_stress_hot_spot.htm)
- [sw-input] [Input for Linear Static Analysis](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Input_for_Linear_Static_Analysis.htm)
- [sw-linear] [Linear Static Analysis](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Linear_Static_Analysis.htm)
- [sw-mat] [Materials](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Materials_Fundamentals.htm)
- [sw-mesh] [Mesh PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDC_HELP_MESHSOLID.htm)
- [sw-mesh-default] [Default Options - Mesh](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDC_HELP_PREFERENCE_MESH.htm)
- [sw-meshfail] [Mesh Failure Diagnostics](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDC_HELP_MESHDIAGNOSTICS.htm)
- [sw-minmax] [Annotating Extreme Values on a Plot](https://help.solidworks.com/2027/english/SolidWorks/cworks/t_Annotating_Extreme_Values.htm)
- [sw-mode] [Mode Shape/Amplitude Plot PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/HIDD_Mode_Shape_Amplitude.htm)
- [sw-modes] [List Modes](https://help.solidworks.com/2027/english/SolidWorks/cworks/HIDD_SIM_HELP_LIST_MODES.htm)
- [sw-newstudy] [Creating a Study](https://help.solidworks.com/2027/english/SolidWorks/cworks/t_Creating_a_Study.htm)
- [sw-plotset] [Settings PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDH_HELP_PLOT_SETTINGS.htm)
- [sw-pressure] [Pressure](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Pressure.htm)
- [sw-pressure-pm] [Pressure PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDC_HELP_PREPRESSURE.htm)
- [sw-probe] [Probe Result PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/HIDD_HELP_PM_PROBE.htm)
- [sw-rbm] [Preventing Rigid Body Motion](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Preventing_Rigid_Body_Motion.htm)
- [sw-reaction] [List Reaction Force](https://help.solidworks.com/2027/english/SolidWorks/cworks/HIDD_SIM_HELP_Result_Force.htm)
- [sw-remesh] [Rebuilding the Mesh](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Rebuilding_the_Mesh.htm)
- [sw-report] [Generating a Report](https://help.solidworks.com/2027/english/SolidWorks/cworks/t_Generating_a_Report.htm)
- [sw-report-sections] [Report Sections](https://help.solidworks.com/2027/english/SolidWorks/cworks/Report_Sections.htm)
- [sw-rigidmodes] [Rigid Body Modes](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Rigid_Body_Modes.htm)
- [sw-running] [Running Studies](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Running_Studies.htm)
- [sw-runspec] [Run Specified Studies](https://help.solidworks.com/2027/english/SolidWorks/cworks/HIDD_RUN_SPECIFIED_STUDIES.htm)
- [sw-singular] [Assessing Stress Hot Spots](https://help.solidworks.com/2027/english/SolidWorks/cworks/r_assessing_stress_hot_spots.htm)
- [sw-static] [Performing Static Analysis](https://help.solidworks.com/2027/english/SolidWorks/cworks/t_Performing_Static_Analysis.htm)
- [sw-static-default] [Default Options - Plot - Static Study](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDH_HELP_PREFERENCE_STATIC_RESULT.htm)
- [sw-stressplot] [Stress Plot PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/hidd_help_stressplottype.htm)
- [sw-study-pm] [Study PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDH_HELP_STUDYNAME.htm)
- [sw-symbols] [Default Options - Load/Fixture](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDH_HELP_PREFERENCE_LBC.htm)
- [sw-tree] [Simulation Study Tree](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Simulation_Study_Tree.htm)
- [sw-under] [Underconstrained Bodies PropertyManager](https://help.solidworks.com/2027/english/SolidWorks/cworks/r_underconstrained_bodies.htm)
- [sw-units] [About Units](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_About_Units.htm)
- [sw-vm] [Maximum von Mises Stress Criterion](https://help.solidworks.com/2027/english/SolidWorks/cworks/r_Maximum_von_Mises_Stress_Criterion.htm)
- [sw-wrong] [What's Wrong](https://help.solidworks.com/2027/english/SolidWorks/cworks/IDH_HELP_WHATS_WRONG.htm)

Autodesk Fusion help, Simulation:

- [f-adaptive] [Adaptive Mesh Refinement](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-ADAPTIVE-REFINEMENT-CONCEPT.htm)
- [f-animate-task] [Animate results](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-8185D3C3-D076-4CA4-8303-9E22E4107E98.htm)
- [f-bolt] [Bolt Connector](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-ADD-BOLT-CONNECTOR.htm)
- [f-bolt-about] [Bolt connector](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-BOLT-CONSTRAINTS.htm)
- [f-browser] [Browser](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-6576CDB3-00E5-49CC-B665-B0784D4D66BA.htm)
- [f-clone] [Clone a simulation study](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-CLONE-SDY_CPT.htm)
- [f-clone-task] [Clone a simulation study in the same Simulation Model](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-TO-CLONE-SDY-TSK.htm)
- [f-constraint] [Add a structural constraint](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-ADD-STRUCTURAL-CONSTRAINT.htm)
- [f-constraint-types] [Structural](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-STRUCTURAL-CONSTRAINTS-CONCEPT.htm)
- [f-converge] [Mesh convergence](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-MESH-CONVERGENCE.htm)
- [f-deform] [Deformation Scale](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-VIZ-DEFORMATION-SCALE.htm)
- [f-deform-task] [Change deformation scale](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-DEFORM-SCALE-TASK.htm)
- [f-details] [Solve details](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-SOLVE-DETAILS-CONCEPT.htm)
- [f-disp] [Displacement result](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-DISPLACEMENT-VIEW-CONCEPT.htm)
- [f-dof] [DOF view](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-9E9C3C94-71EB-4478-8EBB-EC3CBD70F5D2.htm)
- [f-elements] [Meshes](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-8B876C32-91C7-4E9A-BB30-15F9BD0B229B.htm)
- [f-fixed] [Fixed constraint](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-FIXED-CONSTRAINT.htm)
- [f-flow] [General workflow](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-A312551A-F2B3-42C1-8F24-5A64D30FFADF.htm)
- [f-force] [Force](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-FORCE-LOAD-CONCEPT.htm)
- [f-freq] [Natural frequencies results](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-NATURAL-FREQ-VIEW-CONCEPT.htm)
- [f-gravity] [Gravity](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-GRAVITY-CONCEPT.htm)
- [f-gravity-edit] [Edit gravity](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-030416F5-AB4E-4B3C-A11F-B3AD5DEC6DF0.htm)
- [f-gravity-toggle] [Toggle gravity](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-TOGGLE-GRAVITY-TSK.htm)
- [f-job] [Job Status dialog](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-C91E8298-38B9-4E7D-A89E-D01B1203EACF.htm)
- [f-legend-hide] [Change the simulation legend range of interest](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-LEGEND-RANGE-TASK.htm)
- [f-legend-range] [Change the simulation result legend min/max](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-LEGEND-MINMAX-TASK.htm)
- [f-load] [Apply a structural load](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-STRUCTURAL-LOADS-CMD.htm)
- [f-load-dialog] [Structural loads dialog](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-STRUCTURAL-LOADS-DIALOG.htm)
- [f-loadcase] [Load case](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-LOAD-CASES-CONCEPT.htm)
- [f-mat] [Select material](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-B13CC32E-E173-420E-B898-7FB512FD006C.htm)
- [f-mesh] [Mesh Settings dialog](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-6DFF3995-E770-4ACD-AE93-B15BC96ABC7E.htm)
- [f-mesh-guide] [General Meshing Guidelines](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-MESH-GUIDELINES.htm)
- [f-mfa] [Modal frequencies setup](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-MFA.htm)
- [f-minmax] [Show min/max values](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-A0E902DE-4D19-4914-BA2C-144A42EBFB66.htm)
- [f-modal-disp] [Modal Displacement results](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-MOD-DISPLACEMENT-VIEW-CONCEPT.htm)
- [f-newstudy] [New Study dialog](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-E0C8E5B0-891A-4EEA-964D-57968DDAE4F9.htm)
- [f-pin] [Pin constraint](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-PIN-CONSTRAINT.htm)
- [f-precheck] [Pre-check](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-PRECHECK-CONCEPT.htm)
- [f-probe] [Surface probes](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-SURFACE-PROBE-CONCEPT.htm)
- [f-reactions] [Reactions results](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-REACTION-FORCE-VIEW-CONCEPT.htm)
- [f-reactions-table] [View reactions forces and moments](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-REACTIONS-TABLE-TASK.htm)
- [f-report] [Simulation report](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-REPORTS-CONCEPT.htm)
- [f-report-dialog] [Report dialog](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-REPORT-DIALOG-REF.htm)
- [f-result-settings] [Result Settings reference](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-RESULT-DETAILS-REF.htm)
- [f-results] [Static Stress](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-STATIC-STRESS-RESULTS-CONCEPT.htm)
- [f-results-tab] [Results tab](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-RESULTS-TAB.htm)
- [f-rigid] [Rigid body motion](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-RGD-BDY-MTN-CPT.htm)
- [f-rigid-guide] [Guidelines for using Remove rigid body modes](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-RIGID-BODY-MODE-GUIDE-CONCEPT.htm)
- [f-settings] [Settings dialog](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-6C601D7C-4329-4E4C-BFFF-DF4B1089EEA9.htm)
- [f-setup] [Setup tab](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-SETUP-TAB.htm)
- [f-sf] [Safety factor result](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-8D0B2980-6B54-4006-A89E-53C0C2E202B4.htm)
- [f-sf-calc] [Safety factor calculation](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-SAFETY-FACTOR-CALC-CONCEPT.htm)
- [f-sf-choice] [Factors to consider when choosing a design safety factor](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-SAFETY-FACTOR-CHOICE-CONCEPT.htm)
- [f-sf-info] [Additional safety factor information](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-SAFETY-FACTOR-INFO-CONCEPT.htm)
- [f-sf-light] [Is my design strong enough?](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-SF-TRAFFIC-LIGHT-CPT.htm)
- [f-sf-limits] [Safety factor thresholds](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-285AE6D7-B5EE-4940-B522-8490089B8A5A.htm)
- [f-simplify] [Removable features](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-REMOVE-FEATURES.htm)
- [f-solve] [Solve dialog](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-B492D744-3DCC-4C8D-A584-8CAFEBFBDA5C.htm)
- [f-static] [Static stress](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-STATIC-STRESS-ANALYSIS.htm)
- [f-stress] [Stress result](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-STRESS-VIEW-CONCEPT.htm)
- [f-studies] [Studies](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/SIM-STUDIES-CPT.htm)
- [f-tut-free] [Activity 5: Create and run a second study with different loads and constraints](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-2CBF16E3-56D2-4DDE-9F89-B74170C046B2.htm)
- [f-tut-partial] [Activity 3: Complete the simulation setup and solve the study](https://help.autodesk.com/cloudhelp/ENU/Fusion-Simulate/files/GUID-B59662BD-5833-43E4-B889-FB51C3A50F6E.htm)
