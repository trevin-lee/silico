// A STEP file read to its solids by OCCT's plain reader (docs/ports/step-import.md, *The
// worker*): used by the STEP worker (step_read.cpp) and by the stress test
// (tests/determinism/stress.cpp), so both read by one recipe. It gives facts; what a file is
// refused for is decided from them by the worker (src/bin/step/rules.rs and places.rs).
//
// The file is bytes, never a path, and the plain STEPControl_Reader opens nothing else. Every
// parameter is set here: none comes from an environment variable or a resource file. OCCT's
// signal handler is never installed, so OCCT's own `OCC_CATCH_SIGNALS` blocks turn no fault
// into an exception it swallows: a fault ends the process.
#pragma once

#include "silico-kernel/cpp/quiet.h"

#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <DESTEP_Parameters.hxx>
#include <DE_ShapeFixParameters.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <Interface_Check.hxx>
#include <Interface_EntityIterator.hxx>
#include <Interface_Graph.hxx>
#include <Interface_ReaderLib.hxx>
#include <Interface_UndefinedContent.hxx>
#include <STEPConstruct_UnitContext.hxx>
#include <STEPControl_Reader.hxx>
#include <ShapeFix.hxx>
#include <ShapeProcess.hxx>
#include <Standard_Failure.hxx>
#include <StepAP214.hxx>
#include <StepAP214_Protocol.hxx>
#include <StepBasic_ConversionBasedUnit.hxx>
#include <StepBasic_ConversionBasedUnitAndLengthUnit.hxx>
#include <StepBasic_ConversionBasedUnitAndPlaneAngleUnit.hxx>
#include <StepBasic_DocumentFile.hxx>
#include <StepBasic_MeasureWithUnit.hxx>
#include <StepBasic_NamedUnit.hxx>
#include <StepBasic_Product.hxx>
#include <StepBasic_ProductDefinition.hxx>
#include <StepBasic_ProductDefinitionFormation.hxx>
#include <StepBasic_ProductDefinitionRelationship.hxx>
#include <StepBasic_SiUnit.hxx>
#include <StepBasic_SiUnitAndLengthUnit.hxx>
#include <StepBasic_SiUnitAndPlaneAngleUnit.hxx>
#include <StepBasic_Unit.hxx>
#include <StepData_Factors.hxx>
#include <StepData_ReadWriteModule.hxx>
#include <StepData_StepModel.hxx>
#include <StepData_UndefinedEntity.hxx>
#include <StepGeom_Axis2Placement3d.hxx>
#include <StepGeom_CartesianPoint.hxx>
#include <StepGeom_CartesianTransformationOperator3d.hxx>
#include <StepGeom_Circle.hxx>
#include <StepGeom_ConicalSurface.hxx>
#include <StepGeom_Curve.hxx>
#include <StepGeom_Direction.hxx>
#include <StepGeom_Ellipse.hxx>
#include <StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx.hxx>
#include <StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext.hxx>
#include <StepGeom_RectangularTrimmedSurface.hxx>
#include <StepGeom_Surface.hxx>
#include <StepGeom_TrimmedCurve.hxx>
#include <StepRepr_CharacterizedDefinition.hxx>
#include <StepRepr_DefinitionalRepresentation.hxx>
#include <StepRepr_GlobalUnitAssignedContext.hxx>
#include <StepRepr_ItemDefinedTransformation.hxx>
#include <StepRepr_MakeFromUsageOption.hxx>
#include <StepRepr_MappedItem.hxx>
#include <StepRepr_NextAssemblyUsageOccurrence.hxx>
#include <StepRepr_PropertyDefinition.hxx>
#include <StepRepr_Representation.hxx>
#include <StepRepr_RepresentationContext.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <StepRepr_RepresentationMap.hxx>
#include <StepRepr_RepresentationRelationship.hxx>
#include <StepRepr_RepresentedDefinition.hxx>
#include <StepRepr_Transformation.hxx>
#include <StepRepr_MechanicalDesignAndDraughtingRelationship.hxx>
#include <StepRepr_ProductDefinitionShape.hxx>
#include <StepRepr_ShapeAspect.hxx>
#include <StepRepr_ShapeRepresentationRelationship.hxx>
#include <StepRepr_RepresentationRelationshipWithTransformation.hxx>
#include <StepRepr_SpecifiedHigherUsageOccurrence.hxx>
#include <StepRepr_SuppliedPartRelationship.hxx>
#include <StepShape_ClosedShell.hxx>
#include <StepShape_ContextDependentShapeRepresentation.hxx>
#include <StepShape_PolyLoop.hxx>
#include <StepShape_ShapeDefinitionRepresentation.hxx>
#include <StepShape_ShapeRepresentation.hxx>
#include <StepShape_SolidModel.hxx>
#include <StepShape_TopologicalRepresentationItem.hxx>
#include <StepShape_Vertex.hxx>
#include <StepShape_VertexLoop.hxx>
#include <StepVisual_CameraUsage.hxx>
#include <StepVisual_DraughtingModel.hxx>
#include <StepVisual_PresentationRepresentation.hxx>
#include <StepVisual_StyledItem.hxx>
#include <StepVisual_Template.hxx>
#include <StepVisual_TessellatedShell.hxx>
#include <StepVisual_TessellatedSolid.hxx>
#include <TCollection_HAsciiString.hxx>
#include <Standard_Type.hxx>
#include <TColStd_HArray1OfReal.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_MapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_TShape.hxx>
#include <TransferBRep.hxx>
#include <TransferBRep_ShapeBinder.hxx>
#include <Transfer_Binder.hxx>
#include <Transfer_TransientProcess.hxx>
#include <XSControl_TransferReader.hxx>
#include <XSControl_WorkSession.hxx>

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <istream>
#include <limits>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <sstream>
#include <streambuf>
#include <string>
#include <string_view>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

namespace silico_step {

// Shapes counted: each solid; each shell in no solid, face in no shell, wire in no face, edge
// in no wire, and vertex in no edge. A count that would pass 64 bits stays at the most they
// hold: an assembly can hold another twice, and that one another, a hundred deep.
struct Counts {
  uint64_t solids = 0, shells = 0, faces = 0, wires = 0, edges = 0, vertices = 0;

  static uint64_t sum(uint64_t a, uint64_t b) {
    return b > std::numeric_limits<uint64_t>::max() - a ? std::numeric_limits<uint64_t>::max()
                                                        : a + b;
  }
  void add(const Counts &other) {
    solids = sum(solids, other.solids);
    shells = sum(shells, other.shells);
    faces = sum(faces, other.faces);
    wires = sum(wires, other.wires);
    edges = sum(edges, other.edges);
    vertices = sum(vertices, other.vertices);
  }
  bool one_solid() const {
    return solids == 1 && shells == 0 && faces == 0 && wires == 0 && edges == 0 && vertices == 0;
  }
};

// What shapes hold, each worked out once however many times it's placed.
class Tally {
public:
  const Counts &of(const TopoDS_Shape &shape) {
    static const Counts nothing;
    if (shape.IsNull()) {
      return nothing;
    }
    const TopoDS_TShape *key = shape.TShape().get();
    const auto found = seen_.find(key);
    if (found != seen_.end()) {
      return found->second;
    }
    Counts counts;
    switch (shape.ShapeType()) {
    case TopAbs_SOLID:
      counts.solids = 1;
      break;
    case TopAbs_SHELL:
      counts.shells = 1;
      break;
    case TopAbs_FACE:
      counts.faces = 1;
      break;
    case TopAbs_WIRE:
      counts.wires = 1;
      break;
    case TopAbs_EDGE:
      counts.edges = 1;
      break;
    case TopAbs_VERTEX:
      counts.vertices = 1;
      break;
    default:
      for (TopoDS_Iterator at(shape, false, false); at.More(); at.Next()) {
        counts.add(of(at.Value()));
      }
    }
    // Looked up by address and never gone through, so no order of addresses shows.
    return seen_.emplace(key, counts).first->second;
  }

private:
  std::unordered_map<const TopoDS_TShape *, Counts> seen_;
};

// A stream over the caller's bytes.
class Bytes : public std::streambuf {
public:
  explicit Bytes(std::string_view bytes) {
    char *begin = const_cast<char *>(bytes.data());
    setg(begin, begin, begin + bytes.size());
  }
};

// One solid the file states, at one of its places: its entity (its index in the model, from
// 1; 0 for a solid OCCT made of something the file doesn't call one), where it is, and the
// solid it came as, there, or no shape if it didn't come as one solid.
struct Placed {
  int entity = 0;
  TopLoc_Location at;
  TopoDS_Shape solid;
};

// What OCCT couldn't take of an entity, or of the file as a whole (entity 0): the entity's
// kind, the sort of note it is, and the note; each entity here and below by its index in the
// model, 0 for none.
struct Note {
  int entity = 0;
  std::string kind, sort, said;
};

// A point with a coordinate past a limit.
struct FarPoint {
  int entity = 0;
  double value = 0;
};

// The units a representation's numbers are read in: a length's in millimetres and an angle's
// in radians, 0 for one its context doesn't give; and whether each is clear: that the context
// gives one, and of metres, or of radians.
struct Units {
  int representation = 0;
  double length = 0, angle = 0;
  bool length_is_clear = true, angle_is_clear = true;
};

// How one entity stands in another that holds it.
enum class Way {
  // Where it was drawn.
  Within,
  // So too, the shape of a part or one a plain relationship ties to that: where nothing uses the
  // part, OCCT moves it by a frame among its items (`frames_in`), as it doesn't one of an aspect
  // of the part, or that a drawing's tie brings, which are `Within`.
  Own,
  // Where a placement puts it, or where one puts its holder in it.
  Placed,
  Backwards,
  // Nowhere: a part used and not placed, or a shape that's mapped by what nothing holds.
  Nowhere,
  // By the place of a shape that's no part's, for which OCCT takes whatever it finds.
  Lost,
  // By the place of a shape that a definition of no part comes to first, where OCCT looks for
  // the part's and follows what isn't there: it can't be let near it.
  Untold,
  // Where the file doesn't put it, though OCCT goes there: a part placed for another, or a
  // shape that a drawing's tie brings once more.
  Unsaid,
};

// That one entity holds another: a part the parts it uses and its shapes, a representation
// what its items map and its solids. `by` is the placement, whose frames are measured in the
// representations `from`, what's placed, and `to`; or the use whose place is lost or untold,
// `from` then the shape its place is stated of.
struct Link {
  int holder = 0, held = 0;
  Way way = Way::Within;
  int by = 0, from = 0, to = 0;
  // Whether it's held by a tie to a shape, and not as that shape.
  bool tied = false;
  // The entities that say so.
  std::vector<int> through;
  // The use of a shape that says so (`Use`), 0 for what no use says.
  int use = 0;
};

// What became of a use of a shape, where no link of its own (`Link::use`, `Link::by`) says it.
enum class Fate {
  // It puts nothing anywhere: a drawing's, or one that says something else of what it's between.
  Shown,
  // OCCT makes nothing of it, and it may be of a solid.
  Left,
  // There's no solid that OCCT knows in `first`, what it's of.
  Bare,
  // OCCT goes by it, wherever it comes to either of what it's between.
  Tied,
  // OCCT goes by nothing it says, so it's left out where either of what it's between is over a
  // solid, or isn't there.
  Passed,
  // What became of `first` became of it: the item that puts what it's of where it goes, or what
  // goes by it, a transformation.
  By,
};

// A use of a shape and what became of it: an entity by which the file says where a shape goes
// (src/bin/step/uses.rs), and the two it's between, where that tells.
struct Use {
  int entity = 0;
  Fate fate = Fate::Left;
  int first = 0, second = 0;
};

// A direction, if one's given: the ratios it's written with.
using Ratios = std::optional<std::vector<double>>;

// A frame: its origin's coordinates, none unless there are three, its axis (its z), and its
// reference direction (toward its x).
struct Frame {
  int entity = 0;
  std::vector<double> origin;
  Ratios axis, reference;
};

// An operator, which can scale and mirror.
struct Operator {
  int entity = 0;
  std::vector<double> origin;
  double scale = 1;
  std::array<Ratios, 3> axes;
};

// What a placement goes by: from a frame to a frame; or an operator, and beside it the frame a
// map says it's moved from, which OCCT makes nothing of; or, if neither, nothing OCCT knows,
// which leaves what it places where it was drawn.
struct Placement {
  std::vector<Frame> frames;
  std::optional<Operator> with;
};

// An entity, and the two of others it's between.
struct Between {
  int entity = 0, first = 0, second = 0;
};

// What a file calls a product.
struct Product {
  std::string name, id;
};

class Reading {
public:
  // Reads `bytes` as STEP: `parsed` says whether they are. The bytes must outlive it. What holds
  // what in it is found until there are more than `most` (`links`); for one who only transfers
  // it, none.
  explicit Reading(std::string_view bytes, size_t most = 0) : bytes_(bytes), reader_(open(bytes)) {
    if (reader_) {
      for (int i = 1; i <= model()->NbEntities(); ++i) {
        if (model()->Value(i)->IsKind(STANDARD_TYPE(StepShape_SolidModel))) {
          stated_.push_back(i);
        }
      }
      if (most > 0) {
        find_links(most);
      }
    }
  }

