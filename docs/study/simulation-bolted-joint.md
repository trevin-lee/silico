# A preloaded bolted joint in CalculiX

A companion to docs/study/simulation-solver.md, by the same means: CalculiX 2.24 from conda-forge, on GitHub's hosted runners. That note asks whether the solver can be trusted with one solid. This one asks about the assembly question the maintainer wants most: a bolt tightened between two parts, then loaded. What a joint is and how it's judged is in docs/study/bolted-joints.md; this is only what ccx does with one.

**The decks and checks are kept** in `tests/simulation/bolted.py` and `small-joint.inp`. No gate runs them.

## In brief

- **CalculiX can do a preloaded joint, parting included.** It's exact where there's an exact answer (section 1), right to 1% where there's a formula (section 3), and within 0.05 of the load of a second model, of another kind, for an M10 through 12 mm plates (section 4).
- **Never put `*PRE-TENSION SECTION` through tetrahedra.** The preload doesn't reach the bolt, and ccx says nothing and exits 0. The same cut written out as equations is right on any mesh.
- **Two checks find every silent failure met here:** the bolt's force from its own stress against the preload asked for, and what crosses each pair of faces against the load.
- **Where the load comes in decides what the bolt takes,** far more than the mesh does: from 0.003 of 8,000 N on the plates to 0.27 on the heads, in one M10.
- **Thin plates pry.** With the load 20 to 40 mm off the axis of 5 mm steel plates, a load equal to the preload puts 1.5 times the preload in the screw, and 2.1 times with aluminium ones. The aluminium figure is still in question.
- **Report forces, not the bolt's share.** The share changes with the load, and magnifies every error in the force.
- **It costs 2 to 5 times a tied joint a step:** 80 to 120 s for an M10 of 23,505 nodes, preloaded and loaded five times, on four threads.
- **It isn't repeatable to the bit** on several threads or between platforms: up to 10⁻⁵ of the peak stress apart. The forces are the same to seven digits.

## 1. How a bolt's preload is put in

`*PRE-TENSION SECTION` cuts the bolt across its shank and pulls the two faces together by a force given to one extra node, the hold node. Step 1 gives the force. Step 2 replaces it by `*BOUNDARY, FIXED`, which locks the bolt at the length it has, and every later step loads the joint with the bolt locked.

**The small joint first.** docs/study/bolted-joints.md ends with a deck of six brick elements whose answers are exact. ccx gives every one of them, on Linux and macOS: 30,000 N in the bolt at preload, 35,003.33 with 15,000 N of service load, 32,504.17 with 7,500, 50,000 once the plates part, and 30,000 again when it's taken off. Twelve iterations in all, 0.03 s.

**Four things to know about the card:**

- **The direction of its normal matters.** It has to point out of the element whose face names the cut. Name the cut by the element on the other side and keep the normal, and the bolt pushes instead of pulling. Nothing then holds the plates together, and ccx stops with exit 201: `too many cutbacks` on Linux, `increment size smaller than minimum` on macOS. Leave the normal out and ccx works it out, rightly in every case tried.
- **The cut must not go through tetrahedra.** The card parts only the elements that have a face on the cut. In a mesh of tetrahedra others touch it by an edge or a corner, from the same side, and they stay joined. **The preload then goes somewhere other than the bolt, with exit 0 and no warning:** asked for 20,000 N, the shank carried −929 N in the tied joint and 0 in the one with contact, and `RF` at the hold node said 20,000 all the same.
- **Three ways round it, all right:** a layer of wedges (C3D15) over the cut, in a mesh otherwise of tetrahedra; bricks; or tetrahedra split along the cut, their two faces tied by equations written out (`*EQUATION`) to one extra node, which is what the card does and needs nothing special of the mesher. The wedges and the equations agree to the last digit printed, and the bricks, on a mesh of their own, to 0.1%.
- **The two faces stay parallel, exactly.** Every pair of nodes across the cut moved by the same amount to 10⁻⁷ mm, and by nothing sideways. So a bolt that bends does so everywhere but at the cut.

## 2. The four points put to this study

| The point | Did it hold? |
|---|---|
| `RF` on the hold node may be 0 or empty, so take the bolt's force a second way | **Not as put:** it's the bolt's force in every sound solid model. **But the advice is right:** it reads the force asked for, not the force carried, when the cut is through tetrahedra; and it was wrong (7,333 N for 11,333) for a bolt of two beam elements |
| The cut's faces stay parallel | **Yes,** exactly |
| A bolt of one beam element is deleted, and one of a few is too stiff | **Yes, and worse for one:** the load on it vanishes, exit 0, and the balance misses by all of it. With two or more, the cut element is left out and the bolt's stiffness is that of the rest, exactly as worked by hand: 0.333, 0.25 and 0.222 of the load for 2, 4 and 8 elements, where the whole bolt would take 0.2 |
| `*COUPLING` with `*DISTRIBUTING` only spreads a load and doesn't join; `*RIGID BODY` refuses beam nodes | **The first yes:** the bolt flew off by 10¹³ mm, exit 0. **The second no:** a rigid body took a beam's node, about it or in it, and gave the right answer. `*KINEMATIC` and `*DISTRIBUTING COUPLING` did too |

