# A preloaded bolted joint in CalculiX

A companion to docs/study/simulation-solver.md, by the same means: CalculiX 2.24 from conda-forge, on GitHub's hosted runners. That note asks whether the solver can be trusted with one solid. This one asks about the assembly question the maintainer wants most: a bolt tightened between two parts, then loaded. What a joint is and how it's judged is in docs/study/bolted-joints.md; this is only what ccx does with one.

**The decks and checks are kept** in `tests/simulation/bolted.py` and `small-joint.inp`. No gate runs them.

## In brief

- **CalculiX can do a preloaded joint, parting included.** It's exact where there's an exact answer (section 1), right to 1% where there's a formula (section 3), and within 0.05 of the load of a second model, of another kind, for an M10 through 12 mm plates (section 4).
- **Never put `*PRE-TENSION SECTION` through tetrahedra.** The preload doesn't reach the bolt, and ccx says nothing and exits 0. The same cut written out as equations is right on any mesh.
- **Two checks find every silent failure met here:** the bolt's force from its own stress against the preload asked for, and what crosses each pair of faces against the load.
- **Where the load comes in decides what the bolt takes,** far more than the mesh does: from 0.003 of 8,000 N on the plates to 0.27 on the heads, in one M10.
- **A load beside the screw levers on it, and thin plates make it worse.** Pulled from 40 mm to one side with the preload's own force, an M10 holds 3 times its preload through 15 mm plates and 4.7 times through 5 mm ones. The joints design's rule for that held on six brackets, a long one, and a couple, within what the design says it's out by. **Counterbores that leave a thin web under the head broke it:** with 2.5 mm left under an M10's head the screw holds up to 5.7% more than the rule's most. The design now counts a counterbore's depth only over a thick enough web (section 5).
- **Report forces, not the bolt's share.** The share changes with the load, and magnifies every error in the force.
- **It costs 2 to 5 times a tied joint a step:** 80 to 120 s for an M10 of 23,505 nodes, preloaded and loaded five times, on four threads.
- **As conda-forge builds it, it isn't repeatable to the bit** on several threads or between platforms: up to 10⁻⁵ of the peak stress apart. The forces are the same to seven digits. Built from one recipe, one joint gave the same bytes on Linux and macOS, on one thread (section 7).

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

Its share of the load, at 8,000, 16,000, 24,000, 32,000 and 36,000 N. The last column is **a second model**, written by the joints study's author and sharing nothing with ccx or this script: axisymmetric, with its own elements and its own contact (docs/study/bolted-joints.py).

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

## 5. Where a joint pries

A load beside a screw, and not on it, bends the plates, and they lever on the screw. docs/design/bolted-joints.md flags that by a rule written before these runs, which were made to break it. The same screw, washers, and preload as section 4's, every part elastic, no friction.

**A bracket pulled from one side.** Two equal steel plates, 40 wide, reaching 20 behind the screw, pulled apart along a line across them 20 or 40 in front of it. What the screw holds, in newtons, as the load goes from a tenth of the preload to all of it:

| Plates | Load off the screw | 0.10 | 0.25 | 0.50 | 0.75 | 1.00 | Heel, behind the screw |
|---|---|---|---|---|---|---|---|
| 5 mm | 20 | 33,930 | 38,996 | 56,156 | 77,609 | 97,385 | 9.1 |
| | 40 | 33,404 | 52,783 | 90,353 | 124,452 | 158,458 | 9.4 |
| 10 mm | 20 | 33,500 | 34,473 | 42,624 | 55,395 | 69,256 | 17.9 |
| | 40 | 33,786 | 39,458 | 58,637 | 80,451 | 103,271 | 18.4 |
| 15 mm | 20 | 33,539 | 33,846 | 38,094 | 51,101 | 67,014 | 19.6 |
| | 40 | 33,636 | 35,752 | 52,159 | 76,390 | 99,980 | 19.8 |

(10,295 or 10,687 nodes of C3D8I, the elements at the edges that bear 0.15 mm wide. The heel is the centre of what the plates press on each other at full load. The 10 mm plate at 40, solved on four meshes and in two kinds of element, gives 103,271 to 103,995.)

Four ways to foresee those, each written down before any of them ran. At full load:

