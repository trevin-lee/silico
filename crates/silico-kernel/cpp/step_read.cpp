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
#include <optional>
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
} // namespace

StepReading::StepReading(rust::Slice<const uint8_t> file)
    : reading_(std::make_unique<silico_step::Reading>(
          std::string_view(reinterpret_cast<const char *>(file.data()), file.size()))) {}

StepReading::~StepReading() = default;

bool StepReading::parsed() const { return reading_->parsed(); }

uint32_t StepReading::number(uint32_t index) const {
  return static_cast<uint32_t>(reading_->number(index_of(index)));
}

rust::Vec<StepNoted> StepReading::noted() const {
  rust::Vec<StepNoted> all;
  for (const auto &[entity, nth] : reading_->noted()) {
    all.push_back({index_of(entity), index_of(nth)});
  }
  return all;
}

StepNote StepReading::note(StepNoted noted) const {
  const silico_step::Note note = reading_->note(index_of(noted.entity), index_of(noted.nth));
  return {index_of(note.entity), rust::String::lossy(note.kind), rust::String::lossy(note.sort),
          rust::String::lossy(note.said)};
}

StepFar StepReading::far_point(double limit) const {
  const silico_step::FarPoint far = reading_->far_point(limit);
  return {index_of(far.entity), far.value};
}

rust::Vec<uint32_t> StepReading::stated() const {
  rust::Vec<uint32_t> all;
  for (const int one : reading_->stated()) {
    all.push_back(index_of(one));
  }
  return all;
}

rust::Vec<StepHold> StepReading::holds(uint64_t most) const {
  rust::Vec<StepHold> all;
  for (const auto &[holder, held] : reading_->holds(most)) {
    all.push_back({index_of(holder), index_of(held)});
  }
  return all;
}

uint32_t StepReading::placed_no_part() const { return index_of(reading_->placed_no_part()); }

rust::Vec<StepFrame> StepReading::frames() const {
  auto ratios = [](const std::optional<std::vector<double>> &given) {
    rust::Vec<double> all;
    for (const double ratio : given.value_or(std::vector<double>())) {
      all.push_back(ratio);
    }
    return all;
  };
  rust::Vec<StepFrame> all;
  for (const silico_step::Frame &one : reading_->frames()) {
    all.push_back({index_of(one.entity), one.axis.has_value(), ratios(one.axis),
                   one.reference.has_value(), ratios(one.reference)});
  }
  return all;
}

rust::Vec<StepUnits> StepReading::units() const {
  rust::Vec<StepUnits> all;
  for (const silico_step::Units &one : reading_->units()) {
    all.push_back({index_of(one.representation), one.length, one.angle, one.places});
  }
  return all;
}

uint32_t StepReading::angle_in(uint32_t representation) {
  return index_of(reading_->angle_in(index_of(representation)));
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

rust::Vec<StepOperator> StepReading::operators() const {
  rust::Vec<StepOperator> all;
  for (const silico_step::Operator &one : reading_->operators()) {
    StepOperator out{index_of(one.entity), one.unmade, one.scale, {}, {}, one.solids, one.leaves};
    for (size_t k = 0; k < one.axes.size(); ++k) {
      if (const auto &axis = one.axes[k]) {
        out.given[k] = true;
        out.axes[3 * k] = axis->X();
        out.axes[3 * k + 1] = axis->Y();
        out.axes[3 * k + 2] = axis->Z();
      }
    }
    all.push_back(out);
  }
  return all;
}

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

uint64_t StepReading::unplaced() const { return reading_->unplaced(placed_); }

uint32_t StepReading::triangulated() const { return reading_->triangulated(); }

uint32_t StepReading::other_files() const { return reading_->other_files(); }

std::unique_ptr<StepReading> step_reading(rust::Slice<const uint8_t> file) {
  return std::make_unique<StepReading>(file);
}

} // namespace silico
