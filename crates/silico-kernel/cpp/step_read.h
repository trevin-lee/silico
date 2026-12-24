// A STEP file read to its solids by OCCT's plain reader (docs/ports/step-import.md, *The
// worker*): used by the STEP worker (step.cpp) and by the stress test
// (tests/determinism/stress.cpp), so both read by one recipe.
//
// The file is bytes, never a path, and the plain STEPControl_Reader opens nothing else. Every
// parameter is set here: none comes from an environment variable or a resource file. OCCT's
// signal handler is never installed, so OCCT's own `OCC_CATCH_SIGNALS` blocks turn no fault
// into an exception it swallows: a fault ends the process.
#pragma once

#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <DESTEP_Parameters.hxx>
#include <DE_ShapeFixParameters.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <Interface_EntityIterator.hxx>
#include <Interface_Graph.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_Printer.hxx>
#include <STEPConstruct_UnitContext.hxx>
#include <STEPControl_Reader.hxx>
#include <ShapeProcess.hxx>
#include <Standard_Failure.hxx>
#include <StepBasic_DocumentFile.hxx>
#include <StepBasic_Product.hxx>
#include <StepBasic_ProductDefinition.hxx>
#include <StepBasic_ProductDefinitionFormation.hxx>
#include <StepData_Factors.hxx>
#include <StepData_StepModel.hxx>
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
#include <StepRepr_GlobalUnitAssignedContext.hxx>
#include <StepRepr_MappedItem.hxx>
#include <StepRepr_NextAssemblyUsageOccurrence.hxx>
#include <StepRepr_PropertyDefinition.hxx>
#include <StepRepr_PropertyDefinitionRepresentation.hxx>
#include <StepRepr_Representation.hxx>
#include <StepRepr_RepresentationContext.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <StepRepr_RepresentationMap.hxx>
#include <StepRepr_RepresentationRelationship.hxx>
#include <StepRepr_RepresentationRelationshipWithTransformation.hxx>
#include <StepRepr_RepresentedDefinition.hxx>
#include <StepRepr_Transformation.hxx>
#include <StepShape_SolidModel.hxx>
#include <StepVisual_TessellatedShell.hxx>
#include <StepVisual_TessellatedSolid.hxx>
#include <TCollection_HAsciiString.hxx>
#include <Standard_Type.hxx>
#include <TColStd_HArray1OfReal.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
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
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

#include <cmath>
#include <cstdint>
#include <istream>
#include <limits>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <streambuf>
#include <string>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

namespace silico_step {

// Shapes counted: each solid; each shell in no solid, face in no shell, wire in no face, edge
// in no wire, and vertex in no edge. A count that would pass 64 bits stays at the most they
// hold: an assembly can hold itself twice over, fifty and more deep.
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

// One solid the file states, at one of its places: its entity (its place in the model, from
// 1; 0 for a solid OCCT made of something the file doesn't call one) and the solid it came as,
// or no shape if it didn't come as one solid.
struct Placed {
  int entity = 0;
  TopoDS_Shape solid;
};

// A point with a coordinate past a limit; each entity here and below by its place in the
// model, 0 for none.
struct FarPoint {
  int entity = 0;
  double value = 0;
};

// The first solid with no unit for its lengths; the first with none for its angles in a file
// that states one, and what states it.
struct NoUnit {
  int length = 0, angle = 0, angle_stated = 0;
};

// A placement that scales or mirrors.
struct Rescaled {
  int entity = 0;
  double scale = 1;
  bool mirrors = false;
};

// OCCT prints its messages through the default messenger, to stdout: from here on it prints
// none.
inline void silence() {
  static const bool silenced = [] {
    Message::DefaultMessenger()->RemovePrinters(STANDARD_TYPE(Message_Printer));
    return true;
  }();
  (void)silenced;
}

class Reading {
public:
  // Reads `bytes` as STEP: `parsed` says whether they are. The bytes must outlive it.
  explicit Reading(std::string_view bytes) : bytes_(bytes), reader_(open(bytes)) {
    if (reader_) {
      for (int i = 1; i <= model()->NbEntities(); ++i) {
        if (model()->Value(i)->IsKind(STANDARD_TYPE(StepShape_SolidModel))) {
          stated_.push_back(i);
        }
      }
    }
  }

  bool parsed() const { return reader_ != nullptr; }

  // The number in the file of the entity at `place` in the model (#214 is 214).
  int label(int place) const { return model()->IdentLabel(model()->Value(place)); }

  // ---- Before the transfer ----