So the bolt's force is taken twice in every step here, from the stress in a layer of the shank and from `*SECTION PRINT` at the cut, and the script fails if the two differ, or either is missing or 0. They agree to 5 × 10⁻⁵; what's left is ccx's rounding of nodal stresses (docs/study/simulation-solver.md, section 3).

One more to guard against: where a contact is open, `*CONTACT PRINT` gives a total force of 0 and a normal force of **NaN**.

## 3. A joint with an answer by hand

Two steel collars as wide as the bolt's head, clamped by it with 20,000 N and pulled apart by a load brought in under the heads. The grip is then a plain tube, and the bolt's share of the load is a formula: 0.2639 while the collars touch. They part at 27,168 N, and past that the bolt takes all of it. 17,681 nodes of C3D10, seven steps, four threads.

| Model | Share while closed | Past parting | Time | Iterations |
|---|---|---|---|---|
| By hand | 0.2639 | all | | |
| Tied | 0.2605 | never parts | 17 s | 7 |
| Contact, welded (`TIED`) | 0.2620 | never parts | 33 s | 14 |
| **Contact, surface to surface, friction 0.2** | **0.2620** | **all, exactly** | 61 s | 16 |
| The same, plates not guided | 0.2621 | all | 61 s | 16 |
| The same, no friction | 0.2676 | all | 80 s | 21 |
| Contact, node to surface | 0.2620 | short by 0.8%, then 0.3% | 62 s | 18 |
| Contact stiffness 5 E | 0.2650 | all | 59 s | 15 |
| 500 E | 0.2608 | all | 87 s | 23 |
| 50,000 E | 0.2605 | all | 473 s | 131, one step cut back |
| Load brought in by tenths | 0.2621 | all | 347 s | 91 |
| 1,509 nodes of C3D8I | 0.2628 | all | 4 s | 16 |
| 5,497 nodes of C3D20R | 0.261, drifting to 0.272 | all | 75 s | 45 |
| 56,893 nodes of C3D10, three steps | 0.2619 | all | 229 s, tied 47 | 8 |

- **It's right to 1%** in every closed joint of tetrahedra or first-order bricks, and exact past parting. The formula is itself a bar's, with nothing for how the load enters the head.
- **Contact costs 2 to 5 times the tied joint** per step here, and up to 16 times for two plates whose edges can lift (265 s against 16). Every iteration is one linear solve.
- **Contact's stiffness is a choice with a safe middle.** 50 E is within half a percent of the stiffest; 5 E is a percent soft; 50,000 E costs eight times as much and buys nothing.
- **Avoid C3D20R in contact.** Its share drifts as the load grows, and tighter convergence doesn't stop it.

**Plates wider than the bolt, loaded at their rims,** the shape of a real joint. The bolt barely feels the load while the plates are shut: a share of 0.003 tied. With contact it's −0.030, −0.010, 0.024 and 0.078 at rising loads, since the plates' edges lift and pry. There is no simple formula to hold that to, and docs/study/bolted-joints.md says why the share isn't one number.

## 4. An M10 from the joints study

docs/study/bolted-joints.md's joint B: an M10 through two 12 mm steel plates and two washers, tightened to 33,558 N, meshed whole. Every face can lift and slide, without friction. The bolt is a plain shank of the thread's root, tied to its head and nut.

Its share of the load, at 8,000, 16,000, 24,000, 32,000 and 36,000 N. The last column is **a second model**, written by the joints study's author and sharing nothing with ccx or this script: axisymmetric, with its own elements and its own contact. Its script isn't in the repository.

