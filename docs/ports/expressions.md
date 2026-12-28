# Expressions and parameters

The port note for M7: named values a document defines, and feature and sketch fields given as expressions over them. ARCHITECTURE.md already fixes the data model's outline: parameters are "named, typed values with units, stored at the top of the document", and an expression is a string starting with `=` in a value's place (`"length": "=width * 2"`), its arithmetic on `libm`. This note is the study CLAUDE.md's *Port behavior, not lines* asks for before the design: what FreeCAD 1.1.3's expression engine, units, and parameter stores do, their edge cases observed with values, the fixes in FreeCAD's history, the tests worth porting, and what all that suggests for Silico. **It is a first draft and decides nothing:** section 7 is observations for the design, not decisions.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe741292ff0b3977a01195bf0247425794`, the oracle's), read with `git -C ~/Git/FreeCAD show 1.1.3:<path>`. Line numbers are 1.1.3's. Files and their short names:
  - `src/App/Expression.cpp` (EX, 3,889 lines), `Expression.h`, `ExpressionParser.h`;
  - the grammar, `src/App/Expression.y` (EY) and its lexer `src/App/Expression.l` (EL), named `ExpressionParser.y`/`.l` until `7218e7b030` (2025-04);
  - `src/App/ObjectIdentifier.cpp` (OI), `src/App/PropertyExpressionEngine.cpp` (PEE), `src/App/DocumentObject.cpp`, `src/App/Document.cpp`, `src/App/PropertyUnits.cpp` (PU), `src/App/PropertyStandard.cpp` (PS), `src/App/VarSet.cpp`;
  - `src/Base/Unit.cpp`/`.h`, `src/Base/Quantity.cpp` (QC), `src/Base/QuantityPyImp.cpp` (QP), `src/Base/Quantity.y` (the second grammar, section 1.14), `src/Base/UnitsSchemasData.h`, `src/Base/Writer.cpp`;
  - `src/Mod/Sketcher/App/SketchObject.cpp` (SO), `PropertyConstraintList.cpp` (PCL), `Constraint.cpp`, and `src/Mod/Sketcher/Gui/EditDatumDialog.cpp`;
  - `src/Mod/Spreadsheet/App/Sheet.cpp`, `PropertySheet.cpp`, `Cell.cpp`;
  - `src/Gui/Dialogs/DlgExpressionInput.cpp` (DEI), `src/Gui/SpinBox.cpp`.