  // The first point with a coordinate that isn't finite, or is past `limit` either way.
  FarPoint far_point(double limit) const {
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      const auto point = entity<StepGeom_CartesianPoint>(i);
      if (point.IsNull() || point->Coordinates().IsNull()) {
        continue;
      }
      for (int k = 1; k <= point->NbCoordinates(); ++k) {
        const double x = point->CoordinatesValue(k);
        if (!(std::abs(x) <= limit)) {
          return {i, x};
        }
      }
    }
    return {};
  }

  // What holds what, each by its place in the model: a product the ones its assembly uses,
  // and a representation the ones its mapped items map.
  std::vector<std::pair<int, int>> holds() const {
    std::vector<std::pair<int, int>> all;
    auto add = [&](const Handle(Standard_Transient) & holder,
                   const Handle(Standard_Transient) & held) {
      if (!holder.IsNull() && !held.IsNull()) {
        all.emplace_back(model()->Number(holder), model()->Number(held));
      }
    };
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (const auto use = entity<StepRepr_NextAssemblyUsageOccurrence>(i); !use.IsNull()) {
        add(use->RelatingProductDefinition(), use->RelatedProductDefinition());
      } else if (const auto rep = entity<StepRepr_Representation>(i);
                 !rep.IsNull() && !rep->Items().IsNull()) {
        for (int k = 1; k <= rep->NbItems(); ++k) {
          const auto item = Handle(StepRepr_MappedItem)::DownCast(rep->ItemsValue(k));
          if (!item.IsNull() && !item->MappingSource().IsNull()) {
            add(rep, item->MappingSource()->MappedRepresentation());
          }
        }
      }
    }
    return all;
  }

  // The first stated solid whose representation's context gives no length unit, and the first
  // whose gives no angle unit where the file states an angle: what a cone's half-angle, or a
  // circle's or a surface's cut at a parameter, is read in. By the context's unit entities, as
  // the reader takes them, never by a unit's name.
  NoUnit no_unit() const {
    NoUnit found;
    int no_angle = 0;
    std::map<const Standard_Transient *, std::pair<bool, bool>> by_context;
    for (const int i : stated_) {
      bool lengths = false, angles = false, represented = false;
      for (Interface_EntityIterator by = graph().Sharings(model()->Value(i)); by.More();
           by.Next()) {
        const auto rep = Handle(StepRepr_Representation)::DownCast(by.Value());
        if (rep.IsNull()) {
          continue;
        }
        const auto context = rep->ContextOfItems();
        const auto known = by_context.find(context.get());
        const auto units = known != by_context.end()
                               ? known->second
                               : by_context.emplace(context.get(), units_of(context)).first->second;
        lengths = represented ? lengths && units.first : units.first;
        angles = represented ? angles && units.second : units.second;
        represented = true;
      }
      // A solid no representation holds is never read, and has no unit to miss.
      if (represented && !lengths && found.length == 0) {
        found.length = i;
      }
      if (represented && !angles && no_angle == 0) {
        no_angle = i;
      }
    }
    if (no_angle != 0) {
      if (const int stated = first_angle(); stated != 0) {
        found.angle = no_angle;
        found.angle_stated = stated;
      }
    }
    return found;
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

  // What a stated solid that isn't one came as, by its place in the model.
  Counts came_as(int entity) const {
    const auto found = failed_.find(entity);
    return found == failed_.end() ? Counts() : found->second;
  }

  // Each solid, in the order TopExp_Explorer comes to them, and a compound that holds none
  // passed by: as many as `counts` says.
  std::vector<Placed> placed() {
    std::vector<Placed> out;
    if (!shape_.IsNull()) {
      walk(shape_, out);
    }
    return out;
  }

  // The first placement by an operator that scales or mirrors, of something that holds a
  // solid: OCCT takes the operator's axes and origin and neither its scale nor its hand.
  Rescaled rescaled() {
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      Handle(StepGeom_CartesianTransformationOperator3d) by;
      if (const auto item = entity<StepRepr_MappedItem>(i); !item.IsNull()) {
        // One that places a drawing's view may scale it: not a part.
        if (tally_.of(result(i)).solids > 0) {
          by = Handle(StepGeom_CartesianTransformationOperator3d)::DownCast(item->MappingTarget());
        }
      } else if (const auto placing = entity<StepRepr_RepresentationRelationshipWithTransformation>(i);
                 !placing.IsNull()) {
        by = Handle(StepGeom_CartesianTransformationOperator3d)::DownCast(
            placing->TransformationOperator().Value());
      }
      if (by.IsNull()) {
        continue;
      }
      const double scale = by->HasScale() ? by->Scale() : 1.;
      const bool mirrors = mirrored(by);
      if (mirrors || !(std::abs(scale - 1.) <= TopLoc_Location::ScalePrec())) {
        return {i, scale, mirrors};
      }
    }
    return {};
  }

  // Solids the file states that came to no place, `placed` being every one that did: those in
  // no product or representation that was read, and those of a product an assembly uses but
  // doesn't place, once for each such use.
  uint64_t unplaced(const std::vector<Placed> &placed) {
    std::set<int> seen;
    for (const Placed &one : placed) {
      seen.insert(one.entity);
    }
    uint64_t left = 0;
    for (const int i : stated_) {
      left += seen.count(i) == 0 ? 1 : 0;
    }
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      const auto use = entity<StepRepr_NextAssemblyUsageOccurrence>(i);
      if (use.IsNull() || !result(i).IsNull() || use->RelatedProductDefinition().IsNull()) {
        continue;
      }
      left = Counts::sum(left, tally_.of(result(use->RelatedProductDefinition())).solids);
    }
    return left;
  }

  // The name of the product a stated solid is in, as the file's bytes give it (UTF-8 where
  // the file keeps to the standard); empty if it's in none.
  std::string product(int entity) const {
    if (entity == 0) {
      return {};
    }
    // Up from the solid's representations to one a product's shape is defined by, through
    // those a relationship or a mapped item ties it to, the nearest first.
    std::vector<Handle(Standard_Transient)> next;
    std::set<int> seen;
    auto reach = [&](const Handle(Standard_Transient) & rep) {
      if (!rep.IsNull() && seen.insert(model()->Number(rep)).second) {
        next.push_back(rep);
      }
    };
    for (Interface_EntityIterator by = graph().Sharings(model()->Value(entity)); by.More();
         by.Next()) {
      reach(Handle(StepRepr_Representation)::DownCast(by.Value()));
    }
    for (size_t at = 0; at < next.size(); ++at) {
      const Handle(Standard_Transient) rep = next[at];
      for (Interface_EntityIterator by = graph().Sharings(rep); by.More(); by.Next()) {
        const auto defined =
            Handle(StepRepr_PropertyDefinitionRepresentation)::DownCast(by.Value());
        if (defined.IsNull() || defined->Definition().PropertyDefinition().IsNull()) {
          continue;
        }
        const auto definition =
            defined->Definition().PropertyDefinition()->Definition().ProductDefinition();
        if (definition.IsNull() || definition->Formation().IsNull() ||
            definition->Formation()->OfProduct().IsNull() ||
            definition->Formation()->OfProduct()->Name().IsNull()) {
          continue;
        }
        return definition->Formation()->OfProduct()->Name()->ToCString();
      }
      for (Interface_EntityIterator by = graph().Sharings(rep); by.More(); by.Next()) {
        if (const auto tie = Handle(StepRepr_RepresentationRelationship)::DownCast(by.Value());
            !tie.IsNull() &&
            !tie->IsKind(STANDARD_TYPE(StepRepr_RepresentationRelationshipWithTransformation))) {
          reach(tie->Rep1());
          reach(tie->Rep2());
        } else if (const auto map = Handle(StepRepr_RepresentationMap)::DownCast(by.Value());
                   !map.IsNull()) {
          for (Interface_EntityIterator item = graph().Sharings(map); item.More(); item.Next()) {
            if (!item.Value()->IsKind(STANDARD_TYPE(StepRepr_MappedItem))) {
              continue;
            }
            for (Interface_EntityIterator of = graph().Sharings(item.Value()); of.More();
                 of.Next()) {
              reach(Handle(StepRepr_Representation)::DownCast(of.Value()));
            }
          }
        }
      }
    }
    return {};
  }

  // The solids and shells the file holds as triangles.
  uint32_t triangulated() const {
    return of_kind(STANDARD_TYPE(StepVisual_TessellatedSolid)) +
           of_kind(STANDARD_TYPE(StepVisual_TessellatedShell));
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

  template <typename T> Handle(T) entity(int place) const {
    return Handle(T)::DownCast(model()->Value(place));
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
  TopoDS_Shape result(int place) const { return result(model()->Value(place)); }

  // Transfers every root, a stated solid that `stand_ins` has taken as already come.
  void transfer(const std::map<int, TopoDS_Shape> &stand_ins) {
    for (const auto &[i, shape] : stand_ins) {
      process()->Bind(model()->Value(i), new TransferBRep_ShapeBinder(shape));
    }
    reader_->TransferRoots();
    shape_ = reader_->OneShape();
  }

  // Which stated solid each came from, by its geometry's address, looked up and never gone
  // through.
  void entities() {
    entity_of_.clear();
    for (const int i : stated_) {
      const TopoDS_Shape came = result(i);
      if (came.IsNull()) {
        continue;
      }
      for (TopExp_Explorer solid(came, TopAbs_SOLID); solid.More(); solid.Next()) {
        entity_of_.emplace(solid.Current().TShape().get(), i);
      }
    }
  }

  void walk(const TopoDS_Shape &shape, std::vector<Placed> &out) {
    if (shape.ShapeType() == TopAbs_SOLID) {
      const auto found = entity_of_.find(shape.TShape().get());
      Placed one;
      one.entity = found == entity_of_.end() ? 0 : found->second;
      if (failed_.count(one.entity) == 0) {
        one.solid = shape;
      }
      out.push_back(one);
    } else if (tally_.of(shape).solids > 0) {
      for (TopoDS_Iterator at(shape); at.More(); at.Next()) {
        walk(at.Value(), out);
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

  // Whether `context` gives its lengths a unit, and its angles one, as OCCT's reader finds
  // them (STEPControl_ActorRead::PrepareUnits).
  static std::pair<bool, bool> units_of(const Handle(StepRepr_RepresentationContext) & context) {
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
    if (units.IsNull() || units->Units().IsNull()) {
      return {false, false};
    }
    STEPConstruct_UnitContext read;
    read.ComputeFactors(units, StepData_Factors());
    // A unit OCCT doesn't know the size of has none, which is none either.
    return {read.LengthDone() && read.LengthFactor() > 0.,
            read.PlaneAngleDone() && read.PlaneAngleFactor() > 0.};
  }

  // The first entity whose reading takes an angle in the file's unit.
  int first_angle() const {
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      const Handle(Standard_Transient) &one = model()->Value(i);
      if (one->IsKind(STANDARD_TYPE(StepGeom_ConicalSurface)) ||
          one->IsKind(STANDARD_TYPE(StepGeom_RectangularTrimmedSurface))) {
        return i;
      }
      const auto cut = Handle(StepGeom_TrimmedCurve)::DownCast(one);
      if (!cut.IsNull() && !cut->BasisCurve().IsNull() &&
          (cut->BasisCurve()->IsKind(STANDARD_TYPE(StepGeom_Circle)) ||
           cut->BasisCurve()->IsKind(STANDARD_TYPE(StepGeom_Ellipse)))) {
        return i;
      }
    }
    return 0;
  }

  // Whether an operator gives all three axes, and they're left-handed.
  static bool mirrored(const Handle(StepGeom_CartesianTransformationOperator3d) & by) {
    auto axis = [](const Handle(StepGeom_Direction) & d) -> std::optional<gp_Vec> {
      if (d.IsNull() || d->DirectionRatios().IsNull() || d->NbDirectionRatios() < 3) {
        return {};
      }
      return gp_Vec(d->DirectionRatiosValue(1), d->DirectionRatiosValue(2),
                    d->DirectionRatiosValue(3));
    };
    const auto x = axis(by->Axis1()), y = axis(by->Axis2()), z = axis(by->Axis3());
    return x && y && z && x->Crossed(*y).Dot(*z) < 0.;
  }

  std::string_view bytes_;
  std::unique_ptr<STEPControl_Reader> reader_;
  // The entities that state a solid, by their places in the model.
  std::vector<int> stated_;
  // Those that didn't come as one solid, and what each came as.
  std::map<int, Counts> failed_;
  std::unordered_map<const TopoDS_TShape *, int> entity_of_;
  TopoDS_Shape shape_;
  Tally tally_;
};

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

// The largest tolerance of a face, an edge, or a vertex of `shape`.
inline double largest_tolerance(const TopoDS_Shape &shape) {
  double most = 0.;
  auto take = [&](double tolerance) {
    // One that isn't a number is the largest.
    if (!(tolerance <= most)) {
      most = tolerance;
    }
  };
  for (TopExp_Explorer at(shape, TopAbs_FACE); at.More(); at.Next()) {
    take(BRep_Tool::Tolerance(TopoDS::Face(at.Current())));
  }
  for (TopExp_Explorer at(shape, TopAbs_EDGE); at.More(); at.Next()) {
    take(BRep_Tool::Tolerance(TopoDS::Edge(at.Current())));
  }
  for (TopExp_Explorer at(shape, TopAbs_VERTEX); at.More(); at.Next()) {
    take(BRep_Tool::Tolerance(TopoDS::Vertex(at.Current())));
  }
  return most;
}

} // namespace silico_step