  bool parsed() const { return reader_ != nullptr; }

  // The number the file knows an entity by (#214 is 214).
  int number(int index) const { return model()->IdentLabel(model()->Value(index)); }

  // How many entities OCCT read, each a statement of the file's, in its order.
  int count() const { return model()->NbEntities(); }

  // ---- Before the transfer ----

  // What OCCT couldn't take as it read the file, each by its entity, and which it is of that
  // one's, from 1: of the file as a whole, then of what the solids the file states rest on. OCCT
  // notes it and goes on, with nothing where a reference was, another entity where one was to
  // nothing, and where a number was whatever the memory held.
  std::vector<std::pair<int, int>> noted() const {
    std::vector<int> on{0};
    const std::vector<bool> rested = rested_on();
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (rested[index(i)]) {
        on.push_back(i);
      }
    }
    return notes_of(on);
  }
  // The same, of each use of a shape; but one that only a drawing holds is the drawing's,
  // whatever it says.
  std::vector<std::pair<int, int>> noted_uses() {
    std::set<int> all;
    for (const Use &one : uses_) {
      all.insert(one.entity);
    }
    for (const Link &one : links_) {
      all.insert({one.use, one.by});
    }
    all.erase(0);
    std::vector<int> ours;
    for (const int one : all) {
      if (!held_by(model()->Value(one)).is_shown()) {
        ours.push_back(one);
      }
    }
    return notes_of(ours);
  }
  Note note(int entity, int nth) const {
    const Handle(Interface_Check) from = check(entity);
    return {entity, entity == 0 ? "" : model()->Value(entity)->DynamicType()->Name(),
            from->CFail(nth, false), from->CFail(nth, true)};
  }