- **FreeCAD's main** at `876271d660` (2026-10-07), for history. 1.1 branched at `af2d42a4aa` (2025-11-13); the tag isn't an ancestor of main. Section 4 has what main changed since.
- **Probes,** 2026-12-14, run twice: on macOS arm64, in the 1.1.3 release bundle (`/Applications/FreeCAD.app`, `freecadcmd`, "1.1.3R20260725"); and on the CI VM (x86-64 Linux), in the oracle's environment (`pixi run -e oracle freecadcmd`, "FreeCAD 1.1.3 Revision: 20260725"), the FreeCAD the oracle compares with. Their outputs agree line for line but in two places: row N6, and the C++ type name in the message for a complex result (`NSt3__110shared_ptrI15PyObjectWrapperEE` under macOS's libc++, `St10shared_ptrI15PyObjectWrapperE` under Linux's libstdc++, section 1.5), the same refusal. Scripts `probe.py`, `sketch.py`, `p3.py`, `p4.py`, and `p5.py`, in this note's pull request description (#694). A claim marked *(probed)* was observed. One result is platform-dependent (section 2, row N6).

## 1. What FreeCAD 1.1.3 does

### 1.1 The grammar

A Bison grammar (EY, 225 lines) over a Flex lexer (EL). The precedence, lowest first (EY:64–71):

| Level | Tokens | Associativity |
|---|---|---|
| 1 | `?` `:` (conditional) | right |
| 2 | `==` `!=` `<` `>` `>=` `<=` | left |
| 3 | `+` `-` | left |
| 4 | `*` `/` `%` | left |
| 5 | a number followed by a unit (`NUM_AND_UNIT`) | — |
| 6 | `^` | **left** |
| 7 | unary `-` (`NEG`) | — |
| 8 | unary `+` (`POS`) | — |

So:

- **Unary minus binds tighter than `^`:** `-2^2` is 4, not −4 *(probed)*. `-(2^2)` is −4.
- **`^` is left-associative:** `2^3^2` is 64 *(probed)*; TestSpreadsheet's comment says so on purpose, "to follow excel, openoffice, matlab, octave".
- **A unit binds to the number before it, tighter than `/` and `*`:** `4/2mm` is 4 / (2 mm) = 2 mm⁻¹ *(probed)*; `5mm^2` is 5 mm² (the `^2` belongs to the unit, `unit_exp '^' integer`, EY:138). `L/2mm` therefore divides by 2 mm.
- **Comparisons chain left:** `1 < 2 < 3` is `(1 < 2) < 3`, comparing a boolean with 3 (TestSpreadsheet `testImplicitRelOpChains`).
- **The conditional** `c ? a : b` (EY:110) tests Python truthiness of `c` (EX:3252): any value not exactly 0 is true, so `1e-8 ? 1 : 2` is 1 *(probed)*. The simplifier, though, calls a value true only at or above `Precision::Confusion()`, 1e-7 (EX:176, `e5c912e0f3`).
- **Other forms:** function calls `f(a; b)` with `;` or `,` between arguments (EY:117–124); strings `<<text>>` (EL:168), which also quote a label or a document's name; ranges `A1:B3` (EY:127); indexing and slicing `x[i]`, `x[a:b:c]` (EY:198–207); attribute access `x.y` on any value (EY:212); `name#obj.prop` across documents (EY:181).
- **Two-part US lengths:** `num USUNIT num USUNIT`, as in `2'2"` (feet and inches, EY:85, `f552b72539`).
- **No assignment, no statements, no user functions.** An expression is one value.

**The `=` prefix is a GUI key, not syntax.** Typing `=` in a spin box bound to a property opens the formula dialog (`SpinBox.cpp:221–228`); a spreadsheet cell whose text starts with `=` is parsed as an expression, one starting with `'` is a string, and anything else is tried as a number or quantity (`Cell.cpp:301–345`). The parser itself never sees `=`.

### 1.2 Numbers

- **Integers** `[0-9]+` are read by `strtoll` (EL:335–342). One at `LLONG_MAX` or `LLONG_MIN` throws "Integer overflow"/"underflow", so any integer literal past 2⁶³ − 2 is refused. The integer 1 is its own token (`ONE`), so `1/mm` can be a unit.
- **Decimals** `[0-9]*\.[0-9]+(e[+-]?[0-9]+)?`, `[0-9]+e[+-]?[0-9]+` (EL:332, 334). `1.` isn't a number: it lexes as `1` then `.`.
- **A comma is a decimal point too:** `[0-9]*,[0-9]+` (EL:333). Flex takes the longest match, so `max(1,2)` is `max(1.2)`, 1.2, and is saved as `max(1.2)` *(probed)*; `max(1, 2)`, with a space, is 2. `1,5 + 1` is 2.5 *(probed)*.
- **`num_change`** (EX:3559–3586) copies the digits into a 40-byte buffer, the comma turned to a point; **at 40 characters it returns 0.0 silently** (EX:3573). The 40-character literal `1.00000000000000000000000000000000000001` evaluates to 0 and is saved as `0` *(probed)*. Then `strtod`, under `LC_NUMERIC=C`, which FreeCAD's `main` sets (`src/Main/MainCmd.cpp:58–59`, `MainGui.cpp:136–145`): a result of 0 with `ERANGE` throws "Number underflow.", ±`HUGE_VAL` "Number overflow." (`1e400`). A subnormal result is accepted.
- **Constants** (EL:344–351): `pi`, `e`, `True`/`true` (1), `False`/`false` (0), `None` (0).
- **No locale in the parser:** 1.1.3 has none; main adds a separate localising front end (section 4).

### 1.3 Names, and the words they can't be

- **Identifiers:** `({L}{M}*|_)({L}{M}*|{N}|_|@)*`, Unicode letters with marks, digits, `_`, and `@` (EL:372). A cell address `$A$1` has its own token; a plain `A1` is an identifier.
- **A function** is an identifier followed by `(`, with `[\20\t]*` between (EL:357). `\20` is octal 16 (DLE), not a space, so **`sin (30)` fails to parse** *(probed)* while `sin(30)` works. An unregistered name before `(` is "Unknown function" (EX:1836).
- **Every unit symbol and constant is a token, not an identifier.** Flex prefers the longest match and, on a tie, the earlier rule, and the unit rules (EL:182–330) come before the identifier rule. So `mm`, `in`, `m`, `s`, `h`, `g`, `l`, `t`, `A`, `C`, `F`, `G`, `H`, `J`, `K`, `M` (arc minute), `N`, `S`, `T`, `V`, `W`, `e`, `pi`, and the rest can't name anything an expression reads. A property called `W` can be created from Python, but `Params.W` doesn't parse, and binding an expression to a property called `F`, `A`, or `mm` fails with "Expression can not evaluate to a value." *(probed)*. `Wd`, being longer than `W`, is an identifier.
- **The checks are partial:** a spreadsheet alias must match `^[A-Za-z][_A-Za-z0-9]*$`, not be a cell address, not be a unit or a constant (`PropertySheet.cpp:146–171`, `338ca55622`, `ffa1189634`), and not clash with a property of the sheet (`Sheet.cpp:1589–1606`). The GUI's Add Property dialog refuses units and constants (`DlgAddProperty.cpp:620–627`). **Function names aren't reserved** (an alias `sin` is allowed, and `sin` alone reads it), and **the Python API checks nothing**.
- **Sketch constraint names** that aren't identifiers are written `<<name>>` in a path (`PCL:72–77`).

### 1.4 Evaluation: values are Python objects

Every node evaluates to a Python object (`_getPyValue`), and the operators are Python's number protocol (`calc`, EX:1363–1473). A dimensionless value becomes a Python `int` when it's integral and a `float` otherwise (`pyFromQuantity`, EX:501–514); a value with a unit is a `Base.Quantity` whose handlers do the unit work (QP:368–549). So:

- **`/` is true division:** `7/2` is 3.5 *(probed)*.
- **Dimensionless integers are Python's unbounded integers:** `2^64 + 1 - 2^64` is exactly 1 *(probed)*, where doubles give 0. One of 2⁶³ or more is read as −1 in a function or beside a unit: `PyLong_AsLong` fails, and nothing looks (`pyToQuantity`, EX:483, `QuantityPyImp.cpp:359`). Python's error is left behind, so `evalExpression` raises a `SystemError` for `sqrt(2^64)` and `2^64 * 1 mm`, "returned a result with an exception set", over "Python int too large to convert to C long" *(probed, M7.7)*, while a bound property is set to −1 mm first, by reading (`PropertyExpressionEngine.cpp:773–800`).
- **`%` is Python's floor modulo:** `-7 % 3` is 2; the function `mod(-7; 3)` is C's `fmod`, −1 *(probed)*. On a quantity, `%` takes the floor modulo of the two values and keeps the left's unit, ignoring the right's (QP:472–510): `10mm % 3deg` is 1 mm *(probed)*.
- **`+` and `-` of different units** throw "Quantity::operator +(): Unit mismatch in plus operation" (QC:210–237). A dimensionless number is a unit of its own: `10 + 5mm` is an error *(probed)*.
- **`*` and `/`** multiply and divide the units (QC:173–191). A quantity divided by zero is IEEE's: `1mm/0` is `inf mm`, accepted *(probed)*; a dimensionless `1/0` is Python's `ZeroDivisionError`, "division by zero" *(probed)*.
- **`^`** with a quantity base takes a dimensionless exponent and raises each unit exponent by it, refused unless every product is within `DBL_EPSILON` of an integer, "pow() of unit not possible" (`Unit.cpp:210–225`, `daa23162a4`). An exponent that is itself a quantity, as a quotient of two lengths is and a function's result, is cut to a `signed char` for the unit and used whole for the value (`Quantity::pow(const Quantity&)`, `Quantity.cpp:193–203`), so `(2 mm) ^ (3 mm / 2 mm)` is 2.8284271247461903 mm *(probed, M7.7)*. With two plain numbers it's Python's `**`: `(-8)^(1/3)` is a complex number, which no property takes ("Invalid type '...PyObjectWrapper'") *(probed)*.
- **Comparisons:** two quantities compare by value only when their units are equal; `<` of different units throws "quantities need to have same unit to compare" (QC:129–171), and `==` of different units is false. **A quantity against a plain number compares values, ignoring the unit:** `1mm == 1` is true *(probed)* (QP's `richCompare`, its second branch). `0.1 + 0.2 == 0.3` is false *(probed)*: equality is exact.
- **NaN is a value:** `sqrt(-1)` is stored as `nan` and the recompute reports nothing *(probed)*. `45c2e5cb21` (2020-06-06) refused it; `89ddab33f6` the next day moved the check to the GUI dialog (DEI:377), so only the dialog refuses it.

### 1.5 Units

- **A unit is eight signed exponents,** in the order mm, kg, s, A, K, mol, cd, **deg** (`Unit.h:39–41`): angle is a base dimension. Each is an `int8_t` held to −8 … 7, "Unit exponent overflow"/"underflow" outside (`Unit.h:44–46`, 102–112; `c61c12d834`). `Unit::root` refuses an exponent the root doesn't divide (`Unit.cpp:191–208`).
- **A quantity is a `double` and a unit,** the value in the internal units: millimetres, kilograms, seconds, degrees. The lexer's units (EL:182–330) are scale factors to them: `m` 1000, `in` 25.4, `ft` 12 × 25.4 worked out in doubles, 304.79999999999995, one double below 304.8 (`UnitsConvData.h:30–31`) *(probed, M7.7)*, `rad` 180/π, `gon` 0.9, `M` and `′` an arc minute, `AS` and `″` an arc second (QC:334–476). Force is kg·mm/s², so `N` is 1000 (QC:393).
- **Type names** (Length, Area, Angle, …, 58 of them) are lookups of an exponent vector (`Unit.cpp:43–111`). Angle and AngleOfFriction share one vector, as Stress and Pressure do.
- **Unit schemas** (10: Internal, MKS, Imperial, ImperialDecimal, Centimeter, ImperialBuilding, MmMin, ImperialCivil, FEM, MeterDecimal; `UnitsSchemasData.h`) change only how a quantity is shown (`getUserString`); stored values are always internal units. The decimals shown default to the schema's, a user preference (`UnitsApi.cpp:69–76`).

### 1.6 Functions

68 names are registered (EX:3664–3737). The math ones and their unit rules (EX:2440–2551; arity EX:1723–1840):

| Function | Arguments | Units | Computes with |
|---|---|---|---|
| `sin` `cos` `tan` | 1 | an angle or **dimensionless, read as degrees**: `sin(30)` is 0.49999999999999994 *(probed)*, `sin(1 rad)` sin 1 | `toRadians`, then libm |
| `asin` `acos` `atan` | 1 | dimensionless; the result in degrees | libm × 180/π |
| `atan2` | 2 | both units equal; the result in degrees | libm |
| `exp` `log` `log10` `sinh` `cosh` `tanh` | 1 | dimensionless | libm; `log10` is `log(x)/log(10)`, not `log10` |
| `sqrt` `cbrt` | 1 | the unit's square or cube root, or refused | libm |
| `abs` `round` `trunc` `ceil` `floor` | 1 | kept | `round` and `trunc` are Boost's: half away from zero, `round(-2.5)` is −3 *(probed)* |
| `mod` | 2 | equal, or either dimensionless; the first's unit (`145af5cddc`) | `fmod` |
| `pow` | 2 | the exponent dimensionless; with a unit, "an integer" by a one-sided test, `exponent - round(exponent) < 1e-9` (EX:2525), so `pow(2mm; 1.5)` passes it and fails in `Unit::pow` | `std::pow` |
| `hypot` `cath` | 2 or 3 | all equal | `sqrt(pow(a,2) + pow(b,2) …)`, **not** `std::hypot`: `hypot(1e200; 1e200)` is `inf` *(probed)* |
| `min` `max` `sum` `average` `stddev` `count` | 1+, ranges too | `min`/`max` by `Quantity::operator<`, refusing mixed units; `sum` by `+=` | collectors (EX:1870–2017) |
| `and` `or` `not` | 1+, 1 | any; truthy at 1e-7 (EX:176) | `1b3851c502` (2025-08) |

The rest build Python values: `vector`, `matrix`, `placement`, `rotation*`, `m*` and `v*` (vector and matrix algebra), `list`, `tuple`, `str`, `parsequant` (a string read as a quantity), `create`, and `href`/`hiddenref`, a reference that doesn't make a dependency, so it may close a cycle.

### 1.7 A result into a property

`PropertyExpressionEngine::execute` hands each value to the target's `setPathValue` (PEE:800), unless it's equal to what the property holds (`isAnyEqual`, PEE:793: doubles within a relative `DBL_EPSILON`), so an unchanged value touches nothing (`c6d87e69b5`).

- **A quantity property** (`PropertyQuantity::setPathValue`, PU:118–127) takes the value **and the unit, whatever it is** (PU:123). The App layer checks nothing: a Length given `10 deg` becomes 10°, given `4/2mm` becomes 2 mm⁻¹, and given `2mm^2` becomes 2 mm², **and keeps that unit after the expression is cleared** *(probed)*. A dimensionless result keeps the property's unit, so `10` into a length is 10 mm and `90` into an angle 90° *(probed)*. Only the GUI's dialog refuses "Unit mismatch between result and required unit" (DEI:382–391), and it says "unit discarded" for a unit into a unitless field.
- **Bounds are skipped:** `PropertyLength` clamps to its bounds, 0 or more, when set from Python (`PropertyQuantityConstraint::setPyObject`, PU:182–206; `LengthStandard`, PU:37, 256), but `setPathValue` doesn't clamp: `-5` into a length is −5 mm, where `o.L = -5` gives 0 *(probed)*. The dialog checks a range (DEI:289–306); the App doesn't.
- **An integer property** rounds half away from zero and ignores a unit (PS:140–162): `2.5` is 3, `-2.5` is −3, `3.4mm` is 3 *(probed)*.
- **A float property** takes the value and drops any unit (PS:1083–1108).
- **A failed evaluation leaves the old value** in the property, and the error (the message, then "in property binding 'Doc#Obj.Prop'") on the object: `10 + 5mm` left the length at its last value *(probed)*.

### 1.8 What an expression can reference

An identifier is an `ObjectIdentifier`: an optional document, an optional object, a property, then sub-components (`Placement.Base.x`, `Constraints.width`, `Constraints[3]`, a list's `[i]`). Resolution (OI:842–970):

- **One component** is a property of the expression's own object. **Two or more:** the first is tried as an object, then, if the second isn't one of its properties, as a property of the owner (OI:917–945).
- **An object is found by its internal name, then by its label** (OI:787–840). A name that's both one object's name and another's label is ambiguous, an error; two objects with the same label refuse the lookup with a warning. `<<Label>>` forces the label; `.prop` forces the owner.
- **Anything** reachable: another object's property, a spreadsheet cell or alias (`Sheet.alias`, `Sheet.B2`), a VarSet's property, a sketch's constraint by name or index, another open document's object (`Doc#Obj.prop`), and pseudo-properties that reach Python: `_self`, `_app`, `_py`, `_math`, `_re`, `_coll`, `_gui`, `_part`, `_cq`, `_shape`, `_pla`, `_matrix` (OI:1231–1245).
- **Its errors** (OI:1920–1975): "Document object 'Q' not found", "Property 'x' not found", "Ambiguous document object name 'X'".

### 1.9 Dependencies, cycles, and order

- **Each object owns one engine** holding its bindings, path to expression (`ExpressionEngine`).
- **Across objects, a reference is a link:** the owner gains the referenced object in its out-list, so the document's DAG recomputes the referenced object first. **The granularity is the object:** a binding may not reference any object that depends on its owner, even a property that doesn't, "cyclic reference to Doc#Obj" (PEE:895–903) *(probed)*. Main makes this property-aware behind a switch (section 4).
- **Within an object,** the engine builds a graph of its own bindings, detects a cycle by DFS, ".Constraints.Length reference creates a cyclic dependency." (PEE:606–656), and evaluates in topological order (PEE:663–690). Both checks run when a binding is set (`validateExpression`, PEE:878–932), so a cycle is refused at the edit, never found at recompute.
- **In recompute** (`Document::_recomputeFeature`, `Document.cpp:3007–3022`): the object's engine runs for its input properties, then the feature's `execute`, then the engine for its output properties.
- **On load,** bindings aren't re-evaluated unless their property is transient (`ExecuteOnRestore`, PEE:705–721): **the saved values stand** until something is touched.

### 1.10 Deleted, renamed, relabelled

- **A referenced object deleted:** the binding stays, the property keeps its last value, and the next recompute fails naming it, "Document object 'Q' not found in 'Q.x'" *(probed)*. The auto-erase that once did otherwise is commented out, with the note "I think it is better to cause error and get user's attention" (PEE:997–1024).
- **A label changed:** every `<<Old>>` becomes `<<New>>` (`CopyOnLabelChange`, PEE:1123–1158, `88962a8c45`) *(probed)*. A reference by internal name never changes, since names are immutable.
- **An alias renamed** rewrites its readers (`testRenameAlias2`); **a dynamic property renamed** rewrites them too (`5bdfba3a1a`, 2025-05); **a property removed** removes its own binding (`DocumentObject.cpp:704–734`).
- **A sketch constraint renamed or renumbered** (geometry deleted, constraints reordered) rewrites every binding's path, in every open document (`PCL:199–250`, SO:10213–10229); a constraint deleted drops its binding.

### 1.11 What the file holds

Each object's `ExpressionEngine` is saved as `<Expression path=".Constraints.w2" expression="Params.Wd * 2"/>` (PEE:304–333) *(probed)*, beside the property's own value, `<Float value="30.0000000000000000"/>`.

- **The expression isn't the user's text:** it's the tree printed again (`toString(true)`). Numbers are printed with 15 significant digits (EX:1319, `338bf2ca3a`), so `0.12345678901234567` is saved as `0.123456789012346`, a different value once read back *(probed)*; spacing and parentheses are normalised (`7/2` → `7 / 2`, `(-2)^2` → `-2 ^ 2`, `2mm^2` → `2 (mm ^ 2)`); `,` separators become `; ` (section 1.2).
- **The printer and the parser disagree on one form:** `-(2mm)^2`, 4 mm², is printed `-2 mm ^ 2`, which parses as −(2 mm²), **−2 mm²** *(probed)*: a save and reload changes the value. The printer puts no parentheses around `-x` under `^` (NEG's priority is above POW's, EX:1625–1652), and the grammar then gives the `^2` to the unit.
- **Values** go through the zip writer: classic locale, **fixed, 16 decimals** (`Writer.cpp:318–324`). `1.234567e-10` is written `0.0000000001234567`, seven significant digits *(probed)*; anything below 5e-17 is written 0.

### 1.12 Sketch constraints

- **A dimension is bound by its path:** `Constraints.width` by name, or `Constraints[4]` by index, an index canonicalised to the name when there is one (`PCL:611–631`). From another object: `Sketch.Constraints.width` *(probed)*.
- **What it reads** is `getPresentationValue`: a length in mm, an angle in degrees (`Constraint.cpp:109–133`).
- **What it takes** is the bare value, **its unit ignored** (`PCL:515–579`): `45 deg` into a horizontal distance is 45 mm *(probed)*. An angle constraint converts the value from degrees (PCL:547).
- **Reference (non-driving) constraints can't be bound,** "Reference constraints cannot be set!" (SO:10146) *(probed)*; nor can a sketch's own reference constraint be read in its own bindings (SO:10150–10161). **Switching a bound constraint to reference drops its binding silently** (SO:920) *(probed)*.
- **Each binding change re-solves the sketch** when recomputes are off (SO:11553–11576).
- **`setDatum` on a bound constraint isn't refused:** `setDatum(c, 12 mm)` sets 12 and the next recompute puts the expression's 30 back *(probed)*. The GUI's datum dialog opens bound to the expression instead (`EditDatumDialog.cpp:177`).
- **A drag** treats a bound dimension as any driving dimension: the solver holds it, and moves only what's free. Dragging a line's end to (50, 25) with its x bound to 30 left it at (30, 25); changing the parameter to 40 moved it to (40, 25) *(probed)*. Neither the drag code (`moveGeometry`, SO:1496) nor `Sketch.cpp` mentions expressions.
- **The view** colours a bound dimension's label apart and appends " (ƒ𝑥)" (`EditModeConstraintCoinManager.cpp:1868`, 2164).
- **Flipping an angle to its supplement** rewrites its expression as `180 ° - (expr)`, or strips that prefix (SO:1173, 1224–1245).
- **On load,** a binding to a constraint that isn't dimensional, or doesn't exist, is dropped with a warning (SO:10900–10919).

### 1.13 VarSet and the spreadsheet

FreeCAD has two parameter stores, and any property of any object can serve as a third.

- **`App::VarSet`** (`VarSet.cpp`, 35 lines) is an empty `DocumentObject`: its parameters are dynamic properties the user adds, each with a type (`App::PropertyLength`, `App::PropertyAngle`, `App::PropertyFloat`, …), a group, and a tooltip. A parameter's name must be an identifier that's no unit or constant (in the GUI only, section 1.3). The formula dialog can move a value into a VarSet and rewrite its readers (`DlgExpressionInput.cpp`, `renameObjectIdentifiers`).
- **`Spreadsheet::Sheet`** cells are bound by address or alias. Its rules are in section 1.3; its cells are typed by their content, not declared.

### 1.14 The second grammar: quantity input

Quantity input fields and `Units.Quantity("…")` use another parser, `src/Base/Quantity.y`, which disagrees with the expression grammar: **`^` is right-associative and binds tighter than unary minus** (`Quantity.y:35–39`, so `-2^2` is −4 there), its `sin`/`cos`/`tan` take radians from the raw value (`Quantity.y:59–72`), and it has no names. UnitTests' `testTrigonometric` holds that `sin(pi)` is sin π through it (`UnitTests.py:178–182`).

## 2. Edge cases, probed

Each row is FreeCAD 1.1.3's answer *(probed)* and the rule that gives it. "Saved" is what the file then holds.

| # | Input (target) | FreeCAD 1.1.3 | Why |
|---|---|---|---|
| P1 | `-2^2` | 4 | NEG above `^` (EY:69–70) |
| P2 | `2^3^2` | 64 | `^` left (EY:69) |
| P3 | `-7 % 3`; `mod(-7; 3)` | 2; −1 | Python's floor modulo; `fmod` |
| P4 | `4/2mm` (a length) | 2 mm⁻¹, the length's unit changed | unit binds to its number; PU:123 |
| P5 | `10 deg` (a length) | 10°, the length now an angle | PU:123 |
| P6 | `10 + 5mm` | error, the old value kept | a dimensionless number isn't a length |
| P7 | `max(1,2)` | 1.2, saved `max(1.2)` | comma decimal (EL:333) |
| P8 | `5mm^2`; `sqrt(4mm^2)`; `-2mm^2` | 5 mm²; 2 mm; −2 mm², saved `=5 (mm ^ 2)` | the `^2` belongs to the unit (`unit_exp '^' integer`, EY:138); `TestSpreadsheet.py` `testUnits`, `test_sqrt` |
| N1 | `sin(30)`; `sin (30)` | 0.49999999999999994; parse error | degrees; `[\20\t]` (EL:357) |
| N2 | `round(2.5)`; `round(-2.5)` | 3; −3 | Boost, half away from zero |
| N3 | `2.5`, `-2.5`, `3.4mm` (an integer) | 3, −3, 3 | PS:151–157 |
| N4 | `-5` (a non-negative length) | −5 mm | `setPathValue` doesn't clamp |
| N5 | `1 rad`, `90` (an angle) | 57.29577951308232°, 90° | `rad` is 180/π |
| N6 | `3000000000` (a float) | **2147483647** on arm64, **−2147483648** on x86-64 | EX:351 casts to `int`, not `long`: undefined, saturating on arm64; **−2147483648 on the oracle's x86-64** (`cvttsd2si`'s integer indefinite), so the two platforms disagree. Hits literals and aggregate results between 2³¹ and 2⁶³ |
| N7 | `2^64 + 1 - 2^64` | 1 | Python integers |
| N8 | `1mm/0`; `1/0` | `inf mm`, no error; "division by zero" | C++ double vs Python |
| N9 | `sqrt(-1)` | `nan`, no error | NaN checked only in the GUI |
| N10 | `hypot(1e200; 1e200)` | `inf` | `sqrt(pow+pow)` |
| N11 | `(-8)^(1/3)` | "Invalid type" | Python's complex power |
| N12 | `1mm == 1`; `0.1 + 0.2 == 0.3` | true; false | value-only compare; exact equality |
| N13 | `1e-8 ? 1 : 2` | 1 | Python truthiness |
| N14 | `10mm % 3deg` | 1 mm | `%` ignores the right's unit |
| N15 | `pow(2mm; 1.5)` | "pow() of unit not possible" | EX:2525's one-sided test passes it |
| S1 | `0.12345678901234567` | saved `0.123456789012346` | 15 digits (EX:1319) |
| S2 | a 40-character literal | 0, saved `0` | EX:3573 |
| S3 | `-(2mm)^2` | 4 mm², saved `-2 mm ^ 2`, **which reads back as −2 mm²** | printer and parser disagree (section 1.11) |
| R1 | a property named `F`, `A`, `mm`; `e` | can't be bound; "Invalid property specification." | unit and constant tokens |
| R2 | `Params.W` | parse error | `W` is Watt |
| R3 | `Q.x * 2`, then `Q` deleted | value stays 6, recompute fails "Document object 'Q' not found in 'Q.x'" | PEE:993–1024 |
| R4 | `<<Params>>.x`, then relabelled `Dims` | rewritten `<<Dims>>.x` | `CopyOnLabelChange` |
| R5 | `Q2.x = P.Fl + 1` where `P.Fl` reads `Q2` | "cyclic reference to p#P" | object-level check |
| K1 | `45 deg` into a sketch distance | 45 mm | PCL:537 |
| K2 | `setDatum` on a bound dimension | set, then the next recompute restores it | SO:855–890 checks no binding |
| K3 | a bound reference constraint; switching a bound one to reference | refused; binding silently dropped | SO:10146; SO:917 |
| K4 | dragging a point beside a bound dimension | the free direction moves, the bound one holds | the solver's driving constraint |

## 3. Bug fixes from its history

`git log 1.1.3` over `Expression.cpp`, the grammar and lexer (with `--follow` through the rename), `ExpressionParser.h`, `ObjectIdentifier.cpp`, `PropertyExpressionEngine.cpp`, `Quantity.cpp`, `Unit.cpp`, and the quantity grammar: **417 commits, 125 of whose subjects say fix, crash, regression, wrong, or fail.** Main adds 43 more since the branch, 4 by those words.

| File | Commits at 1.1.3 | Fix subjects | Main only |
|---|---|---|---|
| `Expression.cpp` | 145 | 48 | 16 |
| `Expression.y` (followed) | 20 | 6 | 3 |
| `Expression.l` (followed) | 34 | 4 | 5 |
| `ObjectIdentifier.cpp` | 76 | 19 | 5 |
| `PropertyExpressionEngine.cpp` | 82 | 19 | 11 |
| `Quantity.cpp` | 111 | 30 | 6 |
| `Unit.cpp` | 72 | 17 | 5 |

The ones that change behaviour Silico would port or avoid (all in 1.1.3):

| Commit | What broke | Lesson |
|---|---|---|
| `9d5d05a708` (2015-06, #2099) | Unary minus was `-1 * x`, below `^`; the unit rule took any exponent | Gave NEG its own level, above `^` (the source of P1) |
| `1da5543657` (2014-08) | A minus typed as U+2212, as a Swedish locale's is, wasn't one in the quantity grammar | The expression lexer has taken both since its first commit (`722a40dd41`, 2015-09); Silico's language is ASCII, and refuses it by name |
| `7b39e233e3` (2015-09) | `2e3`, with no decimal part, didn't lex | Every number form needs a lexer test |
| `9d617ce4c8` (2016-03) | `?:` and comparisons had the wrong precedence | — |
| `c506881614` (2016-03) | Parentheses mishandled by precedence | — |
| `909727ade8` (2016-03) | `1/unit` wasn't a unit | — |
| `0d6f777099` (2017-01, #2879) | `-(a + b)` printed as `-a + b`, changing the value on save | Printing must re-parse to the same tree |
| `eb32b3d831` (2016-09, #2767) | Needed parentheses dropped when printing | Same |
| `0574ac37ed` (2018-03, #3363) | Nested conditionals printed without parentheses | Same |
| `38ec63cba1` (2022-06, #6948) | `2*(5%3)` printed as `2*5%3`: same priority, different operator | Same; S3 shows one form is still wrong |
| `09c1b9ce90` (2023-02, #8562) | No space before a unit when printed | — |
| `183cd16263`, `338bf2ca3a` (2019, 2020) | Numbers printed with 17, then 16, then 15 digits, each with side effects | The text loses precision (S1) |
| `72dd6dfd9a` (2017-07, #3128), `145af5cddc` (2025-02, #19517) | `mod(7kg; 3mm)` first gave kg/mm, later refused | Unit rules got reversed once |
| `651d2fd751` (2017-12), `daa23162a4`, `b0b52cda32` (2023-02) | Unit exponent overflow in `pow`; a fractional power truncated the unit | — |
| `c61c12d834` (2015-06) | Unit exponents overflowed silently | The −8 … 7 bound |
| `006e1198dd` (2019-09) | An invalid quantity was `DBL_MIN`, a real value | — |
| `45c2e5cb21`, `89ddab33f6` (2020-06) | NaN refused, then the refusal moved to the GUI | N9 |
| `ae7bef9978` (2018-04, #3432) | Aggregates ignored arguments with units | — |
| `25c56b7864` (2016-11, #2646) | `sum` failed on units | — |
| `ec796329bf` (2017-09, #3192) | A self-reference made a back-link to itself | — |
| `5373f7e2f4` (2017-10) | Replacing an expression kept the old one's dependencies: invalid DAG | — |
| `114cdc6822` (2018-01, #3279) | Deleting a sketch read by expressions: "invalid DAG" | — |
| `9498691ea8` (2023-01) | A cycle through `Placement.Base.x` wasn't detected (an inverted `hasAttr` test) | Port `testCyclicDependencyOnPlacement` |
| `b75142850d` (2023-01, #8311) | The graph sized by the engine's own nodes, not its dependencies: constraint values not updated | — |
| `c6d87e69b5` (2022-03) | A hidden reference's loop recomputed forever | Skip unchanged values |
| `88962a8c45` (2017-10), `c311bab053` (2023-08) | Relabel and alias rename didn't update expressions | R4 |
| `5bdfba3a1a` (2025-05) | A renamed dynamic property left its readers dangling | — |
| `2bf376cffb` (2025-06) | A property's rename wasn't undone or redone | — |
| `338ca55622` (2017-03, #2894), `ffa1189634` (2024-10, #16846) | A unit, then a constant, accepted as an alias or a property name | R1: still incomplete |
| `e5c912e0f3` (2025-08, #15558) | A conditional whose condition simplified to a small number took the wrong branch | Truthiness now differs between eval and simplify |
| `1b9da7e423` (2025-07) | `simplify` of a function freed its arguments | — |

## 4. Where main differs

Main (`876271d660`) has these after the branch, none in 1.1.3:

- **`60be3e5193` (2026-08), "interpret quantity edits with default-unit semantics":** `App/QuantityInput.cpp`, one entry point for widget input that applies the field's unit to dimensionless additive terms before evaluating (so `10 + 5mm` in a length field becomes 15 mm), checks units and ranges in App, and adds the grammar rule `'(' exp ')' unit_exp`, `(a + b) mm`. Its printer change adds parentheses only when a unit's left operand isn't a number, so S3, whose left is the number 2, isn't touched by it, by reading.
- **`85a0d991e3` (2026-08), "normalize localized expression input":** a front end that rewrites locale decimals and separators to canonical syntax before the unchanged parser, which "must remain locale-independent because it is used for persistence".
- **`93cd158dde` (2025-11), with `a9cdd66d7b`'s fine-grained recompute:** cycle checks by property, not object, when enabled.
- **`ed5c2ec039` (2026-08):** unary plus in the quantity grammar.
- **`0872d45827` (2026-02):** the parser's interface returns `unique_ptr`s; no behaviour change.

The bug of N6 (EX:351) is still on main.

## 5. Tests to port

"Port" is marked for a document whose values are expressions over named parameters: **yes**, **adapt** (its idea, with Silico's rules), or **no**.

| Test (1.1.3) | What it checks | Port |
|---|---|---|
| `tests/src/App/Expression.cpp`: `tokenize`, `tokenizeOne`, `tokenizeNum`, `tokenizeInt`, `tokenizeID`, `tokenizeUnit`, `tokenizePi`, `tokenizeE`, `tokenizeConstant`, `tokenizeEqual` … `tokenizeGreaterThanEqual`, `tokenizeMinus`, `tokenizeCell1`–`3`, `tokenizeString`, `tokenizeFunc` (28 in all; `tokenizeExponent`, `NumAndUnit`, `Pos`, and `Neg` are empty TODOs) | Each token kind and its column | Adapt: one test per token Silico keeps |
| `Expression.cpp`: `toString`, `test_pi_rad`, `test_e_rad` | `pi rad` prints as written | Adapt, if constants and units combine |
| `Expression.cpp`: `Evaluate.test_evaluate_simple`, `_function`, `_refer_to_var`, and the three `simplify` twins | `1 + 2` is 3, `sqrt(4)` is 2, `sqrt(2 + Var)` with Var 2 is 2, the text unchanged | Yes |
| `tests/src/App/ExpressionParser.cpp`: `isTokenAConstant`; `functionPARSEQUANT` | Reserved words; a string read as a quantity | Yes; no |
| `tests/src/App/PropertyExpressionEngine.cpp`: `executeCrossPropertyReference` | `parsequant` of a string property | No |
| `tests/src/App/Property.cpp`: `RenameProperty` (14) | `renameProperty`, `updateExpressionSameContainer` and `DifferentContainer`, `renamePropertyChain`, `renamePropertyWithExpression`: the readers rewritten; `renameToExistingProperty`, `renameToInvalidProperty`: refused; `undoRenameProperty`, `redoRenameProperty`; static, locked, and other-document properties | Yes (M7.5, `rename_parameter`), but the static, locked, and other-document ones: no counterpart |
| `tests/src/Mod/Spreadsheet/App/RenameProperty.cpp`: `renameProperty` | A cell that reads a renamed property is rewritten | Yes (M7.5) |
| `tests/src/App/VarSet.cpp`: `createVarSet`, `addProperty` | A VarSet holds a typed property | Adapt: a parameter added and read |
| `tests/src/Base/Unit.cpp` (28): `pow_*`, `square_root`, `cube_root`, `zero_root`, `TestPow3div2`, `overflow`, `underflow`, `string_*` | Exponent arithmetic, its bounds, its printing | Yes, if units carry exponents |
| `tests/src/Base/Quantity.cpp` (19 plus 11 locale): `TestAdd`, `TestSub`, `TestLessOrGreater` (a mismatch throws), `TestPow*`, `TestEqual`, `TestDiv`; `psi_*`, `voltage_*` | Quantity arithmetic and unit errors; conversions | Yes for arithmetic; no for psi and volts |
| `src/Mod/Test/Document.py`: `DocumentExpressionCases.testExpression` | A cross-object binding, cleared, recomputes clean; `2*(5%3)` is 4 (#6948) | Yes |
| `Document.py`: `testCyclicDependencyOnPlacement` | Two bindings that read each other are refused at the second | Yes, as two parameters |
| `Document.py`: `testIssue4649` | Bindings survive undo, redo, save and reload | Adapt, to Silico's undo stack (M5.2) |
| `Document.py`: `PropertyTests.testRemovePropertyExpression` | Removing a property drops its binding and dependency | Adapt: removing a parameter read by an expression |
| `src/Mod/Test/UnitTests.py`: `testConversions`, `testImperial` | `10 m` is 10,000; `3/8 in` 9.525; `2*pi rad` 360; `1'(3+7/16)"` 392.1125 | Yes for the units kept |
| `UnitTests.py`: `testTrigonometric` | The quantity grammar's radians (section 1.14) | No |
| `src/Mod/Spreadsheet/TestSpreadsheet.py`: `test_cos`, `test_sin`, `test_tan`, `test_abs`, `test_exp`, `test_log`, `test_log10`, `test_round`, `test_trunc`, `test_ceil`, `test_floor`, `test_asin`, `test_acos`, `test_atan`, `test_sqrt`, `test_mod`, `test_atan2`, `test_pow`, `test_hypot`, `test_cath`, `test_min`, `test_max` | Each function with and without units, and its unit errors | Yes, each function kept, its values by hand |
| `TestSpreadsheet.py`: `testPrecedence` | 29 cases of precedence and associativity, and that each prints back as written | Yes, with Silico's own `^` and unary minus |
| `TestSpreadsheet.py`: `testImplicitRelOpChains`, `testExplicitRelOpChaining`, `testRelationalOperators`, `testTernaryOperator`, `testParensAroundCondition`, `testIssue3363` | Comparisons and conditionals | If kept |
| `TestSpreadsheet.py`: `testUnits`, `testNumbers`, `testQuantitiesAndFractionsAsNumbers` | `2mm*3mm`, `(4mm)^2`, `5mm^2`, `.5e-2`, `4/2mm` | Yes; `5mm^2` as a refusal, reading two ways (P8; M7.0's design, section 2.2) |
| `TestSpreadsheet.py`: `testIssue19517`, `testIssue3432` | `mod` of mixed units refused; `max` with units | Yes |
| `TestSpreadsheet.py`: `testAlias`, `testAmbiguousAlias`, `testSetInvalidAlias`, `testSetInvalidAlias2`, `testRenameAlias`, `testRenameAlias2`, `testRenameAlias3` | Name rules (no cell address, no unit, no duplicate); renames rewriting readers; a label rename rewriting `<<…>>` only | Adapt, to parameter names and renames |
| `src/Mod/Sketcher/SketcherTests/TestSketchExpression.py`: `testConstraintWithExpression` | A constraint bound to another by name; a self-cycle and a two-cycle refused with "reference creates a cyclic dependency" | Yes |
| `TestSketcherSolver.py`: `testIssue3245`, `testIssue3245_2` | Deleting geometry renumbers bound constraints' paths; deleting a bound constraint drops its binding | Adapt: Silico's constraints have IDs, not indices |
| `tests/src/Mod/Sketcher/App/SketchObject.cpp`: `testReverseAngleConstraintToSupplementaryExpression*` (3) | `180 - (expr)` added and stripped on a flip | If Silico flips angles |
| `tests/src/Mod/PartDesign/App/BackwardCompatibility.cpp`: `TestTwoLengthsPad*Expression` (3) | Migrating bound `Length`/`Length2` | No (FCStd import, later) |

Section 2's rows are hand-checked cases to add beside them: P1, P2, P4, P6, N1, N2, N3, N4, N9, S1, S3, R3, K2, and K4 each pin a choice Silico has to make one way or the other.

## 6. Determinism

- **libm:** `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `exp`, `log`, `sinh`, `cosh`, `tanh`, `cbrt`, `pow` (the function, `hypot`, `cath`, and `^` on floats or quantities, through CPython's `float.__pow__`) are the platform's, not correctly rounded, so FreeCAD's last bits can differ between macOS, glibc, and Windows. `sqrt`, `fmod`, `ceil`, `floor`, `trunc`, `round`, `+ − × ÷`, and the `toRadians` product are IEEE-exact. `log10` is `log(x)/log(10)`, two roundings.
- **Measured (M7.7):** over the oracle's rows (section 8), Silico's answers and FreeCAD's are the same double wherever `+ − × ÷`, `sqrt`, `abs`, `min`, `max`, `floor`, `ceil`, and `round` are all there is, and otherwise at most 1 double apart, on Linux x86-64: 1 in `^`, `exp`, `hypot`, `ln`, and `log10` (`log10(1000)` is 2.9999999999999996 in FreeCAD), 0 in `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, and `pow`. The oracle allows 4, by M7.0's rule (section 10).
- **Two number systems in one expression:** dimensionless integers are exact (Python's), everything else is a double, and which one a value is depends on whether it happens to be integral (EX:501–514). `2^53 + 1` is exact; `2^53 + 1.0` isn't.
- **Undefined behaviour** at EX:351 makes N6 platform-dependent.
- **Text:** the saved expression is printed with 15 digits and the saved value with 16 fixed decimals (sections 1.11, 2), so neither round-trips every double; the reloaded value is the saved one until a recompute (section 1.9), and a recompute may then give a different last bit.
- **Order:** within an object, the topological sort is Boost's over node ids assigned in the expression map's order (`std::map` keyed by path), so it's stable for a given document; across objects, the document's DAG.

## 7. Observations for Silico's design

Not decisions: what the study suggests, for the design note and the maintainer.

1. **Grammar size.** FreeCAD's language is a general one: 68 functions, strings, ranges, vectors and matrices, attribute access, other documents, and Python pseudo-objects. A document of named parameters needs perhaps a fifth of it: numbers, units, `+ − × ÷ ^`, unary minus, parentheses, the math functions of section 1.6's table, `pi`, and names. Comparisons and `? :` are the next question; strings, ranges, vectors, `href`, and anything reaching Python have no field to land in. ARCHITECTURE.md's agents-first stance favours a grammar small enough to list whole in `schema`.
2. **Where FreeCAD's grammar surprises.** `-2^2` = 4 (P1), `^` left-associative (P2), `4/2mm` = 4/(2 mm) (P4), `max(1,2)` = 1.2 (P7), `sin (x)` a parse error (N1), `%` and `mod` disagreeing on negatives (P3), and a second grammar for quantity fields that disagrees with the first (section 1.14). Each needs a written choice and a test; copying FreeCAD's exactly would make the oracle agree, choosing otherwise would make Silico agree with mathematics. CLAUDE.md's rule, behaviour follows SolidWorks, points at SolidWorks' equations, written into docs/ux/solidworks.md §8 beside this note; Fusion publishes its precedence (docs/ux/fusion.md, *Parameters*).
3. **Reserved words.** FreeCAD's units and constants take ~150 names out of the identifier space, among them single letters (`A`, `C`, `F`, `G`, `H`, `J`, `K`, `M`, `N`, `S`, `T`, `V`, `W`, `e`, `g`, `h`, `l`, `m`, `s`, `t`), and its checks are partial (R1, R2). A smaller unit list, or a unit spelled apart from a name, or a refusal at the gate of a parameter named like a unit, function, or constant, would each avoid R1 and R2.
4. **The units model.** FreeCAD's is an eight-exponent vector with angle as a base dimension, internal units mm and degrees, which matches Silico's document (mm and degrees, ARCHITECTURE.md). Its two conventions that matter here: **a dimensionless result takes the field's unit** (`10` into a length is 10 mm), and **a dimensionless argument to a trig function is degrees**. Its weakness is where it's enforced: only the GUI refuses a unit mismatch (P4, P5, K1), and a dimensionless term can't be added to a length (P6), which main is now papering over in widget input (section 4). Silico's clients are equal (invariant 3), so whatever the check is, it would live in the core, and a field's expected unit would come from the document's types, as the gate's value ranges do.
5. **From double to fixed point.** FreeCAD stores the double. Silico stores `i64` nanometres and nanodegrees and refuses digits past them (m2.1-document-format.md); an expression's `f64` result needs a rounding rule to reach that, which FreeCAD never needed. FreeCAD's integer properties round half away from zero (N3). NaN and infinity, which FreeCAD stores (N8, N9, N10), have no representation in Silico.
6. **The gate after evaluation.** FreeCAD skips a field's bounds when an expression sets it (N4). Silico's gate (M2.2) checks each field's range from the document as written; with expressions the values exist only after evaluation, so the same checks would run again on evaluated values, naming the expression and the parameters it read.
7. **Reference scope.** FreeCAD lets an expression read any property of any object, by name or label, which makes the object graph the dependency graph and gives false cycles (R5) that main is fixing by property (section 4). ARCHITECTURE.md's parameters at the top of the document, read by expressions in feature and sketch fields, form a two-level graph with no feature-to-feature edges; whether a field may read another feature's field, or a sketch dimension (`Sketch.Constraints.width`, as FreeCAD allows), is the question that decides whether cycles can exist beyond the parameters themselves.
8. **Names, not labels.** FreeCAD's label references are rewritten on relabel (R4) and its name references never change; a deleted reference fails loudly at recompute, keeping the stale value (R3). Silico's references by name fail as `reference_broken` and are never re-pointed; a parameter renamed or removed is the same question, and FreeCAD's answers (rewrite the readers on rename; keep the reader and fail on removal) are one model.
9. **Storage.** FreeCAD keeps both the value and the expression, re-prints the expression from its tree (losing digits, S1; once changing the value, S3; rewriting `,` to `;`, P7), and trusts the saved value on load. Silico's `fmt` writes one canonical spelling and its fingerprints and stored sketch coordinates already treat a recomputed value that differs from the file as drift (M2.6, M3.4). Whether an expression is kept as the user's text or a canonical print of it, and whether the evaluated value is stored beside it, are the format questions; FreeCAD's printer bugs (section 3: `0d6f777099`, `eb32b3d831`, `0574ac37ed`, `38ec63cba1`, and S3) argue that a canonical printer, if there is one, is tested by re-parsing every print to the same tree.
10. **Sketch dimensions.** FreeCAD binds a dimension by name or index, refuses binding a reference dimension, drops a binding silently when a dimension becomes a reference (K3), accepts `setDatum` on a bound dimension and undoes it at the next recompute (K2), ignores a bound value's unit (K1), and lets a drag move only what the bound dimension leaves free (K4). Silico's sketch constraints have IDs and its drags (M5.3) solve with every driving constraint, so K4 comes for free; K1, K2, and K3 are each a refusal Silico could make instead, as its edits are refused when they'd leave a sketch worse (SD7).
11. **Determinism.** Silico's `libm` crate makes every function in section 1.6 bit-identical across platforms (ARCHITECTURE.md), which FreeCAD's aren't (section 6). For the oracle, values from `sin`, `pow`, and the like would then be compared to FreeCAD within a tolerance, and those from `+ − × ÷`, `sqrt`, `floor`, `round` exactly. FreeCAD's exact-integer path (N7) and its integer-cast bug (N6) are behaviours not to copy.
12. **One parameter store.** FreeCAD has three (VarSet, spreadsheet, any property); ARCHITECTURE.md plans one, the document's header. VarSet's typed properties are its nearest model, and the spreadsheet's alias rules (section 1.3) the nearest name rules.
13. **Edits.** FreeCAD sets a binding through `setExpression(path, text)` on any property path, refusing cycles at once. Silico's commands (`set_field`, `sketch_add`, the transactions of M4.2 and the undo of M5.2) would carry an expression where a number goes today; the refusals FreeCAD makes at set time (a parse error, a cycle, a reference not found, a reference dimension) would be the gate's, and those it makes at recompute (a unit mismatch, a division by zero, a value out of range) the rebuild's.

## 8. The oracle (M7.7)

How `silico-oracle` compares Silico's expressions with FreeCAD 1.1.3's, and what it found. It runs in every gate (`crates/silico-oracle/tests/expression_oracle.rs`, `parametric_oracle.rs`) and in `pixi run oracle`.

**Rows** (`tests/oracle/expressions/cases.json`): each an expression as typed, the parameters it reads, the field it goes into if any, and Silico's answer by hand. Silico evaluates it through the gate; FreeCAD evaluates it with `evalExpression` on a `VarSet` that holds the parameters, or, for a row with a field, in a property of the field's kind after a recompute. An answer is a double's bits and its unit, or a refusal: Silico's whole message, and words FreeCAD's holds. The two are compared by M7.0's one rule (section 10). A row where they don't agree has to give FreeCAD's answer, M7.0's section that chose Silico's, and why; without all three it isn't read, and a FreeCAD that answers anything else fails.

| | Rows |
|---|---|
| Agree | 222 |
| Refused by both | 41 |
| Differ, by a choice of M7.0's (the table below) | 161 |
| **All** | **424** |

FreeCAD is asked the row's text in its own words too (`expressions/translate.rs`: a bare literal given its unit, `^` parenthesised, `ln` as `log`, a unit after a parenthesis multiplied, a foot in millimetres, `;` between arguments). Where Silico gives a value, they have to give it: 254 of the 268 rows with a value do. In the other 14 the harness has none that do: a field rounded to its nanometre, nanodegree, or billionth, a whole number written out past 32 bits or one FreeCAD's exact arithmetic or cast changes, a negative zero, a unit's exponent past 7, a `hypot` whose squares overflow, and a parameter named `W`; each says so. Where both refuse the row as typed, FreeCAD has to refuse its words as well, or the row gives their value and counts as a difference: 4 do (`ln(0)` and `ln(-3)`, −∞ and NaN from `log`; `sin (30)`; `hypot(3mm, 4, 5)`).

**Every chosen difference,** with one row's two answers and how many rows it covers. The rest are in the file, each with both answers.

| M7.0 | Silico | Row | Silico's answer | FreeCAD's | Rows |
|---|---|---|---|---|---|
| 2.1 | A number may end in its point; FreeCAD's needs a digit after it | `5. mm` | 5 mm | refused | 1 |
| 2.1 | A number of up to 17 significant digits is read exactly, trailing zeros aside, and a longer one refused; FreeCAD reads one of 40 characters or more as 0 | `1.00000000000000000000000000000000000000` | 1 | 0 | 2 |
| 2.1 | A number's plain decimal is at most 32 characters | `hypot(1e200, 1e200)` | refused | ∞ | 1 |
| 2.1 | A space never changes a meaning; FreeCAD takes none between a function and its parenthesis | `sin (30 deg)` | 0.49999999999999994 | refused | 1 |
| 2.1 | Arguments are separated by commas alone; FreeCAD's by `;` or `, ` | `max(1;2)` | refused | 2 | 4 |
| 2.1 | No `%`: FreeCAD's is Python's, which takes the divisor's sign and ignores its unit | `-7 % 3` | refused | 2 | 3 |
| 2.1 | No comparison and no conditional | `1 < 2 ? 3 : 4` | refused | 3 | 13 |
| 2.1 | Characters are ASCII, and a space U+0020 alone; FreeCAD reads U+2212 as a minus, and a tab as a space | `5 − 3` | refused | 2 | 2 |
| 2.1 | Feet and inches are words, not marks | `1' 3"` | refused | 380.99999999999994 mm | 1 |
| 2.2 | `^` binds above a minus; FreeCAD's minus binds above `^` | `-2^2` | -4 | 4 | 3 |
| 2.2 | `^` groups right to left; FreeCAD's left to right | `2^3^2` | 512 | 64 | 2 |
| 2.2 | A comma always separates arguments; FreeCAD reads `1,2` as 1.2 | `max(1,2)` | 2 | 1.2 | 1 |
| 2.2 | `^` after a unit reads two ways, so it's refused; FreeCAD raises the unit alone | `5mm^2` | refused | 5 mm^2 | 3 |
| 2.2 | A unit after a closing parenthesis multiplies by one of it; FreeCAD's grammar has none there | `(3/8) in` | 9.524999999999999 mm | refused | 7 |
| 2.2 | A unit follows a number or a closing parenthesis alone; FreeCAD's stands alone, follows a constant, or is an expression of units | `2/mm` | refused | 2 mm^-1 | 4 |
| 2.2 | `+` is an operator between two values, never a sign | `+1` | refused | 1 | 6 |
| 2.3 | A bare literal beside a length or an angle takes its unit (decision 1); FreeCAD refuses to add, subtract, or compare them | `width - 8` | 32 mm | refused | 11 |
| 2.3 | A result must have its field's unit; FreeCAD gives a number the property's, and a property the result's | `40`, into a length | refused | 40 mm | 6 |
| 2.3 | The units are `mm`, `cm`, `m`, `in`, `ft`, `deg`, and `rad` | `100 km/h` | refused | 27777.777777777777 mm s^-1 | 5 |
| 2.3 | A foot is 304.8 mm; FreeCAD's is `12 * 25.4` in doubles, a last bit less | `1 ft` | 304.8 mm | 304.79999999999995 mm | 3 |
| 2.3 | Every number is a double; FreeCAD casts a whole number of 2³¹ to 2⁶³ to a 32-bit integer, undefined in C++ (N6) | `3000000000 mm` | 3000000000 mm | 2147483647 mm (macOS ARM) / -2147483648 mm (Linux x86-64) | 3 |
| 2.3 | Every number is a double; FreeCAD's whole numbers are exact (N7) | `2^64 + 1 - 2^64` | 0 | 1 | 1 |
| 2.3 | Every number is a double; FreeCAD reads a whole number of 2⁶³ or more as −1 in a function or beside a unit, and its evaluator refuses it | `2^64 * 1 mm` | 18446744073709551616 mm | refused | 2 |
| 2.3 | Every number is a double, 0 a negative one too; FreeCAD's whole numbers have no negative 0 | `atan2(-(1 - 1), -1)` | -180 deg | 180 deg | 1 |
| 2.3 | A unit's exponents are 32-bit; FreeCAD's hold −8 to 7 | `(1 mm) ^ 8` | 1 mm^8 | refused | 2 |
| 2.3 | A quantity with a unit is raised to a whole number alone, and `sqrt` halves its unit; FreeCAD takes a power its exponents divide by, and raises the unit to the whole part of a quotient of two lengths | `(8 * (1 mm) ^ 3) ^ (1 / 3)` | refused | 2 mm | 2 |
| 2.4 | `sin`, `cos`, and `tan` take an angle with its unit; FreeCAD reads a bare number as degrees | `sin(30)` | refused | 0.49999999999999994 | 4 |
| 2.4 | The natural log is `ln`; FreeCAD's is `log` | `ln(3)` | 1.0986122886681098 | refused | 2 |
| 2.4 | 19 functions: no `trunc`, `sinh`, `cosh`, `tanh`, `cbrt`, `cath`, `sum`, `average`, `stddev`, or `count` | `trunc(3.6)` | refused | 3 | 22 |
| 2.4 | `hypot` takes two arguments, FreeCAD's two or three; `min` and `max` two or more, FreeCAD's one or more | `hypot(3, 4, 5)` | refused | 7.0710678118654755 | 6 |
| 2.4 | A value outside a function's domain is refused; FreeCAD gives NaN, −∞ for `log(0)`, or 0 for `atan2(0; 0)` | `sqrt(-1)` | refused | nan | 6 |
| 2.4 | A negative number has no fractional power; FreeCAD gives a Python `complex`, which no property takes | `(-8)^(1/3)` | refused | a Python `complex` | 1 |
| 2.4 | A result that isn't finite is refused where it's made; FreeCAD carries an infinity, or an exact whole number past every double | `1mm/0` | refused | ∞ mm | 3 |
| 2.4 | `hypot` overflows only where its result does; FreeCAD squares both sides first | `hypot(1e31^6, 1e31^6)` | 1.4142135623730947e+186 | ∞ | 1 |
| 2.5 | `log` is reserved, and names `ln` and `log10` | `log(3)` | refused | 1.0986122886681098 | 2 |
| 2.5 | `mod`, `not`, `and`, and `or` are reserved, and no functions yet | `mod(-7, 3)` | refused | -1 | 12 |
| 2.5 | `true` and `false` are reserved, and no constants yet | `true` | refused | true | 2 |
| 2.5 | `pi` is the only constant, and `e` is reserved, so it names no parameter; FreeCAD takes a property `e`, and reads the constant | `e * 2` | refused | 5.43656365691809 | 2 |
| 2.5 | Only the seven units, the functions, and the kept words are reserved, so `W` is a name; FreeCAD's is the watt | `W * 2` | 10 mm | refused | 1 |
| 2.5 | Words are lower case; FreeCAD reads `M` as an arc minute | `60 M` | refused | 1 deg | 1 |
| 2.7 | A count that isn't whole is refused; FreeCAD rounds it | `2.5`, into a count | refused | 3 | 2 |
| 2.7 | A field's value is rounded once, to whole nanometres, nanodegrees, or billionths; FreeCAD holds the double | `1 in / 3`, into a length | 8.466667 mm | 8.466666666666667 mm | 3 |
| 4.3 | A field's own range is checked on the evaluated value; FreeCAD skips a bound property's | `-5 mm`, into a box's length | refused | -5 mm | 1 |

**Parametric documents** (`tests/oracle/expressions.silico`, `expressions-tapered.silico`, `expressions-turned.silico`): 20 cases whose parameters, feature fields, and sketch dimensions are expressions, each rebuilt by Silico and built by FreeCAD's PartDesign. FreeCAD's `VarSet` holds the parameters, each expression is bound in FreeCAD's words to the property or the named constraint that holds its field, and each bound property is first set to another number and refused if FreeCAD has no expression on it at the end, so only FreeCAD's own engine can bring it to its value. Each expression, driven to another value alone, moves its property and FreeCAD's solid. The solids are compared with each other and with values worked by hand, and every parameter and bound property with what Silico works the same expression out to, before Silico rounds it. A sketch with a driven dimension is solved by FreeCAD, and has to be fully defined. A field the harness can't bind is an error: a construction plane's distance and angle (its case's attachment is written by hand), and a whole number that FreeCAD casts.

**Generated expressions** (`adversarial_expressions.rs`): 1,800 texts in every gate, over 1,600 of them with a value to compare: nested, of functions, and of operators with no parentheses, every pair of operators around an operand with a minus on it and without, each worked out by Silico and, in FreeCAD's words, by FreeCAD, and one value in both. The harness's reader is its own, of M7.0's grammar, and reads 60,000 random texts as the core does.

The parametric bracket's four variants (M7.0, section 10) aren't among them yet: M7.6 has recorded their document, and they're still to join `parametric::MODELS`.

**Section 5's tests that aren't rows,** and what stands for each:

| Test | Why |
|---|---|
| `Expression.cpp`'s `tokenize*` | One program's tokens, not an answer: M7.1's tests (`silico-core/src/expr/tests.rs`) |
| `Expression.cpp`'s `toString`, `test_simplify_*` | FreeCAD's printer, whose losses are rows (S1 to S3), and its simplifier, which Silico hasn't: M7.1's printer is tested by reading back what it writes |
| `functionPARSEQUANT`, `executeCrossPropertyReference` | Strings, which the language hasn't |
| `test_range`, `test_range_invalid`, and the ranges of `test_min`, `test_max`, `test_sum`, `test_average`, `test_stddev`, `test_count` | Cells, which Silico hasn't; the functions over a list are rows |
| `Unit.cpp`'s `zero_root`, `one_root`, `type_string`, `string_*`, `representation_*`; `Quantity.cpp`'s `TestString` | A root by 0 or 1, which no expression asks for, and the names FreeCAD shows its units by |
| `Unit.cpp`'s `TestNotEqual`, `multiply_One_is_One`, `div_by_One_does_nothing`, `one_still_one_after_pow`; `Quantity.cpp`'s `TestNotEqual`, `TestNoDim`, `TestValid`, `TestCopy` | The C++ types themselves: units compared, 1's unit, a quantity copied or marked invalid; what they do to a value, the rows with a unit hold |
| `VarSet.cpp` | Every row with a parameter, and every parametric case, adds one to a `VarSet` and reads it |
| `testRelationalOperators`, `testImplicitRelOpChains`, `testParensAroundCondition`, `testIssue3363`, and the rest of `testTernaryOperator` and `testExplicitRelOpChaining` | Comparisons and conditionals, which the language hasn't: 13 rows hold one of each kind |
| `testAlias`, `testRenameAlias*`, `testIssue4649`, and what removing a property does to its readers (`testRemovePropertyExpression`) | Edits, not values: the parameter commands' (M7.5) and `undo`'s. What a reader gives once its parameter is gone is a row |
| `testIssue3245*` | Constraints by index: Silico's have IDs (M7.4) |
| `testReverseAngleConstraintToSupplementaryExpression*` | Silico flips no angle |
| `testTrigonometric`, `Quantity.cpp`'s `TestParse`, `psi_*`, `voltage_*`, `TestTwoLengthsPad*Expression` | The second grammar, units Silico hasn't, and FCStd files |
