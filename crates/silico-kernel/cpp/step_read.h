// A STEP file read to its solids by OCCT's plain reader (docs/ports/step-import.md, *The
// worker*): used by the STEP worker (step_read.cpp) and by the stress test
// (tests/determinism/stress.cpp), so both read by one recipe. It gives facts; what a file is
// refused for is decided from them by the worker (silico-protocol's step_file.rs).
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
#include <STEPConstruct_UnitContext.hxx>
#include <STEPControl_Reader.hxx>
#include <ShapeFix.hxx>
#include <ShapeProcess.hxx>
#include <Standard_Failure.hxx>
#include <StepBasic_DocumentFile.hxx>
#include <StepBasic_MeasureWithUnit.hxx>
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
#include <StepRepr_MechanicalDesignAndDraughtingRelationship.hxx>
#include <StepRepr_ProductDefinitionShape.hxx>
#include <StepRepr_ShapeRepresentationRelationship.hxx>
#include <StepRepr_ShapeRepresentationRelationshipWithTransformation.hxx>
#include <StepShape_ContextDependentShapeRepresentation.hxx>
#include <StepShape_ShapeDefinitionRepresentation.hxx>
#include <StepShape_SolidModel.hxx>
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
#include <gp_XYZ.hxx>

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

// An entity that isn't written as its kind is, and what of it OCCT couldn't take; each entity
// here and below by its index in the model, 0 for none.
struct Unread {
  int entity = 0;
  std::string what;
};

// A point with a coordinate past a limit.
struct FarPoint {
  int entity = 0;
  double value = 0;
};

// The units a representation's numbers are read in: a length's in millimetres and an angle's
// in radians, 0 for one its context doesn't give. `places` says it states where a part goes.
struct Units {
  int representation = 0;
  double length = 0, angle = 0;
  bool places = false;
};

// A placement by an operator, which can scale and mirror: its scale, its axes, each where
// it's given, and the solids that came of what it places.
struct Operator {
  int entity = 0;
  double scale = 1;
  std::array<std::optional<gp_XYZ>, 3> axes;
  uint64_t solids = 0;
};