  // The first point with a coordinate that isn't finite, or is past `limit` either way.
  FarPoint far_point(double limit) const {
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      const auto point = entity<StepGeom_CartesianPoint>(i);
      if (point.IsNull()) {
        continue;
      }
      // Its three at most: a point keeps no more, whatever it says it has. (`Coordinates()`
      // writes past the end of its own array for a point of two.)
      for (int k = 1; k <= std::min(point->NbCoordinates(), 3); ++k) {
        const double x = point->CoordinatesValue(k);
        if (!(std::abs(x) <= limit)) {
          return {i, x};
        }
      }
    }
    return {};
  }

  // The entities that state a solid, by their indices in the model.
  const std::vector<int> &stated() const { return stated_; }

  // What holds what, as OCCT goes from one to the other (STEPControl_ActorRead), and how each
  // stands in its holder as the file has it: a part's uses, its shape's representations, those
  // a relationship ties to them, and those of its aspects; and of a representation, those its
  // items map, with what's tied to them, and its solids. There are no more past the `most` it
  // was read with, since many parts of one shape, each with its many ties, are as many as the
  // two multiplied: enough to refuse the file by, since what holds nothing twice over comes to
  // a place for each at the least.
  const std::vector<Link> &links() const { return links_; }

  // The uses of a shape that no link gives, and what became of each. One that neither these nor
  // the links give is one this reader has no account of, and the worker refuses the file.
  const std::vector<Use> &uses() const { return uses_; }

  // What solids of two of `representations` with different contexts are both made of: a solid,
  // or what bounds one down to its edges' curves, each time one comes to it that another did
  // first. OCCT keeps the solid and the curves as it read them for the first, in its units; a
  // vertex, a loop of one, and a loop of points it reads again for each solid. What's under one
  // come to again isn't gone through again.
  std::vector<Between> shared(const std::vector<int> &representations) const {
    std::vector<Between> all;
    std::vector<int> of(index(model()->NbEntities()) + 1);
    for (const int representation : representations) {
      const auto rep = entity<StepShape_ShapeRepresentation>(representation);
      if (rep.IsNull() || rep->Items().IsNull()) {
        continue;
      }
      std::vector<int> next;
      for (int k = 1; k <= rep->NbItems(); ++k) {
        next.push_back(at(Handle(StepShape_SolidModel)::DownCast(rep->ItemsValue(k))));
      }
      while (!next.empty()) {
        const int one = next.back();
        next.pop_back();
        if (one == 0) {
          continue;
        }
        if (const int before = of[index(one)]; before != 0) {
          if (context_of(before) != context_of(representation)) {
            all.push_back({one, before, representation});
          }
          continue;
        }
        of[index(one)] = representation;
        for (Interface_EntityIterator held = graph().Shareds(model()->Value(one)); held.More();
             held.Next()) {
          const Handle(Standard_Transient) & under = held.Value();
          if ((under->IsKind(STANDARD_TYPE(StepShape_TopologicalRepresentationItem)) &&
               !under->IsKind(STANDARD_TYPE(StepShape_Vertex)) &&
               !under->IsKind(STANDARD_TYPE(StepShape_VertexLoop)) &&
               !under->IsKind(STANDARD_TYPE(StepShape_PolyLoop))) ||
              under->IsKind(STANDARD_TYPE(StepGeom_Curve))) {
            next.push_back(at(under));
          }
        }
      }
    }
    return all;
  }

  // The parts OCCT starts from: those nothing uses.
  std::vector<int> roots() {
    std::vector<int> all;
    for (int k = 1; k <= reader_->NbRootsForTransfer(); ++k) {
      all.push_back(at(reader_->RootForTransfer(k)));
    }
    return all;
  }

  // The frames among a representation's items that no transformation uses, in order. OCCT
  // moves the shape of a part nothing uses by the last that isn't the world's own.
  std::vector<Frame> frames_in(int representation) {
    std::vector<Frame> all;
    const auto rep = entity<StepRepr_Representation>(representation);
    for (int k = 1; !rep.IsNull() && !rep->Items().IsNull() && k <= rep->NbItems(); ++k) {
      const auto frame = Handle(StepGeom_Axis2Placement3d)::DownCast(rep->ItemsValue(k));
      if (frame.IsNull()) {
        continue;
      }
      const auto [found, is_new] = placing_.emplace(at(frame), false);
      if (is_new) {
        found->second = shared_by(frame, STANDARD_TYPE(StepRepr_ItemDefinedTransformation));
      }
      if (!found->second) {
        all.push_back(frame_of(frame));
      }
    }
    return all;
  }

  // What the placement of a link goes by, its frames that of what's placed first: as the
  // placement has them, or, where it's a relationship's and each is an item of the other's
  // representation, the other way round, as OCCT takes them then. (It takes a mapped item's so
  // too, which says whose each is, so the solids then stand where the file doesn't put them.)
  // Neither, where one is an item of others alone, whose place OCCT takes all the same
  // (`is_only_of_others`).
  Placement placement(int by, int from, int to) {
    Handle(Standard_Transient) first, second;
    const auto item = entity<StepRepr_MappedItem>(by);
    if (!item.IsNull()) {
      if (!item->MappingSource().IsNull()) {
        first = item->MappingSource()->MappingOrigin();
      }
      second = item->MappingTarget();
    } else if (const auto tie =
                   entity<StepRepr_RepresentationRelationshipWithTransformation>(by);
               !tie.IsNull()) {
      second = tie->TransformationOperator().Value();
      if (const auto between = Handle(StepRepr_ItemDefinedTransformation)::DownCast(second);
          !between.IsNull()) {
        first = between->TransformItem1();
        second = between->TransformItem2();
      }
    }
    Placement all;
    const auto source = Handle(StepGeom_Axis2Placement3d)::DownCast(first);
    if (const auto with = Handle(StepGeom_CartesianTransformationOperator3d)::DownCast(second);
        !with.IsNull()) {
      if (!item.IsNull()) {
        if (source.IsNull()) {
          return all;
        }
        all.frames = {frame_of(source)};
      }
      all.with = Operator{at(with),
                          origin(with->LocalOrigin()),
                          with->HasScale() ? with->Scale() : 1.,
                          {ratios(with->Axis1()), ratios(with->Axis2()), ratios(with->Axis3())}};
      return all;
    }
    const auto target = Handle(StepGeom_Axis2Placement3d)::DownCast(second);
    if (!source.IsNull() && !target.IsNull()) {
      const bool is_a_map = !item.IsNull();
      const bool is_turned = !is_a_map && !(has_item(from, source) && has_item(to, target)) &&
                             has_item(from, target) && has_item(to, source);
      const auto &its = is_turned ? target : source, &other = is_turned ? source : target;
      if (!is_only_of_others(from, its, is_a_map) && !is_only_of_others(to, other, is_a_map)) {
        all.frames = {frame_of(its), frame_of(other)};
      }
    }
    return all;
  }

  // The units of each representation that holds, is held, or measures a placement. By the
  // context's unit entities, as the reader takes them, never by a unit's name.
  std::vector<Units> units() {
    std::set<int> measured;
    for (const Link &one : links_) {
      measured.insert({one.holder, one.held, one.from, one.to});
    }
    std::vector<Units> all;
    for (const int i : measured) {
      const auto rep = i == 0 ? Handle(StepRepr_Representation)()
                              : entity<StepRepr_Representation>(i);
      if (rep.IsNull()) {
        continue;
      }
      all.push_back(units_in(rep->ContextOfItems()));
      all.back().representation = i;
    }
    return all;
  }

  // The first entity that takes an angle in the file's unit when a representation's items are
  // read, or an item is, or 0: a cone, or a circle, an ellipse, or a surface cut at a parameter.
  // What it goes through without finding one isn't gone through again for another.
  int angle_in(int entity) {
    const auto rep = this->entity<StepRepr_Representation>(entity);
    std::vector<int> next;
    auto reach = [&](const Handle(Standard_Transient) & one) {
      if (!one.IsNull() && !one->IsKind(STANDARD_TYPE(StepRepr_Representation)) &&
          !one->IsKind(STANDARD_TYPE(StepRepr_RepresentationMap))) {
        next.push_back(model()->Number(one));
      }
    };
    if (rep.IsNull()) {
      reach(model()->Value(entity));
    }
    for (int k = 1; !rep.IsNull() && !rep->Items().IsNull() && k <= rep->NbItems(); ++k) {
      reach(rep->ItemsValue(k));
    }
    while (!next.empty()) {
      const int at = next.back();
      next.pop_back();
      if (at == 0 || !no_angle_.insert(at).second) {
        continue;
      }
      const Handle(Standard_Transient) one = model()->Value(at);
      if (takes_an_angle(one)) {
        no_angle_.clear();
        return at;
      }
      for (Interface_EntityIterator held = graph().Shareds(one); held.More(); held.Next()) {
        reach(held.Value());
      }
    }
    return 0;
  }

  // ---- The transfer ----

  // Turns the file into shapes, healed. Each solid the file states that didn't come as one
  // solid leaves no trace of where it would have stood, so if there's one, the file is read
  // again with an empty solid standing for each: OCCT places those as it does the rest. False
  // if the rest then come in another order, so that nothing can be numbered. Where they come
  // to more than `most`, for the caller to refuse, none is gone through.
  bool transfer(uint64_t most) {
    std::map<int, TopoDS_Shape> none;
    transfer(none);
    for (const int i : stated_) {
      const TopoDS_Shape came = result(i);
      const Counts counts = Tally().of(came);
      if (!counts.one_solid()) {
        failed_.emplace(i, counts);
      }
    }
    entities();
    if (failed_.empty() || tally_.of(shape_).solids > most) {
      return true;
    }
    const std::vector<int> before = sound_in_order();
    std::map<int, TopoDS_Shape> stand_ins;
    for (const auto &[i, counts] : failed_) {
      TopoDS_Solid empty;
      BRep_Builder().MakeSolid(empty);
      stand_ins.emplace(i, empty);
    }
    // The first reading is let go before the second is made.
    shape_.Nullify();
    tally_ = Tally();
    reader_.reset();
    reader_ = open(bytes_);
    if (!reader_) {
      throw Standard_Failure("the STEP file read once and not twice");
    }
    transfer(stand_ins);
    entities();
    return tally_.of(shape_).solids > most || sound_in_order() == before;
  }

  // What came: the solids, a stand-in counted as one, and what's in no solid.
  Counts counts() { return tally_.of(shape_); }

  // What a stated solid that isn't one came as, by its index in the model.
  Counts came_as(int entity) const {
    const auto found = failed_.find(entity);
    return found == failed_.end() ? Counts() : found->second;
  }

  // Each solid, in the order TopExp_Explorer comes to them, and a compound that holds none
  // passed by. A solid come to again in the very place it's in already is the same solid, as
  // FreeCAD's `Shape.Solids` has it (a drawing's model tied to a part's shape brings the part
  // twice), and what came of triangles isn't one.
  std::vector<Placed> placed() {
    std::vector<Placed> out;
    TopTools_MapOfShape seen;
    if (!shape_.IsNull()) {
      walk(shape_, seen, out);
    }
    return out;
  }

  // The entities OCCT doesn't know that hold a closed shell nothing it knows does: solids, as
  // like as not, which nothing else says were in the file.
  std::vector<int> unread() const {
    std::vector<int> all;
    // Each shell, and whether only such entities hold it, asked once.
    std::map<int, bool> shells;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (!model()->Value(i)->IsKind(STANDARD_TYPE(StepData_UndefinedEntity))) {
        continue;
      }
      for (Interface_EntityIterator held = graph().Shareds(model()->Value(i)); held.More();
           held.Next()) {
        if (!held.Value()->IsKind(STANDARD_TYPE(StepShape_ClosedShell))) {
          continue;
        }
        const auto [shell, is_new] = shells.emplace(at(held.Value()), false);
        if (is_new) {
          shell->second = only_unknown_hold(held.Value());
        }
        if (shell->second) {
          all.push_back(i);
          break;
        }
      }
    }
    return all;
  }

  // The name and id of the product a stated solid is in, as the file's bytes give them (UTF-8
  // where the file keeps to the standard); empty if it's in none, by the links it was read with.
  Product product(int entity) const {
    // Up from the solid to a part, the nearest first, and at each step the shape itself before
    // what's tied to it.
    std::vector<int> next{entity};
    std::set<int> seen(next.begin(), next.end());
    for (size_t n = 0; n < next.size(); ++n) {
      const auto held = up_.find(next[n]);
      for (const bool tied : {false, true}) {
        for (size_t k = 0; held != up_.end() && k < held->second.size(); ++k) {
          const Link &one = links_[held->second[k]];
          if (one.tied != tied || !seen.insert(one.holder).second) {
            continue;
          }
          const auto part = this->entity<StepBasic_ProductDefinition>(one.holder);
          if (!part.IsNull() && !part->Formation().IsNull() &&
              !part->Formation()->OfProduct().IsNull()) {
            const auto product = part->Formation()->OfProduct();
            return {text(product->Name()), text(product->Id())};
          }
          next.push_back(one.holder);
        }
      }
    }
    return {};
  }

  // The solids and shells the file holds as triangles.
  uint32_t triangulated() const {
    uint32_t n = 0;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      n += is_triangles(model()->Value(i)) ? 1 : 0;
    }
    return n;
  }

  // The other files it names, none of them opened.
  uint32_t other_files() const { return of_kind(STANDARD_TYPE(StepBasic_DocumentFile)); }

