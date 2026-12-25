"""The accounting of uses made wrong in turn, and the STEP import tests that then fail."""
import re, subprocess, sys
K = "crates/silico-kernel/"
C, U, L, R = K + "cpp/step_read.h", K + "src/bin/step/uses.rs", K + "src/bin/step/places.rs", K + "src/bin/step/read.rs"
Q = K + "src/bin/step/rules.rs"
EVIL = {
    # Each kind of use let by in silence by the shim: with no account, and said to be shown.
    "a misspelt item has no account": [(C, "      for (const auto &map : maps) {\n        link_unheld(", "      for (const auto &map : maps) {\n        if (false) link_unheld(")],
    "a misspelt use has no account": [(C, "      link_unfollowed(at(one), at(parts[0]), at(parts[1]), Fate::Passed);\n", "")],
    "a misspelt use is shown": [(C, "at(parts[1]), Fate::Passed);", "at(parts[1]), Fate::Shown);")],
    "a misspelt tie has no account": [(C, "      uses_.push_back({at(one), Fate::Passed, of_part(at(shapes[0])), of_part(at(shapes[1]))});\n", "")],
    "a misspelt tie is shown": [(C, "{at(one), Fate::Passed, of_part(at(shapes[0]))", "{at(one), Fate::Shown, of_part(at(shapes[0]))")],
    "a use of no two parts has no account": [(C, "      uses_.push_back({at(use), Fate::Left});\n", "")],
    "a use of another kind is shown": [(C, "says_more(use) ? Fate::Shown : Fate::Passed", "Fate::Shown")],
    "no use says more": [(C, "says_more(use) ? Fate::Shown : Fate::Passed", "Fate::Passed")],
    "an item's use has no account": [(C, "        uses_.push_back({at(use), Fate::By, item});\n", "")],
    "a lost use's place has no account": [(C, "          uses_.push_back({one.by, Fate::Passed, in, used});\n", "")],
    "ties have no account": [(C, "    uses_.push_back(one);\n    if (tied_by_", "    if (tied_by_.empty()) return;\n    uses_.push_back(one);\n    if (tied_by_")],
    "a tie OCCT goes by passed by": [(C, "      tied_by_.insert(tied.tie);\n", "")],
    "a tie nothing goes by is shown": [(C, "    } else if (!is_use) {", "    } else {")],
    "a drawing's tie is a use": [(C, "    } else if (!is_use) {", "    } else if (false) {")],
    "a map nothing goes by has no account": [(C, "        if (gone_by.count(i) == 0) {", "        if (false) {")],
    "a camera's map is a use": [(C, "shown || (!map.IsNull() && map->IsKind(STANDARD_TYPE(StepVisual_CameraUsage)))", "shown")],
    "a text is a use": [(C, "by.is_shown() || is_a_drawings(item) ||", "by.is_shown() ||")],
    "an item in its place is a use": [(C, "(!by.lost && is_in_its_place(item))", "false")],
    "any item by its map's origin is in its place": [(C, "part != 0 && parts_.used.count(part) == 0 && !item", "!item")],
    "any style's item is in its place": [(C, "           item->MappingTarget() == map->MappingOrigin() &&", "           true &&")],
    "a drawing hides a misspelt shape": [(C, "return drawing && !shape && !lost;", "return drawing && !shape;")],
    "any other representation is a drawing": [(C, "holder->IsKind(STANDARD_TYPE(StepVisual_Template))", "holder->IsKind(STANDARD_TYPE(StepRepr_Representation))")],
    "any other representation is nothing": [(C, "holder->IsKind(STANDARD_TYPE(StepRepr_Representation)) ||\n               ", "")],
    "a presentation is no drawing": [(C, "holder->IsKind(STANDARD_TYPE(StepVisual_PresentationRepresentation)) ||\n               ", "")],
    "a drawing's model is no drawing": [(C, "holder->IsKind(STANDARD_TYPE(StepVisual_DraughtingModel)) ||\n               ", "")],
    "no unknown holder loses": [(C, "!named_by(holder, STANDARD_TYPE(StepRepr_RepresentationContext)).empty()", "false")],
    "any unknown holder loses": [(C, "!named_by(holder, STANDARD_TYPE(StepRepr_RepresentationContext)).empty()", "is_unknown(holder)")],
    "a tab is a space to OCCT": [(U, "!matches!(byte, b' ' | b'\\r' | b'\\n' | b'\"')", "!byte.is_ascii_whitespace()")],
    "a statement the file ends in is right": [(U, "    if one.misread.is_some() {\n        each(&one);\n    }\n}\n", "}\n")],
    "OCCT may read other statements": [(R, "stated.unlike(&reading.statements().map_err(thrown)?)", "stated.unlike(&stated.statements)")],
    "its own frame may be another's": [(C, "!is_only_of_others(from, its, is_a_map) && !is_only_of_others(to, other, is_a_map)", "!is_only_of_others(to, other, is_a_map)")],
    "the other's frame may be another's": [(C, "!is_only_of_others(from, its, is_a_map) && !is_only_of_others(to, other, is_a_map)", "!is_only_of_others(from, its, is_a_map)")],
    "a map's frame may be of no other": [(C, "    return of_a_map && !rep.IsNull()", "    return false && !rep.IsNull()")],
    "a tie's frame may be of any other of its length": [(C, "    return of_a_map && !rep.IsNull()", "    return !rep.IsNull()")],
    "a map's frame may be in another length": [(C, "others.count(units_in(rep->ContextOfItems()).length) < others.size()", "false")],
    "what an unknown holder lists is nothing": [(C, "          found->second.insert(\n              units_in(Handle(StepRepr_RepresentationContext)::DownCast(context)).length);", "          (void)context;")],
    "a frame no shape lists is another's": [(C, "    const std::set<double> &others = lengths_of(item);", "    std::set<double> others = lengths_of(item);\n    others.insert(-1.);")],
    "a closed shell is no solid": [(U, "[\"_CURVE\", \"_SURFACE\"]", "[\"_CURVE\", \"_SURFACE\", \"_SHELL\"]")],
    "a part's shape may be of any kind": [(U, "    all.items.extend(defined.difference(&shapes));\n", "")],
    "a shape is only what ends as one": [(U, "|| kind.contains(\"SHAPE_REPRESENTATION_WITH_\")", "|| *kind == \"SHAPE_REPRESENTATION_WITH_PARAMETERS\"")],
    "an item shaped by nothing let by": [(C, "by.lost || !by.shape || mapped(item->MappingSource()).IsNull()", "by.lost || !by.shape")],
    "an item two hold let by": [(C, "by.lost || !by.shape || mapped(", "!by.shape || mapped(")],
    # What isn't written as its kind is, and a shape that's something else's.
    "the misread is what it was taken for": [(R, "misread.contains(&entity) && stated.uses.contains(&number)", "false")],
    "the misread needn't be stated": [(R, "misread.contains(&entity) && stated.uses.contains(&number)", "misread.contains(&entity)")],
    "any note misreads": [(R, "if rules::note_fault(&reading.note(noted).map_err(thrown)?).is_some() {", "if rules::note_fault(&reading.note(noted).map_err(thrown)?).is_some() || true {")],
    "a drawing's use is misread": [(C, "      if (!held_by(model()->Value(one)).is_shown()) {", "      if (true) {")],
    "only links' uses are misread": [(C, "      all.insert(one.entity);\n", "")],
    "an untold use let by": [(Q, "StepWay::Untold => true,", "StepWay::Untold => false,")],
    "an untold use only by a solid": [(Q, "StepWay::Untold => true,", "StepWay::Untold => self.over.contains(&link.held),")],
    "untold wherever it says so": [(C, "if (property.IsNull() || !property->Definition().ProductDefinition().IsNull()) {", "if (property.IsNull()) {")],
    "untold by the first shape alone": [(C, "for (const auto &rep : {tie->Rep1(), tie->Rep2()}) {\n          if (followed", "for (const auto &rep : {tie->Rep1()}) {\n          if (followed")],
    "untold by the second shape alone": [(C, "for (const auto &rep : {tie->Rep1(), tie->Rep2()}) {\n          if (followed", "for (const auto &rep : {tie->Rep2()}) {\n          if (followed")],
    "untold of any use": [(C, "if (followed && is_defined_otherwise(rep)) {", "if (is_defined_otherwise(rep)) {")],
    # Round 8's.
    "a place in another's shape is the assembly's": [(C, "        if (!may_be_in(in, ", "        if (false && !may_be_in(in, ")],
    "only a moved place is another's": [(C, "        if (!may_be_in(in, ", "        if (is_moved && !may_be_in(in, ")],
    "another's place has no account": [(C, "          if (is_moved) {\n            uses_.push_back({at(tie), Fate::Passed, in, used});\n          }\n", "")],
    "an aspect's shape is another's": [(C, "          all.with.emplace(rep, its);\n", "")],
    "the first end is the assembly's": [(C, "may_be_in(in, backward > forward ? tie->Rep1() : tie->Rep2())", "may_be_in(in, tie->Rep1())")],
    "the second end is the assembly's": [(C, "may_be_in(in, backward > forward ? tie->Rep1() : tie->Rep2())", "may_be_in(in, tie->Rep2())")],
    "a use among an unknown's kinds let by": [(C, " ||\n               is_called_a_use(one)) {", ") {")],
    "a use among an unknown's kinds is shown": [(C, "held_by(one).is_shown() ? Fate::Shown : Fate::Left", "Fate::Shown")],
    "a use among an unknown's kinds is left": [(C, "held_by(one).is_shown() ? Fate::Shown : Fate::Left", "Fate::Left")],
    "only the first of an unknown's kinds": [(C, "!kind.IsNull();\n         kind = kind->Next()) {\n      if (std::find(std::begin(called)", "!kind.IsNull();\n         kind.Nullify()) {\n      if (std::find(std::begin(called)")],
    "a drawing's tie as a shape's is a use": [(C, "(is_plain_tie(tie) && (of_shapes || !is_whole))", "is_plain_tie(tie)")],
    "a tie cut short is shown": [(C, "(is_plain_tie(tie) && (of_shapes || !is_whole))", "(is_plain_tie(tie) && of_shapes)")],
    "what nothing holds is in its place": [(C, " &&\n           shared_by(item, STANDARD_TYPE(StepVisual_StyledItem));", ";")],
    "a map only an unknown goes by is gone by by nothing": [(C, "        all.insert(at(map));\n", "")],
    "only a statement's own number is past": [(U, "one.misread = one.misread.or(digits.map(Misread::Number));", "one.misread = one.misread.or(digits.map(Misread::Number).filter(|_| depth == 0));")],
    "a statement of 0 let by": [(U, "if one.number != 0 || one.misread.is_some() {", "if one.number != 0 {")],
    # Round 10's.
    "a scope let by": [(U, "one.misread = one.misread.or(Some(Misread::Scope));", "")],
    "a scope's first statement hides it": [(U, "                        misread: one.misread,\n", "")],
    "no item is a solid": [(R, "    left.extend(stated.items.difference(&solids));\n", "    drop(solids);\n")],
    "a solid that came is left out": [(R, "left.extend(stated.items.difference(&solids));", "drop(solids);\n    left.extend(&stated.items);")],
    "any item is a solid": [(U, "listed.contains(&one.number) && !one.is_no_solid()", "listed.contains(&one.number)")],
    "what no shape lists is a solid": [(U, "listed.contains(&one.number) && !one.is_no_solid()", "!one.is_no_solid()")],
    "two lengths are clear": [(C, "all.length_is_clear = ++lengths == 1 && is_of_metres;", "++lengths; all.length_is_clear = is_of_metres;")],
    "a length of anything is clear": [(C, "all.length_is_clear = ++lengths == 1 && is_of_metres;", "all.length_is_clear = ++lengths == 1 || !is_of_metres;")],
    "two angles are clear": [(C, "all.angle_is_clear = ++angles == 1 && is_of_radians;", "++angles; all.angle_is_clear = is_of_radians;")],
    "an angle of anything is clear": [(C, "all.angle_is_clear = ++angles == 1 && is_of_radians;", "all.angle_is_clear = ++angles == 1 || !is_of_radians;")],
    "a unit's kind is enough": [(C, "si->IsKind(kind) && si->Name() == name", "si->IsKind(kind)")],
    "a unit's name is enough": [(C, "si->IsKind(kind) && si->Name() == name", "si->Name() == name")],
    "an unclear length let by": [(Q, "if !one.length_is_clear {", "if false {")],
    "an unclear angle let by": [(Q, "(one.angle_is_clear && within(one.angle, STEP_ANGLE_UNITS))", "within(one.angle, STEP_ANGLE_UNITS)")],
    "a solid of no entity let by": [(L, "if there.keys().any(|came| !known.contains(came)) {", "if false && there.keys().any(|came| !known.contains(came)) {")],
    # Round 9's.
    "no part's shape is never the assembly's": [(C, " ||\n                      (!is_of_one && !parts_.has_a_shape(part));", ";")],
    "no part's shape is any assembly's": [(C, "(!is_of_one && !parts_.has_a_shape(part))", "!is_of_one")],
    "another's shape is an assembly's with none": [(C, "(!is_of_one && !parts_.has_a_shape(part))", "!parts_.has_a_shape(part)")],
    "a shape tied to an assembly's is not in it": [(C, "[&](const Tied &tied) { return is_of_it(tied.shape); })", "[&](const Tied &tied) { is_of_it(tied.shape); return false; })")],
    "only three kinds at once move": [(C, "one->IsKind(STANDARD_TYPE(StepRepr_RepresentationRelationshipWithTransformation));", "one->IsKind(STANDARD_TYPE(StepRepr_RepresentationRelationshipWithTransformation)) && one->DynamicType() != STANDARD_TYPE(StepRepr_RepresentationRelationshipWithTransformation);")],
    "a transformation nothing goes by has no account": [(C, "      uses_.push_back({at(move), Fate::Left});\n", "")],
    "a transformation nothing goes by is shown": [(C, "{at(move), Fate::Left}", "{at(move), Fate::Shown}")],
    "a transformation what's unknown goes by is lost": [(C, "    for (; from != to; ++from) {", "    for (; false && from != to; ++from) {")],
    "a lost shape's item is in its place": [(C, "(!by.lost && is_in_its_place(item))", "is_in_its_place(item)")],
    # Round 12's.
    "what isn't a shape is left out": [(C, "bare ? Fate::Bare : Fate::Left", "Fate::Left")],
    "what isn't a shape is bare": [(C, "bare ? Fate::Bare : Fate::Left", "Fate::Bare")],
    "what isn't a shape is shown": [(C, "bare ? Fate::Bare : Fate::Left", "Fate::Shown")],
    "a mapped item's frames turn": [(C, "const bool is_turned = !is_a_map &&", "const bool is_turned =")],
    "a text OCCT goes on past let by": [(U, "None => return (after, !ends_for_occt(after)),", "None => return (after, false),")],
    "a text OCCT stops short in let by": [(U, "if is_apostrophe && ends_for_occt(after) {", "if false && is_apostrophe && ends_for_occt(after) {")],
    "a letter's apostrophe ends a text": [(U, "Some(page) => next(page).map_or((page, false), |(at, byte)| (at, *byte == b'\\'')),", "Some(page) => (page, false),")],
    "a letter's apostrophe let by": [(U, "|(at, byte)| (at, *byte == b'\\'')", "|(at, _)| (at, false)")],
    "a control character is of a text": [(U, "find(|(_, byte)| !byte.is_ascii_control())", "find(|_| true)")],
    "a comment OCCT goes on past let by": [(U, "return (past, star + 1 != past)", "return (past, false)")],
    "a comment ends as OCCT has it": [(U, "            _ if byte.is_ascii_control() => {}\n", "")],
    "what OCCT misreads let by": [(R, "stated.misread.clone()", "stated.misread.clone().filter(|_| false)")],
    "short names let by": [(R, "if ffi::is_short_name(kind).map_err(thrown)? {", "if false && ffi::is_short_name(kind).map_err(thrown)? {")],
    "only a shape's items are held to": [(U, "if one.lists_items() {", "if one.is_a_shape() {")],
    "a drawing's items are held to": [(U, " && !kind.ends_with(\"PRESENTATION_REPRESENTATION\")", "")],
    "several items together are none": [(U, "\n                || *kind == \"COMPOUND_REPRESENTATION_ITEM\"", "")],
    "what lists several together is a solid": [(U, "    \"COMPOUND_REPRESENTATION_ITEM\",\n", ""), (U, "const NO_SOLIDS: [&str; 42]", "const NO_SOLIDS: [&str; 41]")],
    # The scan, and what's made of it.
    "the scan finds nothing amiss": [(R, "uses::account(&stated.uses, &accounted)", "uses::account(&accounted.keys().copied().collect(), &accounted)")],
    "only what's stated is held": [(U, "        Some((&entity, _)) => Err(entity),\n", "        Some(_) => Ok((uses, left)),\n")],
    "a stated use may have no account": [(U, "accounted.get(&entity).ok_or(entity)?", "accounted.get(&entity).unwrap_or(&Fate::Bare)")],
    # What the walk says.
    "a use under one left out is bare": [(L, "(Stand::Nowhere, _) => Fate::Under,", "(Stand::Nowhere, _) => Fate::Bare,")],
    "a use left out is placed": [(L, "_ => Fate::Left,\n                };", "_ => Fate::Placed,\n                };")],
    "what's bare has no account": [(L, "        uses.say(link.used, Fate::Bare);\n", "")],
    "a passed tie is bare": [(L, "StepFate::Passed if over || ends.contains(&0) => Some(Fate::Left),", "")],
    "a passed tie to nothing is bare": [(L, " if over || ends.contains(&0) =>", " if over =>")],
    "a solid left out isn't named": [(R, "for entity in left.into_iter().chain(reading.unread().map_err(thrown)?) {", "drop(left);\n    for entity in reading.unread().map_err(thrown)? {")],
    "what's unread isn't named": [(R, "left.into_iter().chain(reading.unread().map_err(thrown)?)", "left")],
    "a use left out isn't named": [(R, "let (uses, mut left_out) = account(&stated, reading.as_mut(), &stands)?;", "let (uses, _) = account(&stated, reading.as_mut(), &stands)?;\n    let mut left_out = BTreeSet::new();")],
}
part, parts = (int(n) for n in sys.argv[1].split("/"))
only = list(EVIL)[part - 1::parts]
for name, edits in EVIL.items():
    if only and name not in only:
        continue
    kept = {path: open(path).read() for path, _, _ in edits}
    bad = dict(kept)
    for path, old, new in edits:
        if kept[path].count(old) != 1:
            print(f"{name}: {kept[path].count(old)} of what it changes", flush=True)
        bad[path] = bad[path].replace(old, new)
    for path, text in bad.items():
        open(path, "w").write(text)
    try:
        out = subprocess.run(["pixi", "run", "--", "cargo", "nextest", "run", "-p", "silico-kernel", "--no-fail-fast", "-E", "test(/step_import|step_read|read::/)"], capture_output=True, text=True)
        text = out.stdout + out.stderr
        failed = sorted(set(re.findall(r"(?:FAIL|TIMEOUT) .*? (\S+)$", text, re.M)))
        errors = re.findall(r"^.*error.*: .*$", text, re.M)[:3] if "Summary" not in text else []
        print(f"{name}: {'KILLED' if failed else 'MISSED'} {len(failed)} {[f.split('::')[-1] for f in failed][:5]} {errors}", flush=True)
    finally:
        for path, text in kept.items():
            open(path, "w").write(text)