// What a file calls a product.
struct Product {
  std::string name, id;
};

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

  // The number the file knows an entity by (#214 is 214).
  int number(int index) const { return model()->IdentLabel(model()->Value(index)); }

  // ---- Before the transfer ----

  // The first piece of geometry or topology, or measured unit, that isn't written as its kind
  // is. OCCT notes it and goes on, with nothing where a reference was, and where a number
  // was whatever the memory held. A name that isn't text, or a whole number written as another,
  // leaves it what it needs.
  Unread unread() const {
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      const Handle(Standard_Transient) one = model()->Value(i);
      if (!is_shape(one) && !one->IsKind(STANDARD_TYPE(StepBasic_MeasureWithUnit))) {
        continue;
      }
      const Handle(Interface_Check) check = model()->Check(i, true);
      for (int k = 1; k <= check->NbFails(); ++k) {
        const std::string_view fault = check->CFail(k, false);
        if (!ends(fault, " not a quoted String") && !ends(fault, " was rounded")) {
          return {i, check->CFail(k, true)};
        }
      }
    }
    return {};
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

  // What holds what, each by its index in the model, as OCCT goes from one to the other
  // (STEPControl_ActorRead): a product to the ones its assembly places and to its shape's
  // representations, those a relationship ties to its own among them; and a representation
  // to the ones its mapped items map, and to its solids.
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
        // OCCT places the part whose representation the use's relationship names, whatever
        // part the use does.
        const auto part = placed_by(use);
        if (part != use->RelatedProductDefinition()) {
          add(use->RelatingProductDefinition(), part);
        }
      } else if (const auto shape = entity<StepShape_ShapeDefinitionRepresentation>(i);
                 !shape.IsNull()) {
        const auto part = product_of(shape);
        const auto rep = shape->UsedRepresentation();
        add(part, rep);
        if (part.IsNull() || rep.IsNull()) {
          continue;
        }
        for (Interface_EntityIterator by = graph().Sharings(rep); by.More(); by.Next()) {
          const auto tie = Handle(StepRepr_RepresentationRelationship)::DownCast(by.Value());
          if (!tie.IsNull() &&
              (tie->DynamicType() == STANDARD_TYPE(StepRepr_ShapeRepresentationRelationship) ||
               tie->DynamicType() ==
                   STANDARD_TYPE(StepRepr_MechanicalDesignAndDraughtingRelationship))) {
            add(part, tie->Rep1() == rep ? tie->Rep2() : tie->Rep1());
          }
        }
      } else if (const auto rep = entity<StepRepr_Representation>(i);
                 !rep.IsNull() && !rep->Items().IsNull()) {
        for (int k = 1; k <= rep->NbItems(); ++k) {
          const auto item = rep->ItemsValue(k);
          if (item.IsNull()) {
            continue;
          }
          if (const auto map = Handle(StepRepr_MappedItem)::DownCast(item); !map.IsNull()) {
            if (!map->MappingSource().IsNull()) {
              add(rep, map->MappingSource()->MappedRepresentation());
            }
          } else if (item->IsKind(STANDARD_TYPE(StepShape_SolidModel))) {
            add(rep, item);
          }
        }
      }
    }
    return all;
  }

  // The units of each representation that holds a solid or a mapped item, and of each two a
  // placement ties. By the context's unit entities, as the reader takes them, never by a
  // unit's name.
  std::vector<Units> units() const {
    std::set<int> places;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      if (const auto tie =
              entity<StepRepr_ShapeRepresentationRelationshipWithTransformation>(i);
          !tie.IsNull()) {
        for (const auto &rep : {tie->Rep1(), tie->Rep2()}) {
          if (!rep.IsNull()) {
            places.insert(model()->Number(rep));
          }
        }
      }
    }
    std::vector<Units> all;
    std::unordered_map<const Standard_Transient *, std::pair<double, double>> by_context;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      const auto rep = entity<StepRepr_Representation>(i);
      if (rep.IsNull() || !(places.count(i) != 0 || holds_solids(rep))) {
        continue;
      }
      const auto context = rep->ContextOfItems();
      auto found = by_context.find(context.get());
      if (found == by_context.end()) {
        found = by_context.emplace(context.get(), units_of(context)).first;
      }
      all.push_back({i, found->second.first, found->second.second, places.count(i) != 0});
    }
    return all;
  }

  // The first entity that takes an angle in the file's unit when a representation's items are
  // read, or 0: a cone, or a circle, an ellipse, or a surface cut at a parameter. What it goes
  // through without finding one isn't gone through again for another representation.
  int angle_in(int representation) {
    const auto rep = entity<StepRepr_Representation>(representation);
    std::vector<int> next;
    auto reach = [&](const Handle(Standard_Transient) & one) {
      if (!one.IsNull() && !one->IsKind(STANDARD_TYPE(StepRepr_Representation)) &&
          !one->IsKind(STANDARD_TYPE(StepRepr_RepresentationMap))) {
        next.push_back(model()->Number(one));
      }
    };
    if (!rep.IsNull() && !rep->Items().IsNull()) {
      for (int k = 1; k <= rep->NbItems(); ++k) {
        reach(rep->ItemsValue(k));
      }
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

  // Each placement by an operator: OCCT takes the operator's axes and origin and neither its
  // scale nor its hand.
  std::vector<Operator> operators() {
    std::vector<Operator> all;
    for (int i = 1; i <= model()->NbEntities(); ++i) {
      Handle(StepGeom_CartesianTransformationOperator3d) by;
      uint64_t solids = 0;
      if (const auto item = entity<StepRepr_MappedItem>(i); !item.IsNull()) {
        by = Handle(StepGeom_CartesianTransformationOperator3d)::DownCast(item->MappingTarget());
        solids = tally_.of(result(i)).solids;
      } else if (const auto tie =
                     entity<StepRepr_ShapeRepresentationRelationshipWithTransformation>(i);
                 !tie.IsNull()) {
        by = Handle(StepGeom_CartesianTransformationOperator3d)::DownCast(
            tie->TransformationOperator().Value());
        // By itself, or for the assembly's use of a part it's the shape of.
        solids = tally_.of(result(i)).solids;
        for (Interface_EntityIterator of = graph().Sharings(tie); of.More(); of.Next()) {
          if (const auto use = use_of(of.Value()); !use.IsNull()) {
            solids = Counts::sum(solids, tally_.of(result(use)).solids);
          }
        }
      }
      if (by.IsNull()) {
        continue;
      }
      all.push_back({i,
                     by->HasScale() ? by->Scale() : 1.,
                     {axis(by->Axis1()), axis(by->Axis2()), axis(by->Axis3())},
                     solids});
    }
    return all;
  }

  // Solids the file states that came to no place, `placed` being every one that did: those in
  // no product or representation that was read, those of a kind OCCT doesn't read alone, and
  // those of a product an assembly uses but doesn't place, once for each such use.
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

  // The name and id of the product a stated solid is in, as the file's bytes give them (UTF-8
  // where the file keeps to the standard); empty if it's in none.
  Product product(int entity) const {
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
            definition->Formation()->OfProduct().IsNull()) {
          continue;
        }
        const auto product = definition->Formation()->OfProduct();
        return {text(product->Name()), text(product->Id())};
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

  // Whether `one` is a piece of geometry or topology: a point, a direction, a curve, a surface,
  // a placement, an edge, a face, or a solid. What's drawn of a part, a note or its style, isn't.
  static bool is_shape(const Handle(Standard_Transient) & one) {
    const std::string_view kind = one->DynamicType()->Name();
    return one->IsKind(STANDARD_TYPE(StepRepr_RepresentationItem)) &&
           (kind.rfind("StepGeom_", 0) == 0 || kind.rfind("StepShape_", 0) == 0);
  }

  static bool ends(std::string_view text, std::string_view with) {
    return text.size() >= with.size() && text.substr(text.size() - with.size()) == with;
  }

  static bool is_triangles(const Handle(Standard_Transient) & one) {
    return one->IsKind(STANDARD_TYPE(StepVisual_TessellatedSolid)) ||
           one->IsKind(STANDARD_TYPE(StepVisual_TessellatedShell));
  }

  static bool holds_solids(const Handle(StepRepr_Representation) & rep) {
    if (rep->Items().IsNull()) {
      return false;
    }
    for (int k = 1; k <= rep->NbItems(); ++k) {
      const auto item = rep->ItemsValue(k);
      if (!item.IsNull() && (item->IsKind(STANDARD_TYPE(StepShape_SolidModel)) ||
                             item->IsKind(STANDARD_TYPE(StepRepr_MappedItem)))) {
        return true;
      }
    }
    return false;
  }

  // The product whose shape a definition says a representation is.
  static Handle(StepBasic_ProductDefinition) product_of(
      const Handle(StepShape_ShapeDefinitionRepresentation) & shape) {
    const auto property = shape->Definition().PropertyDefinition();
    return property.IsNull() ? Handle(StepBasic_ProductDefinition)()
                             : property->Definition().ProductDefinition();
  }

  // The first product whose shape `rep` is.
  Handle(StepBasic_ProductDefinition) product_of(const Handle(StepRepr_Representation) & rep) const {
    for (Interface_EntityIterator by = graph().Sharings(rep); by.More(); by.Next()) {
      const auto shape = Handle(StepShape_ShapeDefinitionRepresentation)::DownCast(by.Value());
      if (shape.IsNull() || shape->UsedRepresentation() != rep) {
        continue;
      }
      if (const auto part = product_of(shape); !part.IsNull()) {
        return part;
      }
    }
    return {};
  }

  // The use of a part whose place `one` states, if it states one.
  static Handle(StepRepr_NextAssemblyUsageOccurrence) use_of(
      const Handle(Standard_Transient) & one) {
    const auto states = Handle(StepShape_ContextDependentShapeRepresentation)::DownCast(one);
    if (states.IsNull() || states->RepresentedProductRelation().IsNull()) {
      return {};
    }
    return Handle(StepRepr_NextAssemblyUsageOccurrence)::DownCast(
        states->RepresentedProductRelation()->Definition().ProductDefinitionRelationship());
  }

  // The part OCCT places for `use`: the one whose shape is the first representation its
  // relationship ties, or the second where the two are given the other way round
  // (STEPConstruct_Assembly::CheckSRRReversesNAUO).
  Handle(StepBasic_ProductDefinition) placed_by(
      const Handle(StepRepr_NextAssemblyUsageOccurrence) & use) const {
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
        const auto tie = states->RepresentationRelation();
        if (tie->Rep1().IsNull() || tie->Rep2().IsNull()) {
          continue;
        }
        const auto first = product_of(tie->Rep1()), second = product_of(tie->Rep2());
        const bool reversed = second == use->RelatedProductDefinition() &&
                              first == use->RelatingProductDefinition() && first != second;
        if (const auto part = reversed ? second : first; !part.IsNull()) {
          return part;
        }
      }
    }
    return {};
  }

  // The size `context` gives a length in millimetres and an angle in radians, as OCCT's
  // reader finds them (STEPControl_ActorRead::PrepareUnits), 0 for one it doesn't give.
  static std::pair<double, double> units_of(const Handle(StepRepr_RepresentationContext) &
                                            context) {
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
      return {0., 0.};
    }
    STEPConstruct_UnitContext read;
    read.ComputeFactors(units, StepData_Factors());
    return {read.LengthDone() ? read.LengthFactor() : 0.,
            read.PlaneAngleDone() ? read.PlaneAngleFactor() : 0.};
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

  static std::optional<gp_XYZ> axis(const Handle(StepGeom_Direction) & given) {
    if (given.IsNull() || given->DirectionRatios().IsNull() || given->NbDirectionRatios() < 3) {
      return {};
    }
    return gp_XYZ(given->DirectionRatiosValue(1), given->DirectionRatiosValue(2),
                  given->DirectionRatiosValue(3));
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