private:
  static std::unique_ptr<STEPControl_Reader> open(std::string_view bytes) {
    silence();
    // What the header gives them, OCCT's defaults for STEP, but for triangles, which would
    // pose as a solid.
    DESTEP_Parameters parameters;
    parameters.ReadTessellated = DESTEP_Parameters::RWMode_Tessellated_Off;
    auto reader = std::make_unique<STEPControl_Reader>();
    Bytes buffer(bytes);
    std::istream in(&buffer);
    if (reader->ReadStream("file", parameters, in) != IFSelect_RetDone ||
        reader->StepModel().IsNull() || reader->StepModel()->NbEntities() == 0) {
      return nullptr;
    }
    // Lengths in millimetres; healing on, by the parameters OCCT's header gives STEP
    // (docs/ports/step-import.md, *The reader's settings*).
    reader->SetSystemLengthUnit(1.);
    reader->SetShapeFixParameters(DE_ShapeFixParameters());
    ShapeProcess::OperationsFlags healing;
    healing.set(ShapeProcess::Operation::FixShape);
    reader->SetShapeProcessFlags(healing);
    reader->WS()->ComputeGraph();
    return reader;
  }

  Handle(StepData_StepModel) model() const { return reader_->StepModel(); }
  const Interface_Graph &graph() const { return reader_->WS()->Graph(); }
  Handle(Transfer_TransientProcess) process() const {
    return reader_->WS()->TransferReader()->TransientProcess();
  }

  template <typename T> Handle(T) entity(int index) const {
    return Handle(T)::DownCast(model()->Value(index));
  }

  uint32_t of_kind(const Handle(Standard_Type) & kind) const {
    uint32_t n = 0;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      n += model()->Value(i)->IsKind(kind) ? 1 : 0;
    }
    return n;
  }

  TopoDS_Shape result(const Handle(Standard_Transient) & entity) const {
    return TransferBRep::ShapeResult(process()->Find(entity));
  }
  TopoDS_Shape result(int index) const { return result(model()->Value(index)); }

  // Transfers every root, a stated solid that `stand_ins` has taken as already come.
  void transfer(const std::map<int, TopoDS_Shape> &stand_ins) {
    for (const auto &[i, shape] : stand_ins) {
      process()->Bind(model()->Value(i), new TransferBRep_ShapeBinder(shape));
    }
    reader_->TransferRoots();
    shape_ = reader_->OneShape();
  }

  // Which stated solid each came from, and which came of triangles, by its geometry's
  // address, looked up and never gone through.
  void entities() {
    entity_of_.clear();
    triangles_.clear();
    auto each_solid = [&](int entity, auto found) {
      const TopoDS_Shape came = result(entity);
      if (came.IsNull()) {
        return;
      }
      for (TopExp_Explorer solid(came, TopAbs_SOLID); solid.More(); solid.Next()) {
        found(solid.Current().TShape().get());
      }
    };
    for (const int i : stated_) {
      each_solid(i, [&](const TopoDS_TShape *key) { entity_of_.emplace(key, i); });
    }
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (is_triangles(model()->Value(i))) {
        each_solid(i, [&](const TopoDS_TShape *key) { triangles_.insert(key); });
      }
    }
  }

  void walk(const TopoDS_Shape &shape, TopTools_MapOfShape &seen, std::vector<Placed> &out) {
    if (shape.ShapeType() == TopAbs_SOLID) {
      const TopoDS_TShape *key = shape.TShape().get();
      if (triangles_.count(key) != 0 || !seen.Add(shape)) {
        return;
      }
      const auto found = entity_of_.find(key);
      Placed one;
      one.entity = found == entity_of_.end() ? 0 : found->second;
      one.at = shape.Location();
      if (failed_.count(one.entity) == 0) {
        one.solid = shape;
      }
      out.push_back(one);
    } else if (tally_.of(shape).solids > 0) {
      for (TopoDS_Iterator at(shape); at.More(); at.Next()) {
        walk(at.Value(), seen, out);
      }
    }
  }

  // The entities of the solids that came, in order, without those that failed.
  std::vector<int> sound_in_order() {
    std::vector<int> order;
    for (const Placed &one : placed()) {
      if (!one.solid.IsNull()) {
        order.push_back(one.entity);
      }
    }
    return order;
  }

  static size_t index(int entity) { return static_cast<size_t>(entity); }

  Handle(Interface_Check) check(int entity) const {
    return entity == 0 ? model()->GlobalCheck(true) : model()->Check(entity, true);
  }

  std::vector<std::pair<int, int>> notes_of(const std::vector<int> &entities) const {
    std::vector<std::pair<int, int>> all;
    for (const int one : entities) {
      const int notes = check(one)->NbFails();
      for (int k = 1; k <= notes; ++k) {
        all.emplace_back(one, k);
      }
    }
    return all;
  }

  // An entity's index in the model, 0 for none.
  int at(const Handle(Standard_Transient) & one) const {
    return one.IsNull() ? 0 : model()->Number(one);
  }

  // Whether an entity of `kind` refers to `one`.
  bool shared_by(const Handle(Standard_Transient) & one, const Handle(Standard_Type) & kind) const {
    for (Interface_EntityIterator by = graph().Sharings(one); by.More(); by.Next()) {
      if (by.Value()->IsKind(kind)) {
        return true;
      }
    }
    return false;
  }

  static bool is_unknown(const Handle(Standard_Transient) & one) {
    return one->IsKind(STANDARD_TYPE(StepData_UndefinedEntity));
  }

  static bool is_unknown_drawing(const Handle(Standard_Transient) & one) {
    // One of several kinds at once is a list of them.
    for (auto kind = Handle(StepData_UndefinedEntity)::DownCast(one); !kind.IsNull();
         kind = kind->Next()) {
      if (std::string_view(kind->StepType()) == "DRAUGHTING_MODEL") {
        return true;
      }
    }
    return false;
  }

  // The entities of `kind` that `one`, of a kind OCCT doesn't know, refers to itself, and in no
  // list, as a use does what it's between.
  static std::vector<Handle(Standard_Transient)> named_by(const Handle(Standard_Transient) & one,
                                                          const Handle(Standard_Type) & kind) {
    std::vector<Handle(Standard_Transient)> all;
    for (auto part = Handle(StepData_UndefinedEntity)::DownCast(one); !part.IsNull();
         part = part->Next()) {
      const Handle(Interface_UndefinedContent) said = part->UndefinedContent();
      for (int k = 1; k <= said->NbParams(); ++k) {
        if (said->IsParamEntity(k) && said->ParamEntity(k)->IsKind(kind)) {
          all.push_back(said->ParamEntity(k));
        }
      }
    }
    return all;
  }

  // Whether nothing OCCT knows refers to `one`.
  bool only_unknown_hold(const Handle(Standard_Transient) & one) const {
    for (Interface_EntityIterator by = graph().Sharings(one); by.More(); by.Next()) {
      if (!by.Value()->IsKind(STANDARD_TYPE(StepData_UndefinedEntity))) {
        return false;
      }
    }
    return true;
  }

  // Whether `item`, a frame that something in `representation` is placed by, is one of others'
  // items and none of its own: a relationship then gives one shape's place by another's frame.
  // A mapped item says whose each of its two is, so one `of_a_map` is as good as its own, but
  // where the others measure it in another length.
  bool is_only_of_others(int representation, const Handle(StepRepr_RepresentationItem) & item,
                         bool of_a_map) {
    if (has_item(representation, item)) {
      return false;
    }
    const std::set<double> &others = lengths_of(item);
    const auto rep = entity<StepRepr_Representation>(representation);
    return of_a_map && !rep.IsNull()
               ? others.count(units_in(rep->ContextOfItems()).length) < others.size()
               : !others.empty();
  }

  // The length units of the representations, or the entities of a kind OCCT doesn't know with a
  // context, that have `item` for one of their items: gone through once.
  const std::set<double> &lengths_of(const Handle(StepRepr_RepresentationItem) & item) {
    const auto [found, is_new] = lengths_.emplace(at(item), std::set<double>());
    if (is_new) {
      for (Interface_EntityIterator by = graph().Sharings(item); by.More(); by.Next()) {
        if (const auto rep = Handle(StepRepr_Representation)::DownCast(by.Value());
            !rep.IsNull()) {
          found->second.insert(units_in(rep->ContextOfItems()).length);
        }
        for (const auto &context :
             named_by(by.Value(), STANDARD_TYPE(StepRepr_RepresentationContext))) {
          found->second.insert(
              units_in(Handle(StepRepr_RepresentationContext)::DownCast(context)).length);
        }
      }
    }
    return found->second;
  }

  // Whether `item` is one of a representation's, whose items are gone through once.
  bool has_item(int representation, const Handle(StepRepr_RepresentationItem) & item) {
    const auto [found, is_new] = items_.emplace(representation, std::unordered_set<int>());
    if (is_new) {
      const auto rep = entity<StepRepr_Representation>(representation);
      for (int k = 1; !rep.IsNull() && !rep->Items().IsNull() && k <= rep->NbItems(); ++k) {
        found->second.insert(at(rep->ItemsValue(k)));
      }
    }
    return found->second.count(at(item)) != 0;
  }

  // The context a representation's items are measured in, as an address.
  const Standard_Transient *context_of(int representation) const {
    return entity<StepRepr_Representation>(representation)->ContextOfItems().get();
  }

  // The parts whose shapes representations are, by a definition of the part's shape, and no
  // other property's: each representation's first; and each part with each of its own. And each
  // with a part that items in its shapes map a shape of, and how many do, an assembly's way to
  // place one without its uses'; a shape of an aspect of a part, or tied to its own, one of its
  // shapes there. And the parts used by what OCCT goes by.
  struct Parts {
    std::map<int, int> first;
    std::set<std::pair<int, int>> shapes, with;
    std::map<std::pair<int, int>, std::vector<int>> mapped;
    std::set<int> used;

    bool has_a_shape(int part) const {
      const auto found = shapes.lower_bound({part, 0});
      return found != shapes.end() && found->first == part;
    }
    int of(int representation) const {
      const auto found = first.find(representation);
      return found == first.end() ? 0 : found->second;
    }
    int has(int part, int representation) const {
      return shapes.count({part, representation}) != 0 ? 1 : 0;
    }
    // Takes one of the items in `part`'s shapes that map one of `other`'s, 0 if none's left.
    int take(int part, int other) {
      const auto found = mapped.find({part, other});
      if (found == mapped.end() || found->second.empty()) {
        return 0;
      }
      const int item = found->second.back();
      found->second.pop_back();
      return item;
    }
  };
  Parts parts() {
    Parts all;
    std::map<int, int> aspects;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (const auto use = entity<StepRepr_NextAssemblyUsageOccurrence>(i); !use.IsNull()) {
        all.used.insert(at(use->RelatedProductDefinition()));
      }
      const auto shape = entity<StepShape_ShapeDefinitionRepresentation>(i);
      const int rep = shape.IsNull() ? 0 : at(shape->UsedRepresentation());
      if (rep == 0) {
        continue;
      }
      const auto property = shape->Definition().PropertyDefinition();
      if (const int part = part_of(property); part != 0) {
        all.first.emplace(rep, part);
        all.shapes.emplace(part, rep);
        all.with.emplace(rep, part);
      } else if (const auto aspect = aspect_of(property); !aspect.IsNull()) {
        aspects.emplace(rep, part_of(aspect->OfShape()));
        if (const int its = part_of(aspect->OfShape()); its != 0) {
          all.with.emplace(rep, its);
        }
      }
    }
    // The part each representation is a shape of, its own before another's, each asked once.
    std::map<int, int> with = all.first;
    with.insert(aspects.begin(), aspects.end());
    auto part_with = [&](const Handle(StepRepr_Representation) & rep) {
      const auto [found, is_new] = with.emplace(at(rep), 0);
      if (is_new) {
        for (const Tied &tied : tied_to(rep)) {
          if (found->second == 0) {
            found->second = all.of(tied.shape);
          }
        }
      }
      return found->second;
    };
    std::set<std::pair<int, int>> items;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      const auto rep = entity<StepShape_ShapeRepresentation>(i);
      for (int k = 1; !rep.IsNull() && !rep->Items().IsNull() && k <= rep->NbItems(); ++k) {
        const auto item = Handle(StepRepr_MappedItem)::DownCast(rep->ItemsValue(k));
        const auto shape =
            item.IsNull() ? Handle(StepShape_ShapeRepresentation)() : mapped(item->MappingSource());
        if (shape.IsNull()) {
          continue;
        }
        const int part = part_with(rep), other = part_with(shape);
        // One listed twice is one copy, brought twice.
        if (part != 0 && other != 0 && items.emplace(part, at(item)).second) {
          all.mapped[{part, other}].push_back(at(item));
        }
      }
    }
    return all;
  }

  // Whether a place in `rep` may be one in `part`: a shape of the part's, an aspect's of it, or
  // one tied to either; or of no part, where the part has no shape. Each two are asked of once,
  // and the parts of a shape, which may be many, aren't listed.
  bool may_be_in(int part, const Handle(StepRepr_Representation) & rep) {
    const auto [found, is_new] = may_be_in_.emplace(std::make_pair(at(rep), part), false);
    if (is_new) {
      bool is_of_one = false;
      auto is_of_it = [&](int shape) {
        const auto first = parts_.with.lower_bound({shape, 0});
        is_of_one = is_of_one || (first != parts_.with.end() && first->first == shape);
        return parts_.with.count({shape, part}) != 0;
      };
      const std::vector<Tied> &ties = tied_to(rep);
      found->second = is_of_it(at(rep)) ||
                      std::any_of(ties.begin(), ties.end(),
                                  [&](const Tied &tied) { return is_of_it(tied.shape); }) ||
                      (!is_of_one && !parts_.has_a_shape(part));
    }
    return found->second;
  }

  // The part whose shape `property` is, or 0; and the aspect of a part's whose it is, or none.
  int part_of(const Handle(StepRepr_PropertyDefinition) & property) const {
    const auto shape = Handle(StepRepr_ProductDefinitionShape)::DownCast(property);
    return shape.IsNull() ? 0 : at(shape->Definition().ProductDefinition());
  }
  static Handle(StepRepr_ShapeAspect) aspect_of(const Handle(StepRepr_PropertyDefinition) &
                                                property) {
    return property.IsNull() ? Handle(StepRepr_ShapeAspect)()
                             : property->Definition().ShapeAspect();
  }

  // The shapes OCCT brings with one it comes to by a part or a mapped item, and what ties each:
  // the other end of a plain relationship, and both ends of a drawing's.
  struct Tied {
    int shape = 0, tie = 0;
    bool drawing = false;
  };
  const std::vector<Tied> &tied_to(const Handle(StepRepr_Representation) & rep) {
    const auto [found, is_new] = tied_.emplace(at(rep), std::vector<Tied>());
    if (is_new) {
      for (Interface_EntityIterator by = graph().Sharings(rep); by.More(); by.Next()) {
        const bool drawing = is_drawings_tie(by.Value());
        if (!drawing && !is_plain_tie(by.Value())) {
          continue;
        }
        const auto tie = Handle(StepRepr_RepresentationRelationship)::DownCast(by.Value());
        for (const auto &end : {tie->Rep1(), tie->Rep2()}) {
          if ((drawing || end != rep) && !end.IsNull() &&
              end->IsKind(STANDARD_TYPE(StepShape_ShapeRepresentation))) {
            found->second.push_back({at(end), at(tie), drawing});
          }
        }
      }
    }
    return found->second;
  }

  void find_links(size_t most) {
    parts_ = parts();
    const std::set<int> gone_by = maps_gone_by();
    for (int i = 1; i <= model()->NbEntities() && links_.size() <= most; ++i) {
      if (const auto use = entity<StepBasic_ProductDefinitionRelationship>(i); !use.IsNull()) {
        link_use(use);
      } else if (const auto shape = entity<StepShape_ShapeDefinitionRepresentation>(i);
                 !shape.IsNull()) {
        link_shape(shape);
      } else if (const auto rep = entity<StepShape_ShapeRepresentation>(i); !rep.IsNull()) {
        link_items(rep, most);
      } else if (const auto item = entity<StepRepr_MappedItem>(i); !item.IsNull()) {
        const Held by = held_by(item);
        if (by.lost || !by.shape || mapped(item->MappingSource()).IsNull()) {
          link_unheld(item, item->MappingSource(),
                      by.is_shown() || is_a_drawings(item) || (!by.lost && is_in_its_place(item)));
        }
      } else if (const auto map = entity<StepRepr_RepresentationMap>(i); !map.IsNull()) {
        if (gone_by.count(i) == 0) {
          link_unheld(map, map, false);
        }
      } else if (is_unknown(model()->Value(i))) {
        link_unknown(model()->Value(i));
      }
    }
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (const auto tie = entity<StepRepr_RepresentationRelationship>(i); !tie.IsNull()) {
        say_of(tie);
      }
    }
    // Each that an entity OCCT doesn't know refers to, and that entity.
    std::multimap<int, int> gone_by_unknown;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      for (const auto &move :
           named_by(model()->Value(i), STANDARD_TYPE(StepRepr_ItemDefinedTransformation))) {
        gone_by_unknown.emplace(at(move), i);
      }
    }
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (const auto move = entity<StepRepr_ItemDefinedTransformation>(i); !move.IsNull()) {
        const auto [from, to] = gone_by_unknown.equal_range(i);
        say_of(move, from, to);
      }
    }
    for (size_t k = 0; k < links_.size(); ++k) {
      up_[links_[k].held].push_back(k);
    }
  }

  void link(Link one) {
    if (one.holder != 0 && one.held != 0) {
      links_.push_back(std::move(one));
    }
  }
  // What's tied to a shape, held as it is: but the shape itself, which a drawing's tie brings
  // once more; and within its holder, where a drawing ties it, no frame of its own moving it.
  void link_tied(const Link &one, const Handle(StepRepr_Representation) & rep) {
    for (const Tied &tied : tied_to(rep)) {
      if (tied.shape == at(rep)) {
        link({one.holder, tied.shape, Way::Unsaid, 0, 0, 0, true, {}});
        continue;
      }
      Link other = one;
      tied_by_.insert(tied.tie);
      other.held = tied.shape;
      other.way = tied.drawing && one.way == Way::Own ? Way::Within : one.way;
      other.tied = true;
      other.through.push_back(tied.tie);
      link(std::move(other));
    }
  }

  // The part a part uses, at each place the file gives the use, whatever kind of relationship
  // between them it is; and the one OCCT places for it, if that's another. OCCT goes by the
  // first representation a place's relationship ties, or by the second where the two are given
  // the other way round (STEPConstruct_Assembly::CheckSRRReversesNAUO), to the part whose shape
  // it is.
  void link_use(const Handle(StepBasic_ProductDefinitionRelationship) & use) {
    const int in = at(use->RelatingProductDefinition()), used = at(use->RelatedProductDefinition());
    if (in == 0 || used == 0) {
      uses_.push_back({at(use), Fate::Left});
      return;
    }
    // OCCT goes by no other kind of use, and one of another kind may only say more of one.
    const bool followed = use->IsKind(STANDARD_TYPE(StepRepr_NextAssemblyUsageOccurrence));
    std::vector<Link> places;
    int came = 0, named = 0;
    for (Interface_EntityIterator of = graph().Sharings(use); of.More(); of.Next()) {
      if (!of.Value()->IsKind(STANDARD_TYPE(StepRepr_ProductDefinitionShape))) {
        continue;
      }
      for (Interface_EntityIterator by = graph().Sharings(of.Value()); by.More(); by.Next()) {
        const auto states =
            Handle(StepShape_ContextDependentShapeRepresentation)::DownCast(by.Value());
        if (states.IsNull() || states->RepresentationRelation().IsNull()) {
          continue;
        }
        const Handle(StepRepr_ShapeRepresentationRelationship) tie =
            states->RepresentationRelation();
        const int first = at(tie->Rep1()), second = at(tie->Rep2());
        if (first == 0 || second == 0) {
          continue;
        }
        for (const auto &rep : {tie->Rep1(), tie->Rep2()}) {
          if (followed && is_defined_otherwise(rep)) {
            link({in, used, Way::Untold, at(use), at(rep), 0, false, {}, at(use)});
          }
        }
        Link one;
        one.holder = in;
        one.held = used;
        one.use = at(use);
        one.through = {at(use), at(of.Value()), at(states), at(tie)};
        // The file's own account: which end is a shape of the part placed, and which of the one
        // it's in. OCCT's is `reversed`, below, by the first part of each alone; where the two
        // differ, so does where a solid came from where the file puts it.
        const int forward = parts_.has(used, first) + parts_.has(in, second);
        const int backward = parts_.has(used, second) + parts_.has(in, first);
        const bool is_moved = is_moving(tie);
        (is_moved ? gone_by_ : tied_by_).insert(at(tie));
        if (!may_be_in(in, backward > forward ? tie->Rep1() : tie->Rep2())) {
          // It's a place in what's no shape of the use's assembly, and says none in that. OCCT
          // takes it for one all the same.
          one.way = Way::Nowhere;
          if (is_moved) {
            uses_.push_back({at(tie), Fate::Passed, in, used});
          }
        } else if (is_moved) {
          one.way = backward > forward ? Way::Backwards : Way::Placed;
          one.by = at(tie);
          one.from = first;
          one.to = second;
        }
        places.push_back(std::move(one));
        const int a = parts_.of(first), b = parts_.of(second);
        const bool reversed = !(a == used && b == in) && (b == used || a == in);
        named = reversed ? second : first;
        if (came == 0) {
          came = parts_.of(named);
        }
      }
    }
    if (places.empty()) {
      if (!followed) {
        link_unfollowed(at(use), in, used, says_more(use) ? Fate::Shown : Fate::Passed);
      } else if (const int item = parts_.take(in, used); item != 0) {
        uses_.push_back({at(use), Fate::By, item});
      } else {
        // Not said here where, nor by an item in the assembly's shapes that no other use took.
        link({in, used, Way::Nowhere, 0, 0, 0, false, {at(use)}, at(use)});
      }
    } else if (followed && came == 0) {
      // By that shape, or whatever's tied to it.
      const Link lost{in, used, Way::Lost, at(use), named, 0, false, {at(use)}, at(use)};
      link(lost);
      for (const Link &one : places) {
        if (one.by != 0) {
          uses_.push_back({one.by, Fate::Passed, in, used});
        }
      }
      for (const Tied &tied : tied_to(entity<StepRepr_Representation>(named))) {
        Link other = lost;
        other.from = tied.shape;
        link(std::move(other));
      }
    } else {
      for (Link &one : places) {
        link(std::move(one));
      }
      if (followed && came != used) {
        link({in, came, Way::Unsaid, 0, 0, 0, false, {}});
      }
    }
  }

  // A part said to be used in `in`, and not where, by a `use` OCCT doesn't go by: one of another
  // kind, or misspelt. Where items in the shapes of `in` map it, OCCT takes it for a part nothing
  // uses, unless something else does, and brings it where it was drawn besides, which is nowhere
  // the file puts it. Where none do, that's what `otherwise` says.
  void link_unfollowed(int use, int in, int used, Fate otherwise) {
    if (parts_.mapped.count({in, used}) != 0 && parts_.used.count(used) == 0) {
      link({in, used, Way::Nowhere, 0, 0, 0, false, {}, use});
    } else {
      uses_.push_back({use, otherwise, in, used});
    }
  }

  // Whether a relationship of two parts says something else of them than that one's used in the
  // other: which of an assembly's a use further down it is, or what one's made or bought from.
  static bool says_more(const Handle(StepBasic_ProductDefinitionRelationship) & use) {
    return use->IsKind(STANDARD_TYPE(StepRepr_SpecifiedHigherUsageOccurrence)) ||
           use->IsKind(STANDARD_TYPE(StepRepr_MakeFromUsageOption)) ||
           use->IsKind(STANDARD_TYPE(StepRepr_SuppliedPartRelationship));
  }

  // A part's shape, or one of an aspect of it.
  void link_shape(const Handle(StepShape_ShapeDefinitionRepresentation) & shape) {
    const auto rep = Handle(StepShape_ShapeRepresentation)::DownCast(shape->UsedRepresentation());
    const auto property = shape->Definition().PropertyDefinition();
    if (rep.IsNull() || property.IsNull()) {
      return;
    }
    if (const int part = part_of(property); part != 0) {
      const Link one{part, at(rep), Way::Own, 0, 0, 0, false, {at(shape), at(property)}};
      link(one);
      link_tied(one, rep);
    } else if (const auto aspect = aspect_of(property); !aspect.IsNull() && holds_solids(rep)) {
      link({part_of(aspect->OfShape()), at(rep), Way::Within, 0, 0, 0, false,
            {at(shape), at(property), at(aspect)}});
    }
  }

  // What a representation's items map, and its solids.
  void link_items(const Handle(StepShape_ShapeRepresentation) & rep, size_t most) {
    const int holder = at(rep);
    for (int k = 1; !rep->Items().IsNull() && k <= rep->NbItems() && links_.size() <= most; ++k) {
      const auto item = rep->ItemsValue(k);
      if (item.IsNull()) {
        continue;
      }
      if (const auto map = Handle(StepRepr_MappedItem)::DownCast(item); !map.IsNull()) {
        if (const auto shape = mapped(map->MappingSource()); !shape.IsNull()) {
          const Link one{holder,    at(shape), Way::Placed,
                         at(map),   at(shape), holder,
                         false,     {at(map), at(map->MappingSource())},
                         at(map)};
          link(one);
          link_tied(one, shape);
        }
      } else if (item->IsKind(STANDARD_TYPE(StepShape_SolidModel))) {
        link({holder, at(item), Way::Within, 0, 0, 0, false, {}});
      }
    }
  }

  // A shape that's mapped, and by nothing OCCT makes a copy of. `one` says so: an item that no
  // shape holds, or one that something OCCT makes nothing of holds too; an entity it doesn't know
  // in an item's place, whatever shape holds it; or the map itself, if no item goes by it. A
  // camera's map is a drawing's, and so is one that's only `shown`.
  void link_unheld(const Handle(Standard_Transient) & one,
                   const Handle(StepRepr_RepresentationMap) & map, bool shown) {
    if (shown || (!map.IsNull() && map->IsKind(STANDARD_TYPE(StepVisual_CameraUsage)))) {
      uses_.push_back({at(one), Fate::Shown});
    } else if (const auto shape = mapped(map); !shape.IsNull()) {
      link({at(one), at(shape), Way::Nowhere, 0, 0, 0, false, {}, at(one)});
    } else {
      // What isn't a shape, or isn't there.
      const bool bare = !map.IsNull() && !map->MappedRepresentation().IsNull() &&
                        !holds_solids(map->MappedRepresentation());
      uses_.push_back(bare ? Use{at(one), Fate::Bare, at(map->MappedRepresentation())}
                           : Use{at(one), Fate::Left});
    }
  }

  // The maps that an item, or what stands in one's place, goes by.
  std::set<int> maps_gone_by() const {
    std::set<int> all;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (const auto item = entity<StepRepr_MappedItem>(i); !item.IsNull()) {
        all.insert(at(item->MappingSource()));
      }
      for (const auto &map :
           named_by(model()->Value(i), STANDARD_TYPE(StepRepr_RepresentationMap))) {
        all.insert(at(map));
      }
    }
    return all;
  }

  // An entity OCCT doesn't know, which it passes by, if it's a use of a shape by what it refers
  // to: a map, as an item does; two parts, as a use of one in the other; or two shapes, or a
  // transformation, as a relationship that places one. Or if it's of several kinds at once and
  // one is a use's, whatever it refers to.
  void link_unknown(const Handle(Standard_Transient) & one) {
    const auto maps = named_by(one, STANDARD_TYPE(StepRepr_RepresentationMap));
    if (!maps.empty()) {
      const bool shown = held_by(one).is_shown();
      for (const auto &map : maps) {
        link_unheld(one, Handle(StepRepr_RepresentationMap)::DownCast(map), shown);
      }
      return;
    }
    const auto parts = named_by(one, STANDARD_TYPE(StepBasic_ProductDefinition));
    if (parts.size() >= 2) {
      link_unfollowed(at(one), at(parts[0]), at(parts[1]), Fate::Passed);
      return;
    }
    const auto shapes = named_by(one, STANDARD_TYPE(StepShape_ShapeRepresentation));
    if (shapes.size() >= 2) {
      uses_.push_back({at(one), Fate::Passed, of_part(at(shapes[0])), of_part(at(shapes[1]))});
    } else if (!named_by(one, STANDARD_TYPE(StepRepr_ItemDefinedTransformation)).empty() ||
               is_called_a_use(one)) {
      uses_.push_back({at(one), held_by(one).is_shown() ? Fate::Shown : Fate::Left});
    }
  }

  // Whether one of the kinds of an entity OCCT doesn't know is a use of a shape.
  static bool is_called_a_use(const Handle(Standard_Transient) & one) {
    static constexpr std::string_view called[] = {
        "ASSEMBLY_COMPONENT_USAGE",
        "ITEM_DEFINED_TRANSFORMATION",
        "MAKE_FROM_USAGE_OPTION",
        "MAPPED_ITEM",
        "NEXT_ASSEMBLY_USAGE_OCCURRENCE",
        "PRODUCT_DEFINITION_RELATIONSHIP",
        "PRODUCT_DEFINITION_USAGE",
        "PROMISSORY_USAGE_OCCURRENCE",
        "QUANTIFIED_ASSEMBLY_COMPONENT_USAGE",
        "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION",
        "SHAPE_REPRESENTATION_RELATIONSHIP",
        "SPECIFIED_HIGHER_USAGE_OCCURRENCE",
        "SUPPLIED_PART_RELATIONSHIP",
    };
    for (auto kind = Handle(StepData_UndefinedEntity)::DownCast(one); !kind.IsNull();
         kind = kind->Next()) {
      if (std::find(std::begin(called), std::end(called), kind->StepType()) != std::end(called)) {
        return true;
      }
    }
    return false;
  }

  // A relationship of two representations, once what OCCT goes by is known: one with a
  // transformation, or a plain one of two shapes, is a use of the one in the other. One of
  // another kind is a drawing's, or ties to a shape what isn't one, and whose solids, if it has any,
  // are named themselves. (One that names no two representations was noted, and is left out for
  // that: `noted_uses`.)
  void say_of(const Handle(StepRepr_RepresentationRelationship) & tie) {
    const int i = at(tie);
    if (gone_by_.count(i) != 0) {
      return;
    }
    const Use one{i, Fate::Passed, of_part(at(tie->Rep1())), of_part(at(tie->Rep2()))};
    const bool of_shapes = is_shape(tie->Rep1()) && is_shape(tie->Rep2());
    const bool is_use =
        is_moving(tie) ||
        (of_shapes &&
         (is_plain_tie(tie) ||
          tie->DynamicType() == STANDARD_TYPE(StepRepr_RepresentationRelationship)));
    uses_.push_back(one);
    if (tied_by_.count(i) != 0) {
      uses_.back().fate = Fate::Tied;
    } else if (!is_use) {
      uses_.back().fate = Fate::Shown;
    }
  }
  // A transformation between two frames, by what goes by it: a relationship that moves a shape,
  // or an entity OCCT doesn't know that refers to it, those `from` and up to `to`. One nothing
  // goes by is a place that's lost what it was for.
  template <typename Unknown>
  void say_of(const Handle(StepRepr_ItemDefinedTransformation) & move, Unknown from, Unknown to) {
    const size_t before = uses_.size();
    for (Interface_EntityIterator by = graph().Sharings(move); by.More(); by.Next()) {
      if (is_moving(by.Value())) {
        uses_.push_back({at(move), Fate::By, at(by.Value())});
      }
    }
    for (; from != to; ++from) {
      uses_.push_back({at(move), Fate::By, from->second});
    }
    if (uses_.size() == before) {
      uses_.push_back({at(move), Fate::Left});
    }
  }
  static bool is_shape(const Handle(StepRepr_Representation) & rep) {
    return !rep.IsNull() && rep->IsKind(STANDARD_TYPE(StepShape_ShapeRepresentation));
  }
  // The part whose shape a representation is, or the representation, where it's no part's.
  int of_part(int representation) const {
    const int part = parts_.of(representation);
    return part != 0 ? part : representation;
  }

  // What holds an item: a shape; a drawing or another way to show one, a saved view that's a
  // shape too, and so of a kind OCCT doesn't know, among them (NIST's files have those); or what
  // OCCT makes nothing of where it held a shape's items, a representation of any other kind or an
  // entity it doesn't know with a context for them.
  struct Held {
    bool shape = false, drawing = false, lost = false;

    // Whether only a drawing holds it, whatever else says something of it.
    bool is_shown() const { return drawing && !shape && !lost; }
  };
  Held held_by(const Handle(Standard_Transient) & item) {
    Held by;
    for (Interface_EntityIterator of = graph().Sharings(item); of.More(); of.Next()) {
      const Held &one = as_holder(of.Value());
      by.shape = by.shape || one.shape;
      by.drawing = by.drawing || one.drawing;
      by.lost = by.lost || one.lost;
    }
    return by;
  }
  // Which of those `holder` is, each asked once.
  const Held &as_holder(const Handle(Standard_Transient) & holder) {
    const auto [found, is_new] = holders_.emplace(at(holder), Held());
    Held &by = found->second;
    if (!is_new) {
      return by;
    }
    if (is_unknown_drawing(holder)) {
      by.drawing = true;
    } else if (holder->IsKind(STANDARD_TYPE(StepShape_ShapeRepresentation))) {
      by.shape = true;
    } else if (holder->IsKind(STANDARD_TYPE(StepVisual_DraughtingModel)) ||
               holder->IsKind(STANDARD_TYPE(StepVisual_PresentationRepresentation)) ||
               holder->IsKind(STANDARD_TYPE(StepVisual_Template))) {
      by.drawing = true;
    } else if (holder->IsKind(STANDARD_TYPE(StepRepr_Representation)) ||
               !named_by(holder, STANDARD_TYPE(StepRepr_RepresentationContext)).empty()) {
      by.lost = true;
    }
    return by;
  }

  // Whether `item` is of a drawing's own kind: a camera's image, a text, or a template's.
  static bool is_a_drawings(const Handle(StepRepr_MappedItem) & item) {
    return item->DynamicType() != STANDARD_TYPE(StepRepr_MappedItem);
  }

  // Whether `item`, which no shape holds and a style does, maps the shape of a part nothing uses
  // onto itself, its target the map's own origin: it's where that shape is anyway, and says how
  // it looks there, as Autodesk's files have it.
  bool is_in_its_place(const Handle(StepRepr_MappedItem) & item) const {
    const Handle(StepRepr_RepresentationMap) map = item->MappingSource();
    const int part = parts_.of(at(mapped(map)));
    return part != 0 && parts_.used.count(part) == 0 && !item->MappingTarget().IsNull() &&
           item->MappingTarget() == map->MappingOrigin() &&
           shared_by(item, STANDARD_TYPE(StepVisual_StyledItem));
  }

  // The shape `map` maps, if it's one.
  static Handle(StepShape_ShapeRepresentation) mapped(const Handle(StepRepr_RepresentationMap) &
                                                      map) {
    return map.IsNull() ? Handle(StepShape_ShapeRepresentation)()
                        : Handle(StepShape_ShapeRepresentation)::DownCast(
                              map->MappedRepresentation());
  }

  // Marks entities, each once, and gives them back to be gone on from.
  struct Marks {
    std::vector<bool> marked;
    std::vector<int> next;

    explicit Marks(int entities) : marked(index(entities) + 1) {}
    void mark(int one) {
      if (one != 0 && !marked[index(one)]) {
        marked[index(one)] = true;
        next.push_back(one);
      }
    }
    // One marked and not gone on from yet, or 0.
    int take() {
      if (next.empty()) {
        return 0;
      }
      const int one = next.back();
      next.pop_back();
      return one;
    }
  };

  // What the solids the file states rest on, by index: what holds one, however far up, and what
  // says so; and all each of those is made of, placed by, and measured in. And whatever uses a
  // part, says where one goes, or maps a shape in another, since what one of those lost can't
  // be told. Not a part's definition, which gives only its names; nor what else a
  // representation holds, a drawing's text or loose geometry; nor a tie from a part's own shape
  // to nothing OCCT knows, which leaves the part as it is.
  std::vector<bool> rested_on() const {
    Marks over(model()->NbEntities()), on(model()->NbEntities());
    for (const int i : stated_) {
      over.mark(i);
    }
    while (const int held = over.take()) {
      if (const auto by = up_.find(held); by != up_.end()) {
        for (const size_t k : by->second) {
          over.mark(links_[k].holder);
          for (const int one : links_[k].through) {
            on.mark(one);
          }
        }
      }
    }
    // Once for each, however many places it's one end of.
    std::vector<bool> defined(index(model()->NbEntities()) + 1);
    auto mark_definitions = [&](const Handle(StepRepr_Representation) & rep) {
      if (defined[index(at(rep))]) {
        return;
      }
      defined[index(at(rep))] = true;
      for (Interface_EntityIterator by = graph().Sharings(rep); by.More(); by.Next()) {
        if (by.Value()->IsKind(STANDARD_TYPE(StepShape_ShapeDefinitionRepresentation))) {
          on.mark(at(by.Value()));
        }
      }
    };
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (over.marked[index(i)] && entity<StepBasic_ProductDefinition>(i).IsNull()) {
        on.mark(i);
      }
      if (const auto rep = entity<StepShape_ShapeRepresentation>(i); !rep.IsNull()) {
        if (over.marked[index(i)]) {
          mark_definitions(rep);
        }
        for (int k = 1; !rep->Items().IsNull() && k <= rep->NbItems(); ++k) {
          on.mark(at(Handle(StepRepr_MappedItem)::DownCast(rep->ItemsValue(k))));
        }
      } else if (const auto states = entity<StepShape_ContextDependentShapeRepresentation>(i);
                 !states.IsNull()) {
        on.mark(i);
        if (const Handle(StepRepr_ShapeRepresentationRelationship) tie =
                states->RepresentationRelation();
            !tie.IsNull()) {
          // OCCT follows the definition of either's shape without looking.
          for (const auto &rep : {tie->Rep1(), tie->Rep2()}) {
            if (!rep.IsNull()) {
              mark_definitions(rep);
            }
          }
        }
      } else if (!entity<StepRepr_NextAssemblyUsageOccurrence>(i).IsNull()) {
        on.mark(i);
      } else if (const auto tie = entity<StepRepr_ShapeRepresentationRelationship>(i);
                 !tie.IsNull()) {
        const int first = at(tie->Rep1()), second = at(tie->Rep2());
        const bool of_a_part =
            is_plain_tie(tie) && (parts_.of(first) != 0 || parts_.of(second) != 0);
        if ((over.marked[index(first)] || over.marked[index(second)]) && !of_a_part) {
          on.mark(i);
        }
      }
    }
    while (const int above = on.take()) {
      const Handle(Standard_Transient) one = model()->Value(above);
      const bool holder = one->IsKind(STANDARD_TYPE(StepShape_ShapeRepresentation));
      for (Interface_EntityIterator held = graph().Shareds(one); held.More(); held.Next()) {
        const Handle(Standard_Transient) & under = held.Value();
        const bool stops =
            holder ? !(under->IsKind(STANDARD_TYPE(StepRepr_RepresentationContext)) ||
                       under->IsKind(STANDARD_TYPE(StepGeom_Axis2Placement3d)))
                   : (under->IsKind(STANDARD_TYPE(StepRepr_Representation)) &&
                      !under->IsKind(STANDARD_TYPE(StepRepr_DefinitionalRepresentation))) ||
                         under->IsKind(STANDARD_TYPE(StepRepr_RepresentationContext)) ||
                         under->IsKind(STANDARD_TYPE(StepBasic_ProductDefinition)) ||
                         (under->IsKind(STANDARD_TYPE(StepRepr_PropertyDefinition)) &&
                          !under->IsKind(STANDARD_TYPE(StepRepr_ProductDefinitionShape)));
        if (!stops) {
          on.mark(at(under));
        }
      }
    }
    return on.marked;
  }

  // Whether `one` ties two shapes by a transformation, whether or not OCCT goes by it: it does by
  // no statement of that kind alone, REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION, which it
  // reads and then takes for one that moves nothing (STEPControl_ActorRead::ComputeSRRWT).
  static bool is_moving(const Handle(Standard_Transient) & one) {
    return one->IsKind(STANDARD_TYPE(StepRepr_RepresentationRelationshipWithTransformation));
  }
  // Whether `one` ties two shapes in one place; and whether it ties a drawing to one.
  static bool is_plain_tie(const Handle(Standard_Transient) & one) {
    return one->DynamicType() == STANDARD_TYPE(StepRepr_ShapeRepresentationRelationship);
  }
  static bool is_drawings_tie(const Handle(Standard_Transient) & one) {
    return one->DynamicType() ==
           STANDARD_TYPE(StepRepr_MechanicalDesignAndDraughtingRelationship);
  }

  static bool is_triangles(const Handle(Standard_Transient) & one) {
    return one->IsKind(STANDARD_TYPE(StepVisual_TessellatedSolid)) ||
           one->IsKind(STANDARD_TYPE(StepVisual_TessellatedShell));
  }

  // Whether what says what `rep` is the shape of, up to the first that says a part, says it of
  // something with no property, an aspect of a part or a use of one: OCCT follows each without
  // looking, as it goes by a use's place (STEPConstruct_Assembly::CheckSRRReversesNAUO). Each
  // asked once.
  bool is_defined_otherwise(const Handle(StepRepr_Representation) & rep) {
    const auto [found, is_new] = defined_otherwise_.emplace(at(rep), false);
    if (!is_new) {
      return found->second;
    }
    for (Interface_EntityIterator by = graph().Sharings(rep); by.More(); by.Next()) {
      const auto shape = Handle(StepShape_ShapeDefinitionRepresentation)::DownCast(by.Value());
      if (shape.IsNull() || shape->UsedRepresentation() != rep) {
        continue;
      }
      const auto property = shape->Definition().PropertyDefinition();
      found->second = property.IsNull();
      if (property.IsNull() || !property->Definition().ProductDefinition().IsNull()) {
        break;
      }
    }
    return found->second;
  }

  // Whether a representation has a solid or a mapped item, each asked once.
  bool holds_solids(const Handle(StepRepr_Representation) & rep) {
    const auto [found, is_new] = holds_solids_.emplace(at(rep), false);
    for (int k = 1; is_new && !rep->Items().IsNull() && k <= rep->NbItems(); ++k) {
      const auto item = rep->ItemsValue(k);
      if (!item.IsNull() && (item->IsKind(STANDARD_TYPE(StepShape_SolidModel)) ||
                             item->IsKind(STANDARD_TYPE(StepRepr_MappedItem)))) {
        found->second = true;
        break;
      }
    }
    return found->second;
  }

  // The units `context` gives, each context gone through once.
  const Units &units_in(const Handle(StepRepr_RepresentationContext) & context) {
    const auto found = units_.find(context.get());
    return found != units_.end() ? found->second
                                 : units_.emplace(context.get(), units_of(context)).first->second;
  }

  // The units `context` gives, each the size OCCT's reader finds
  // (STEPControl_ActorRead::PrepareUnits). Where there are two it takes the last, and where one is
  // of something else, as an inch of 25.4 radians, it takes the number for metres or radians.
  static Units units_of(const Handle(StepRepr_RepresentationContext) & context) {
    Handle(StepRepr_GlobalUnitAssignedContext) units;
    if (const auto with = Handle(
            StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext)::DownCast(context);
        !with.IsNull()) {
      units = with->GlobalUnitAssignedContext();
    } else if (const auto uncertain = Handle(
                   StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx)::
                   DownCast(context);
               !uncertain.IsNull()) {
      units = uncertain->GlobalUnitAssignedContext();
    }
    Units all;
    if (units.IsNull() || units->Units().IsNull()) {
      return all;
    }
    STEPConstruct_UnitContext read;
    read.ComputeFactors(units, StepData_Factors());
    all.length = read.LengthDone() ? read.LengthFactor() : 0.;
    all.angle = read.PlaneAngleDone() ? read.PlaneAngleFactor() : 0.;
    int lengths = 0, angles = 0;
    for (int k = 1; k <= units->NbUnits(); ++k) {
      const Handle(StepBasic_NamedUnit) unit = units->UnitsValue(k);
      if (unit.IsNull()) {
        continue;
      }
      if (unit->IsKind(STANDARD_TYPE(StepBasic_SiUnitAndLengthUnit)) ||
          unit->IsKind(STANDARD_TYPE(StepBasic_ConversionBasedUnitAndLengthUnit))) {
        const bool is_of_metres =
            is_of(unit, STANDARD_TYPE(StepBasic_SiUnitAndLengthUnit), StepBasic_sunMetre);
        all.length_is_clear = ++lengths == 1 && is_of_metres;
      } else if (unit->IsKind(STANDARD_TYPE(StepBasic_SiUnitAndPlaneAngleUnit)) ||
                 unit->IsKind(STANDARD_TYPE(StepBasic_ConversionBasedUnitAndPlaneAngleUnit))) {
        const bool is_of_radians =
            is_of(unit, STANDARD_TYPE(StepBasic_SiUnitAndPlaneAngleUnit), StepBasic_sunRadian);
        all.angle_is_clear = ++angles == 1 && is_of_radians;
      }
    }
    return all;
  }
  // Whether `unit`, or what it's so many of, is the SI unit `name`, and `kind`.
  static bool is_of(const Handle(StepBasic_NamedUnit) & unit, const Handle(Standard_Type) & kind,
                    StepBasic_SiUnitName name) {
    Handle(StepBasic_NamedUnit) base = unit;
    if (const auto by = Handle(StepBasic_ConversionBasedUnit)::DownCast(unit); !by.IsNull()) {
      const Handle(StepBasic_MeasureWithUnit) measure = by->ConversionFactor();
      base = measure.IsNull() ? Handle(StepBasic_NamedUnit)() : measure->UnitComponent().NamedUnit();
    }
    const auto si = Handle(StepBasic_SiUnit)::DownCast(base);
    return !si.IsNull() && si->IsKind(kind) && si->Name() == name;
  }

  // Whether reading `one` takes an angle in the file's unit.
  static bool takes_an_angle(const Handle(Standard_Transient) & one) {
    if (one->IsKind(STANDARD_TYPE(StepGeom_ConicalSurface)) ||
        one->IsKind(STANDARD_TYPE(StepGeom_RectangularTrimmedSurface))) {
      return true;
    }
    const auto cut = Handle(StepGeom_TrimmedCurve)::DownCast(one);
    return !cut.IsNull() && !cut->BasisCurve().IsNull() &&
           (cut->BasisCurve()->IsKind(STANDARD_TYPE(StepGeom_Circle)) ||
            cut->BasisCurve()->IsKind(STANDARD_TYPE(StepGeom_Ellipse)));
  }

  // The ratios a direction is written with, if there is one.
  static Ratios ratios(const Handle(StepGeom_Direction) & given) {
    if (given.IsNull()) {
      return std::nullopt;
    }
    std::vector<double> all;
    for (int k = 1; !given->DirectionRatios().IsNull() && k <= given->NbDirectionRatios(); ++k) {
      all.push_back(given->DirectionRatiosValue(k));
    }
    return all;
  }

  static std::vector<double> origin(const Handle(StepGeom_CartesianPoint) & given) {
    if (given.IsNull() || given->NbCoordinates() != 3) {
      return {};
    }
    return {given->CoordinatesValue(1), given->CoordinatesValue(2), given->CoordinatesValue(3)};
  }

  Frame frame_of(const Handle(StepGeom_Axis2Placement3d) & given) const {
    // One said to be given that's nothing was noted, and refused the file.
    return {at(given), origin(given->Location()),
            given->HasAxis() ? ratios(given->Axis()) : std::nullopt,
            given->HasRefDirection() ? ratios(given->RefDirection()) : std::nullopt};
  }

  static std::string text(const Handle(TCollection_HAsciiString) & given) {
    return given.IsNull() ? std::string() : std::string(given->ToCString());
  }

  std::string_view bytes_;
  std::unique_ptr<STEPControl_Reader> reader_;
  // The entities that state a solid, by their indices in the model.
  std::vector<int> stated_;
  // Those that didn't come as one solid, and what each came as.
  std::map<int, Counts> failed_;
  std::unordered_map<const TopoDS_TShape *, int> entity_of_;
  std::unordered_set<const TopoDS_TShape *> triangles_;
  // Entities `angle_in` went through and found no angle below.
  std::set<int> no_angle_;
  // What `find_links` finds: the parts, the links, those that hold each entity, the shapes tied
  // to each it asked of, the relationships a use's place goes by and those a tied shape comes by,
  // and the uses no link gives.
  Parts parts_;
  std::vector<Link> links_;
  std::map<int, std::vector<size_t>> up_;
  std::map<int, std::vector<Tied>> tied_;
  std::set<int> gone_by_, tied_by_;
  std::vector<Use> uses_;
  // What `may_be_in` and `as_holder` were asked.
  std::map<std::pair<int, int>, bool> may_be_in_;
  std::map<int, Held> holders_;
  // The items of each representation `has_item` was asked of, whether each `holds_solids` was
  // asked of does, and each `is_defined_otherwise` was is, and whether a transformation goes by
  // each frame `frames_in` came to.
  std::map<int, std::unordered_set<int>> items_;
  // The units of each context `units_in` was asked of, and the lengths `lengths_of` found.
  std::unordered_map<const Standard_Transient *, Units> units_;
  std::map<int, std::set<double>> lengths_;
  std::map<int, bool> holds_solids_, defined_otherwise_, placing_;
  TopoDS_Shape shape_;
  Tally tally_;
};

