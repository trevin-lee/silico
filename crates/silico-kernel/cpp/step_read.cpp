// The STEP worker's reader (docs/ports/step-import.md, *The worker*): step.h's StepReading
// over step_read.h's recipe.

#include "silico-kernel/cpp/step.h"
#include "silico-kernel/cpp/step_read.h"
#include "silico-kernel/src/bin/silico-step-worker.rs.h"

#include <Standard_OutOfRange.hxx>
#include <gp_Trsf.hxx>

#include <cstdint>
#include <map>
#include <memory>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

namespace silico {

namespace {
StepCounts of(const silico_step::Counts &counts) {
  return {counts.solids, counts.shells, counts.faces, counts.wires, counts.edges, counts.vertices};
}

// An entity's index as OCCT's calls take it.
int index_of(uint32_t index) { return static_cast<int>(index); }
uint32_t index_of(int index) { return static_cast<uint32_t>(index); }

rust::Vec<double> of(const std::vector<double> &numbers) {
  rust::Vec<double> all;
  for (const double one : numbers) {
    all.push_back(one);
  }
  return all;
}

StepDirection of(const silico_step::Ratios &given) {
  return {given.has_value(), of(given.value_or(std::vector<double>()))};
}

StepFrame of(const silico_step::Frame &one) {
  return {index_of(one.entity), of(one.origin), of(one.axis), of(one.reference)};
}

rust::Vec<StepBetween> of(const std::vector<silico_step::Between> &some) {
  rust::Vec<StepBetween> all;
  for (const silico_step::Between &one : some) {
    all.push_back({index_of(one.entity), index_of(one.first), index_of(one.second)});
  }
  return all;
}

StepWay way_of(silico_step::Way way) {
  switch (way) {
  case silico_step::Way::Within:
    return StepWay::Within;
  case silico_step::Way::Own:
    return StepWay::Own;
  case silico_step::Way::Placed:
    return StepWay::Placed;
  case silico_step::Way::Backwards:
    return StepWay::Backwards;
  case silico_step::Way::Nowhere:
    return StepWay::Nowhere;
  case silico_step::Way::Lost:
    return StepWay::Lost;
  case silico_step::Way::Untold:
    return StepWay::Untold;
  case silico_step::Way::Unsaid:
    return StepWay::Unsaid;
  }
  throw Standard_OutOfRange("a way that isn't one");
}

StepFate fate_of(silico_step::Fate fate) {
  switch (fate) {
  case silico_step::Fate::Shown:
    return StepFate::Shown;
  case silico_step::Fate::Left:
    return StepFate::Left;
  case silico_step::Fate::Bare:
    return StepFate::Bare;
  case silico_step::Fate::Tied:
    return StepFate::Tied;
  case silico_step::Fate::Passed:
    return StepFate::Passed;
  case silico_step::Fate::By:
    return StepFate::By;
  }
  throw Standard_OutOfRange("a fate that isn't one");
}

rust::Vec<uint32_t> of(const std::vector<int> &entities) {
  rust::Vec<uint32_t> all;
  for (const int one : entities) {
    all.push_back(index_of(one));
  }
  return all;
}

rust::Vec<StepNoted> of(const std::vector<std::pair<int, int>> &notes) {
  rust::Vec<StepNoted> all;
  for (const auto &[entity, nth] : notes) {
    all.push_back({index_of(entity), index_of(nth)});
  }
  return all;
}
} // namespace

StepReading::StepReading(rust::Slice<const uint8_t> file, uint64_t most)
    : reading_(std::make_unique<silico_step::Reading>(
          std::string_view(reinterpret_cast<const char *>(file.data()), file.size()), most)) {}

StepReading::~StepReading() = default;

bool StepReading::parsed() const { return reading_->parsed(); }

uint32_t StepReading::number(uint32_t index) const {
  return static_cast<uint32_t>(reading_->number(index_of(index)));
}

rust::Vec<uint32_t> StepReading::statements() const {
  rust::Vec<uint32_t> all;
  for (int index = 1; index <= reading_->count(); ++index) {
    all.push_back(static_cast<uint32_t>(reading_->number(index)));
  }
  return all;
}

rust::Vec<StepNoted> StepReading::noted() const { return of(reading_->noted()); }

rust::Vec<StepNoted> StepReading::noted_uses() { return of(reading_->noted_uses()); }

StepNote StepReading::note(StepNoted noted) const {
  const silico_step::Note note = reading_->note(index_of(noted.entity), index_of(noted.nth));
  return {index_of(note.entity), rust::String::lossy(note.kind), rust::String::lossy(note.sort),
          rust::String::lossy(note.said)};
}

StepFar StepReading::far_point(double limit) const {
  const silico_step::FarPoint far = reading_->far_point(limit);
  return {index_of(far.entity), far.value};
}

rust::Vec<uint32_t> StepReading::stated() const { return of(reading_->stated()); }

rust::Vec<StepLink> StepReading::links() const {
  rust::Vec<StepLink> all;
  for (const silico_step::Link &one : reading_->links()) {
    all.push_back({index_of(one.holder), index_of(one.held), way_of(one.way), index_of(one.by),
                   index_of(one.from), index_of(one.to), index_of(one.use)});
  }
  return all;
}

rust::Vec<StepUse> StepReading::uses() const {
  rust::Vec<StepUse> all;
  for (const silico_step::Use &one : reading_->uses()) {
    all.push_back(
        {index_of(one.entity), fate_of(one.fate), index_of(one.first), index_of(one.second)});
  }
  return all;
}

rust::Vec<StepBetween> StepReading::shared(rust::Slice<const uint32_t> representations) const {
  std::vector<int> all;
  for (const uint32_t one : representations) {
    all.push_back(index_of(one));
  }
  return of(reading_->shared(all));
}

rust::Vec<uint32_t> StepReading::roots() {
  rust::Vec<uint32_t> all;
  for (const int one : reading_->roots()) {
    all.push_back(index_of(one));
  }
  return all;
}

rust::Vec<StepFrame> StepReading::frames_in(uint32_t representation) {
  rust::Vec<StepFrame> all;
  for (const silico_step::Frame &one : reading_->frames_in(index_of(representation))) {
    all.push_back(of(one));
  }
  return all;
}

StepPlacement StepReading::placement(uint32_t by, uint32_t from, uint32_t to) {
  const silico_step::Placement placement =
      reading_->placement(index_of(by), index_of(from), index_of(to));
  StepPlacement out;
  for (const silico_step::Frame &one : placement.frames) {
    out.frames.push_back(of(one));
  }
  if (const auto &with = placement.with) {
    StepOperator one{index_of(with->entity), of(with->origin), with->scale, {}};
    for (const silico_step::Ratios &axis : with->axes) {
      one.axes.push_back(of(axis));
    }
    out.operators.push_back(std::move(one));
  }
  return out;
}

rust::Vec<StepUnits> StepReading::units() const {
  rust::Vec<StepUnits> all;
  for (const silico_step::Units &one : reading_->units()) {
    all.push_back({index_of(one.representation), one.length, one.angle, one.length_is_clear,
                   one.angle_is_clear});
  }
  return all;
}

uint32_t StepReading::angle_in(uint32_t entity) {
  return index_of(reading_->angle_in(index_of(entity)));
}

bool StepReading::transfer(uint64_t most) {
  const bool numbered = reading_->transfer(most);
  if (reading_->counts().solids > most) {
    return numbered;
  }
  placed_ = reading_->placed();
  // One shape for each solid the file states, and for each OCCT made of something else: a
  // solid that failed is told by its entity, another by its geometry, looked up by address
  // and never gone through.
  std::map<std::tuple<int, const TopoDS_TShape *, int>, uint32_t> known;
  for (uint32_t n = 0; n < placed_.size(); ++n) {
    const silico_step::Placed &one = placed_[n];
    const auto key = one.solid.IsNull()
                         ? std::make_tuple(one.entity, static_cast<const TopoDS_TShape *>(nullptr), 0)
                         : std::make_tuple(one.entity,
                                           static_cast<const TopoDS_TShape *>(one.solid.TShape().get()),
                                           static_cast<int>(one.solid.Orientation()));
    const auto [at, is_new] = known.emplace(key, static_cast<uint32_t>(first_.size()));
    if (is_new) {
      first_.push_back(n);
    }
    shape_of_.push_back(at->second);
  }
  return numbered;
}

StepCounts StepReading::counts() const { return of(reading_->counts()); }

const silico_step::Placed &StepReading::first(uint32_t shape) const {
  return placed_.at(first_.at(shape));
}

const TopoDS_Shape &StepReading::sound(uint32_t shape) const {
  const TopoDS_Shape &solid = first(shape).solid;
  if (solid.IsNull()) {
    throw Standard_OutOfRange("that solid didn't come as one");
  }
  return solid;
}

uint32_t StepReading::shapes() const { return static_cast<uint32_t>(first_.size()); }

uint32_t StepReading::entity(uint32_t shape) const { return index_of(first(shape).entity); }

bool StepReading::came(uint32_t shape) const { return !first(shape).solid.IsNull(); }

StepCounts StepReading::came_as(uint32_t shape) const {
  return of(reading_->came_as(first(shape).entity));
}

StepProduct StepReading::product(uint32_t shape) const {
  // As the file's bytes give them: what isn't UTF-8 replaced, never a reason to stop.
  const silico_step::Product product = reading_->product(first(shape).entity);
  return {rust::String::lossy(product.name), rust::String::lossy(product.id)};
}

bool StepReading::closed(uint32_t shape) const { return silico_step::closed(sound(shape)); }

std::unique_ptr<std::string> StepReading::brep(uint32_t shape, bool settled) const {
  const TopoDS_Shape solid = sound(shape).Located(TopLoc_Location());
  return std::make_unique<std::string>(brep_bytes(settled ? silico_step::settled(solid) : solid));
}

uint32_t StepReading::solids() const { return static_cast<uint32_t>(placed_.size()); }

uint32_t StepReading::shape_of(uint32_t solid) const { return shape_of_.at(solid); }

StepPlaced StepReading::place(uint32_t solid) const {
  const gp_Trsf by = placed_.at(solid).at.Transformation();
  StepPlaced out{};
  for (int row = 1; row <= 3; ++row) {
    for (int column = 1; column <= 4; ++column) {
      out.rows[static_cast<size_t>(4 * (row - 1) + column - 1)] = by.Value(row, column);
    }
  }
  return out;
}

std::unique_ptr<std::string> StepReading::brep_there(uint32_t solid) const {
  return std::make_unique<std::string>(
      brep_bytes(sound(shape_of(solid)).Located(placed_.at(solid).at)));
}

rust::Vec<uint32_t> StepReading::unread() const { return of(reading_->unread()); }

uint32_t StepReading::triangulated() const { return reading_->triangulated(); }

uint32_t StepReading::other_files() const { return reading_->other_files(); }

std::unique_ptr<StepReading> step_reading(rust::Slice<const uint8_t> file, uint64_t most) {
  return std::make_unique<StepReading>(file, most);
}

bool is_short_name(rust::Str kind) { return silico_step::is_short_name(std::string(kind)); }

} // namespace silico