| The load comes in | C3D10, 23,505 nodes | C3D8I, 6,211 nodes | The second model |
|---|---|---|---|
| Under the head and nut | 0.196, 0.195, 0.196, 0.197, 0.203 | 0.199, 0.195, 0.194, 0.196, 0.199 | 0.196 at first |
| On the washers, round the head and nut | 0.078, 0.115, 0.211, 0.405, 0.483 | 0.087, 0.118, 0.231, 0.405, 0.482 | 0.074, 0.122, 0.261, 0.434, 0.507 |
| On the head's and nut's own outer faces | 0.272, 0.272, 0.272, 0.272, 0.272 | 0.275, 0.271, 0.270, 0.269, 0.269 | 0.279 at first |
| On the plates' outer faces, 10 to 20 mm out | 0.003, 0.009, 0.021, 0.044, 0.069 | 0.010, 0.013, 0.023, 0.044, 0.069 | |
| *All tied:* under, washers, heads, plates | 0.153, 0.078, 0.214, 0.015 | 0.151, 0.078, 0.212, 0.015 | 0.151, 0.075, 0.217 |

On 23,991 nodes of C3D8I the first load gives 0.203 under the heads, 0.084 on the washers, and 0.282 on the heads.

- **Where the load comes in decides the share.** All but the last place are on or under the same two heads.
- **The formula is 15 to 22% low for a load under the heads.** With a bolt tied whole to its nut, as here, docs/study/bolted-joints.md's gives 0.152 or 0.166, by whose stiffness the plates are given. The tied joint gives 0.151 to 0.153: what the formula leaves out is that the faces can part at their edges.
- **That note's check on the mesh doesn't hold as written.** It puts the load on the washers round the head, and expects 0.11 to 0.18. The first load there gives 0.08 to 0.09. That ring is outside the one the head presses on, so part of the load goes round the bolt through the plates. Under the heads is the place it means, and there a joint in contact is above its band.
- **On the washers the share grows five or six times while the plates still press on each other,** and it's the washers' doing, not the plates'. The plates press on each other out to 12 or 14 mm at every load. But by 24,000 N the head touches its washer by the head's outer edge alone, 6.3 to 7.7 mm out, and the washer presses its plate by the washer's inner edge, 5.5 to 7.4: the load at the washer's rim levers it over the edge of the head. The second model shows the same. Nobody loads a washer so, but it's a warning against judging a joint by one share.
- **Loaded on their own faces, the plates part later than by hand.** The hand value is the preload itself, 33,558 N. They still press with 30 N at 36,000, since by then the screw has taken 2,400 N more than its preload.
- **The bolt's force is good to 0.3%, and the share only to 10%.** At the first load on the washers, every mesh and every contact stiffness puts the bolt at 34,174 to 34,261 N, and the second model at 34,150. The share is the last 700 N of that, so it magnifies whatever is left over: 0.074 to 0.088. **A result should be the bolt's force, not its share.**
- **One of the runs settled a little wrong, we think.** C3D10 at a contact stiffness of 50 E stretched the bolt by 0.13902 mm at preload, less than at 500 E (0.13914), and a softer contact can only stretch it more. Its five faces also disagree on the force by 0.3 N, where the others agree to the last digit, and it needed an extra increment. ccx called it converged, and a test a thousand times tighter gave the same digits. It's 0.2% of the force.
- **Friction of 0.2 between the plates** takes the share from 0.078 to 0.053: the plates carry more when they can't slide.
- **Time,** on four threads: 78 to 118 s for the six steps in C3D10, 23 to 36 s in the coarse bricks, 277 s for two in the fine ones, and 6 s for two steps tied in C3D10.

**Prying.** The same screw and washers through two 5 mm plates, 80 mm across, loaded on their outer faces from 20 to 40 mm out. What the screw holds, N:

| Plates | Load, of the preload | C3D10, 30,033 nodes | C3D8I, 7,219 nodes | The second model |
|---|---|---|---|---|
| Steel | 0.5 | 36,947 | 37,716 | 36,900 |
| | 0.75 | 43,679 | 44,991 | 42,900 |
| | 1.0 | 51,592 | 52,957 | 50,700 |
| Aluminium | 0.5 | 44,471 | 44,437 | 43,300 |
| | 0.75 | 57,668 | 57,439 | 53,400 |
| | 1.0 | 71,208 | 71,984 | 63,800 |

- **The plates bend over the edge of the hole.** They press on each other there alone, 5.5 to 7.4 mm out, and the screw holds the load and that press together: 18,000 N of it in steel at full load, and 37,700 in aluminium.
- **The steel ones agree to 5%. The aluminium ones don't:** ccx has 12 to 13% more in the screw at full load. Both of ccx's elements say the same, but neither mesh was refined, so which is right is open.

## 5. Does it converge, and how does it fail?