// Whether `kind` is STEP's short name for a kind of entity OCCT knows (`NAUO`), which it reads as
// one of that kind.
inline bool is_short_name(const std::string &kind) {
  const TCollection_AsciiString name(kind.c_str());
  Interface_ReaderLib known(StepAP214::Protocol());
  for (known.Start(); known.More(); known.Next()) {
    const auto kinds = Handle(StepData_ReadWriteModule)::DownCast(known.Module());
    const int number = kinds.IsNull() ? 0 : kinds->CaseStep(name);
    if (number != 0) {
      return !kinds->StepType(number).IsEqual(name);
    }
  }
  return false;
}

// Whether every shell of `solid` is closed: no edge of it free.
inline bool closed(const TopoDS_Shape &solid) {
  bool any = false;
  for (TopExp_Explorer shell(solid, TopAbs_SHELL); shell.More(); shell.Next()) {
    any = true;
    if (!BRep_Tool::IsClosed(shell.Current())) {
      return false;
    }
  }
  return any;
}

// `solid` as its B-rep gives it back, each edge then past its tolerance given one it's within.
// Healing leaves an edge the tolerance it measured its curves apart by, to the last digit, and
// reading a B-rep makes each direction a unit long again, a last digit off: enough to put an
// edge past it whose line starts kilometres from it.
inline TopoDS_Shape settled(const TopoDS_Shape &solid) {
  std::stringstream brep(std::ios::in | std::ios::out | std::ios::binary);
  BinTools::Write(solid, brep, false, false, BinTools_FormatVersion_CURRENT);
  TopoDS_Shape back;
  BinTools::Read(back, brep);
  ShapeFix::SameParameter(back, false);
  return back;
}

} // namespace silico_step