| Plates, load off | CalculiX | A second model | By a published method, then statics | The design's rule |
|---|---|---|---|---|
| 5 mm, 20 | 97,385 | 108,980 | at least 67,116 | 123,046 |
| 5 mm, 40 | 158,458 | 189,963 | at least 100,674 | 212,534 |
| 10 mm, 20 | 69,256 | 70,002 | at least 67,116 | 78,302 |
| 10 mm, 40 | 103,271 | 106,287 | at least 100,674 | 123,046 |
| 15 mm, 20 | 67,014 | 67,780 | at least 67,116 | 67,116 |
| 15 mm, 40 | 99,980 | 101,961 | at least 100,674 | 100,674 |

- **The second model** is the joints study's author's again, two-dimensional this time: a slice along the load's line, each part as wide as it is there.
- **The published method** is ECSS-E-HB-32-23A Rev. 1 (the European space standards' handbook on threaded fasteners), section 8.2, for a load off the screw's axis until one side of the plates opens. Past that the load and the screw balance about the plates' heel, which can be no further back than their edge, so the screw holds at least the load × (1 + 40/20) or (1 + 20/20). The 15 mm plates come 0.2 and 0.7% under that, because the screw's head tilts and its pull moves 0.2 to 0.3 mm toward the load.
- **The rule:** the pull on the screw is the load × (1 + its distance ÷ the heel's), the heel at the plates' edge or 1.5 times their thickness behind the screw, whichever is less. The screw holds that, or its preload and a share of it, whichever is more.

What came of it:

- **The rule is safe where it matters, and close for plates as thick as the screw.** At full load the screw is never over the pull. The pull is 0.2 to 0.7% over the screw for 15 mm plates and 13 to 19% for 10 mm ones. **For 5 mm plates it's 26 and 34% over,** more than the quarter its author allowed it. The heel sits about 1.8 times the thickness behind the screw there, not 1.5.
- **The screw can pass the rule a little as the pull nears the preload and one side opens,** by 9% at most over these brackets (10 mm, 20 off, half the preload) and by 14% under the couple below. The design says so, and allows 18%.
- **The heel is set by the thickness, not by where the plate ends.** With the plates reaching 60 behind the screw instead of 20, the 10 mm bracket's screw holds 99,738 N at full load, and its heel is 19.4 behind. Had it gone to the edge, the screw would hold 55,900. Nothing presses past 35.
- **A pure couple tips the plates the same way.** Pulled up on one line and as hard down on another, 20 apart, the 10 mm bracket's screw holds 1.001, 1.046, 1.153, 1.301, and 1.99 times its preload where the rule's pull is 0.25, 0.5, 0.75, 1, and 2 times it. The plates press from 5 to 20 behind it.
- **The published method takes the plates as rigid, and thin ones aren't.** It has one side of the 5 mm bracket, loaded 20 off, open at 0.262 of the preload. A little before, at 0.25, it gives the screw 34,562 N, where CalculiX has 38,996. For the 10 and 15 mm plates, while they're shut, it's 1.3% high at most.
- **Small loads cost nothing.** On 5 mm plates, 0.014 to 0.045 of the preload takes up to 0.5% off the screw and never adds to it.

**A counterbored plate is thick while enough is left under the head.** Two like plates, 80 across, one of them sunk under a head bearing 15.33 across, with no washer there, the pair pulled evenly from 20 mm out to their rims. What the screw holds, in newtons, by C3D8I with the elements at the edges that bear 0.15 mm wide or less:

| Plates; left under the head; across | 0.10 | 0.25 | 0.50 | 0.75 | 1.00 | The second model at 1.00, beforehand | The formula's most at 1.00 |
|---|---|---|---|---|---|---|---|
| 15; 6.4; 18 | 33,476 | 33,396 | 33,465 | 33,981 | 35,326 | 35,274 | 38,364 |
| 15; 4; 22.995 | 33,566 | 33,552 | 33,905 | 34,978 | 37,079 | 37,003 | 38,507 |
| 15; 2.5; 18 | 33,602 | 33,677 | 34,168 | 35,271 | 37,554 | 37,471 | 38,594 |
| 10; 4; 22.995 | 33,427 | 33,278 | 33,795 | 35,497 | 38,382 | 38,172 | 38,777 |
| 10; 2.5; 18 | 33,445 | 33,407 | 34,013 | 35,593 | 38,704 | 38,624 | 38,839 |
| 15; 1.5; 18 | 33,569 | 33,732 | 34,422 | 35,776 | **39,854** | 39,768 | 38,650 |
| 15; 2.5; 22.995 | 33,582 | 33,658 | 34,372 | 36,664 | **40,778** | 40,550 | 38,594 |

(10,795 to 23,203 nodes. The fourth and the last are on the finer of two meshes, which agree to 11 and 45 N; the third and the last in C3D10 too, 37,381 and 40,290. The formula is docs/design/bolted-joints.md's with the whole load at the head, its cone starting from the nut's 14.6, the lesser of the two.)

- **The first of them, whose web is 0.64 of the screw's diameter, gains 5% at full load,** where the same model has a plate of 6.4 mm all over give it 14%.
- **A web of a quarter of the diameter or less can put more on the screw than the formula says,** by 3.1 and 5.7% in the last two rows, with nothing to say so while a counterbore's depth was counted whole. At three quarters of the preload every one is still under it.
- **So the design counts a counterbore's depth as plate only where** the recess is no wider than 1.5 times what the head bears on, and at least 0.4 of the screw's diameter is left under it; else the plate is as thick as its web, and is flagged like any thin one (its section 4.4). The fourth row is on both limits at once, 1.0% under the formula. How it would be read was written before it ran; by the limit used then, which started the cone from the head's 15.33, it came out between passing and failing, and the line was then ruled to stand.
- **The second model foresaw every one of them within 0.6%,** mostly a little low.
- **Steel only, a load all round, and no washer.** Aluminium, a load at one side, and a recess where the plates meet haven't been solved.

**Thin plates pulled all round.** Two 5 mm plates, 80 across, pulled evenly from 20 mm out to their rims. The plates bend over the edge of the hole and press on each other there alone, on a ring a few tenths of a millimetre wide, and the screw holds the load and that press together:

| Load, of the preload | 0.50 | 0.75 | 1.00 |
|---|---|---|---|
| C3D8I, 11,443 nodes | 37,489 | 44,170 | 51,645 |
| The same with every force a tenth, its answer times ten | 37,331 | 43,659 | 50,767 |
| The second model, beforehand | 37,070 | 43,050 | 49,700 |

- **Under small loads the screw holds less than the formula's most, as the design's line for thin plates needs.** It flags such a pair from a tenth of the preload. At 0.05, 0.095, 0.15, and 0.2 of it the screw holds 33,354, 33,132, 33,153, and 33,412 N, where the second model had 33,247, 33,053, 32,988, and 33,112 beforehand. At 0.095 that's 921 N under the formula's most, and at 0.2, twice the line, 1,189.
- **At the loads above, CalculiX has 1.1, 2.6, and 3.9% more in the screw than the second model.** It isn't the mesh: with the elements at the edges halved, on the same plates loaded from 22 mm out, the screw moved by 3 N at full load.
- **Two fifths of that is the plates' turning.** ccx looks for contact where the plates have moved to (`gencontelem_f2f.f`), and the second model where they began. At a tenth of the force they turn a tenth as much, and the gap at full load falls from 3.9% to 2.1%.
- **The rest, 2.1%, is unexplained.**
- **Aluminium plates are further apart still, and that's open.** In an earlier run (51676651437), on a coarser mesh and with the load from 22 mm, the screw held 71,984 N at full load where the second model had 63,800. It wasn't run again.

## 6. Does it converge, and how does it fail?

- **Every joint that was set out rightly converged,** at the default controls, in one increment a step: 7 to 23 iterations for the collars, 27 to 58 for the M10 and the plates. Only two runs cut a step back: a contact stiffness of 50,000 E, and a cut through tetrahedra.
- **A joint with 1 N of preload, then pulled off,** converged too, in 8 iterations.
- **When it can't converge it stops, says so, and exits 201:** `*ERROR: too many cutbacks` or `*ERROR: increment size smaller than minimum`, and `best solution and residuals are in the frd file`. So the results file then exists, looks complete, and holds a state that isn't in balance. The exit code is what tells.
- **The dangerous failures exit 0,** and are section 2's: a preload that never reached the bolt, a beam that isn't there, a coupling that doesn't join. All show in the same two checks: the bolt's force from its stress against the force asked for at step 1, and the balance.
- **ccx's own test for convergence is loose,** 0.5% of the average force and 1% of the movement. It isn't what limits these answers, though: asked for a millionth of both (`*CONTROLS, PARAMETERS=FIELD`), it took the same number of iterations or up to three more, and every share came out the same to five digits, but one that moved by 1% (contact at 500 E). Once every contact point has settled open or shut, the next iteration is a linear solve, and exact.

## 7. Does it repeat?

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
- **Built from one recipe it repeated to the bit across platforms.** The same joint, on CalculiX built from source the way docs/study/simulation-solver.md's section 1 has it, gave the same bytes on Linux and macOS, on one thread, both text results and all 30,669 records of its restart file (run 51704458497). That's one joint, evidence and not proof: with contact the solver calls the platform's own math functions with numbers that change with the study.

## 8. What this says for the design

- **ccx can do it,** with the solver and the build the main study recommends: preload, contact, parting, and a locked bolt, right to 1% where there's a formula and to every digit where there's an exact answer.
- **Cut the shank through wedges or bricks, or write the equations.** Silico writes the deck, so the equations are the simplest: the mesher only has to give the shank a flat face across it, and no element card is in doubt. Never `*PRE-TENSION SECTION` through tetrahedra.
- **Surface to surface contact, 50 E, C3D10,** with the default controls and one increment a step. Friction is the user's to give: it changes the share.
- **Check each step, as in every other study, and two things more:** the bolt's force from its own stress against what was asked for at preload; and the sum over each pair of faces against the load that has to cross it. The deadly failures all exit 0, and these two find every one met here.
- **Report forces, not the share:** the bolt's force, what each face still presses with, and what the faces carry sideways. The M10's share is anything from 0.003 to 0.27 at the first load, by where the load comes in, and it changes with the load.
- **Offer the tied joint as a quick look and call it that.** It's some 4 to 16 times faster. While the plates are tight it's close for a small load on the washers (0.078 against 0.078 to 0.087) and 20% low for one on or under the heads, and it can never show a joint parting or prying.
- **Beams for bolts are for later, if at all.** They work with several elements to the bolt and the right card to join them, and fail silently otherwise.
- **Compare a contact study's results with a tolerance,** 10⁻⁵ of the peak stress, wherever the thread count or the build may differ. On one thread and one recipe the one joint tried was the same to the bit on both platforms (section 7).

## 9. Runs, and what wasn't measured

| Run | Commit | What it measured |
|---|---|---|
| 51650386930 | 051dde73 | Repeatability on Linux |
| 51654418586 | 17a21b51 | Every joint in sections 3 and 4, on Linux; repeatability on macOS |
| 51659704365 | ff04f722 | The six elements on both platforms, and the beams |
| 51668243017 | 77c5fe0d | The M10 loaded on its heads and on its washers, and tighter convergence |
| 51674179250 | 1db2949a | The M10 loaded under its heads, and on 23,991 nodes |
| 51676651437 | e15097ed | The M10 at five loads in four places, with where each contact presses, and the 5 mm plates |
| 51681156240 | c56453a7 | Six brackets, the counterbored plate, and the 5 mm plates on finer meshes (on a branch never merged) |
| 51684217401 | f4654a3f | The bracket reaching 60 behind, the couple, and small loads (the same branch) |
| 51693025771 | f3f17f0d | The 5 mm plates with their load from 20 exactly, whole and at a tenth; the thin counterbored web; contact on the build from source, on both platforms (another branch never merged) |
| 51704458497 | 7d82e77f | The counterbored plates, and the 5 mm plates under small loads (the same branch) |

**Not measured:**

- **Friction beyond two values,** and a joint that slips. No case here is loaded across the bolt.
- **Threads.** The bolt is a plain shank tied to its nut, so the thread's own give isn't in it.
- **Several bolts,** bending of the bolt, and a preload put in bolt by bolt.
- **Plasticity and settling,** which decide how much preload is left. docs/study/bolted-joints.md works them by formula.
- **A real mesher's mesh.** These are mapped, and nearly match across the contact faces.
- **More than one joint on the build from source.** Everything else here ran on conda-forge's.