- **Every joint that was set out rightly converged,** at the default controls, in one increment a step: 7 to 23 iterations for the collars, 27 to 58 for the M10 and the plates. Only two runs cut a step back: a contact stiffness of 50,000 E, and a cut through tetrahedra.
- **A joint with 1 N of preload, then pulled off,** converged too, in 8 iterations.
- **When it can't converge it stops, says so, and exits 201:** `*ERROR: too many cutbacks` or `*ERROR: increment size smaller than minimum`, and `best solution and residuals are in the frd file`. So the results file then exists, looks complete, and holds a state that isn't in balance. The exit code is what tells.
- **The dangerous failures exit 0,** and are section 2's: a preload that never reached the bolt, a beam that isn't there, a coupling that doesn't join. All show in the same two checks: the bolt's force from its stress against the force asked for at step 1, and the balance.
- **ccx's own test for convergence is loose,** 0.5% of the average force and 1% of the movement. It isn't what limits these answers, though: asked for a millionth of both (`*CONTROLS, PARAMETERS=FIELD`), it took the same number of iterations or up to three more, and every share came out the same to five digits, but one that moved by 1% (contact at 500 E). Once every contact point has settled open or shut, the next iteration is a linear solve, and exact.

## 6. Does it repeat?

One contact joint, solved again and again (runs 51650386930 and 51654418586).

| | Different results | How far apart |
|---|---|---|
| 1 thread, Linux and macOS | 1 of 5 on each | identical |
| 4 threads, Linux | 10 of 10 | up to 10⁻⁵ of the peak stress |
| 3 threads, macOS | 10 of 10 | about 5 × 10⁻¹² |
| Linux against macOS, 1 thread: the preload step | | 4 × 10⁻¹² of the movement, 3 × 10⁻¹¹ of the stress |
| The same, the steps after | | 5 × 10⁻⁶ and 10⁻⁵ |

- **Contact turns a last-bit difference into the fifth digit.** One contact point that opens in one run and stays shut in the other is enough. A linear study's differences stay at 10⁻¹¹.
- **The forces printed were the same to seven digits everywhere.** So the numbers a joint is judged by are steadier than its stress plot.
- **Repeatable to the bit across platforms** would need the solver built from one recipe (docs/study/simulation-solver.md, section 2), and with contact any difference left would show.

## 7. What this says for the design

- **ccx can do it,** with the solver and the build the main study recommends: preload, contact, parting, and a locked bolt, right to 1% where there's a formula and to every digit where there's an exact answer.
- **Cut the shank through wedges or bricks, or write the equations.** Silico writes the deck, so the equations are the simplest: the mesher only has to give the shank a flat face across it, and no element card is in doubt. Never `*PRE-TENSION SECTION` through tetrahedra.
- **Surface to surface contact, 50 E, C3D10,** with the default controls and one increment a step. Friction is the user's to give: it changes the share.
- **Check each step, as in every other study, and two things more:** the bolt's force from its own stress against what was asked for at preload; and the sum over each pair of faces against the load that has to cross it. The deadly failures all exit 0, and these two find every one met here.
- **Report forces, not the share:** the bolt's force, what each face still presses with, and what the faces carry sideways. The M10's share is anything from 0.003 to 0.27 at the first load, by where the load comes in, and it changes with the load.
- **Offer the tied joint as a quick look and call it that.** It's some 4 to 16 times faster. While the plates are tight it's close for a small load on the washers (0.078 against 0.078 to 0.087) and 20% low for one on or under the heads, and it can never show a joint parting or prying.
- **Beams for bolts are for later, if at all.** They work with several elements to the bolt and the right card to join them, and fail silently otherwise.
- **Results of a contact study are outside bit for bit repeatability** between platforms and thread counts, at 10⁻⁵ of the peak stress. Compare them with a tolerance, everywhere.

## 8. Runs, and what wasn't measured

| Run | Commit | What it measured |
|---|---|---|
| 51650386930 | 051dde73 | Repeatability on Linux |
| 51654418586 | 17a21b51 | Every joint in sections 3 and 4, on Linux; repeatability on macOS |
| 51659704365 | ff04f722 | The six elements on both platforms, and the beams |
| 51668243017 | 77c5fe0d | The M10 loaded on its heads and on its washers, and tighter convergence |
| 51674179250 | 1db2949a | The M10 loaded under its heads, and on 23,991 nodes |
| 51676651437 | e15097ed | The M10 at five loads in four places, with where each contact presses, and the 5 mm plates |

**Not measured:**

- **Friction beyond two values,** and a joint that slips. No case here is loaded across the bolt.
- **Threads.** The bolt is a plain shank tied to its nut, so the thread's own give isn't in it.
- **Several bolts,** bending of the bolt, and a preload put in bolt by bolt.
- **Plasticity and settling,** which decide how much preload is left. docs/study/bolted-joints.md works them by formula.
- **A real mesher's mesh.** These are mapped, and nearly match across the contact faces.
- **Joints on the build from source.** Everything here ran on conda-forge's.
