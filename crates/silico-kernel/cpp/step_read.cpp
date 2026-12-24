// The STEP worker's reader (docs/ports/step-import.md, *The worker*): step.h's StepReading
// over step_read.h's recipe.

#include "silico-kernel/cpp/step.h"
#include "silico-kernel/cpp/step_read.h"
#include "silico-kernel/src/bin/silico-step-worker.rs.h"

#include <BinTools.hxx>
#include <BinTools_FormatVersion.hxx>
#include <Standard_OutOfRange.hxx>

#include <cstdint>
#include <memory>
#include <sstream>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace silico {

namespace {
StepCounts of(const silico_step::Counts &counts) {
  return {counts.solids, counts.shells, counts.faces, counts.wires, counts.edges, counts.vertices};
}

const TopoDS_Shape &solid_of(const std::vector<silico_step::Placed> &placed, uint32_t solid) {
  const TopoDS_Shape &shape = placed.at(solid).solid;
  if (shape.IsNull()) {
    throw Standard_OutOfRange("that solid didn't come as one");
  }
  return shape;
}
} // namespace

StepReading::StepReading(rust::Slice<const uint8_t> file)
    : reading_(std::make_unique<silico_step::Reading>(
          std::string_view(reinterpret_cast<const char *>(file.data()), file.size()))) {}

StepReading::~StepReading() = default;

bool StepReading::parsed() const { return reading_->parsed(); }

uint32_t StepReading::label(uint32_t entity) const {
  return static_cast<uint32_t>(reading_->label(static_cast<int>(entity)));
}

StepFar StepReading::far_point(double limit) const {
  const silico_step::FarPoint far = reading_->far_point(limit);
  return {static_cast<uint32_t>(far.entity), far.value};
}

rust::Vec<StepHold> StepReading::holds() const {
  rust::Vec<StepHold> all;
  for (const auto &[holder, held] : reading_->holds()) {
    all.push_back({static_cast<uint32_t>(holder), static_cast<uint32_t>(held)});
  }
  return all;
}

StepNoUnit StepReading::no_unit() const {
  const silico_step::NoUnit none = reading_->no_unit();
  return {static_cast<uint32_t>(none.length), static_cast<uint32_t>(none.angle),
          static_cast<uint32_t>(none.angle_stated)};
}

bool StepReading::transfer(uint64_t most) {
  const bool numbered = reading_->transfer(most);
  if (reading_->counts().solids <= most) {
    placed_ = reading_->placed();
  }
  return numbered;
}

StepCounts StepReading::counts() const { return of(reading_->counts()); }

StepRescaled StepReading::rescaled() const {
  const silico_step::Rescaled by = reading_->rescaled();
  return {static_cast<uint32_t>(by.entity), by.scale, by.mirrors};
}

uint32_t StepReading::solids() const { return static_cast<uint32_t>(placed_.size()); }

uint32_t StepReading::entity(uint32_t solid) const {
  return static_cast<uint32_t>(placed_.at(solid).entity);
}

bool StepReading::came(uint32_t solid) const { return !placed_.at(solid).solid.IsNull(); }

StepCounts StepReading::came_as(uint32_t entity) const {
  return of(reading_->came_as(static_cast<int>(entity)));
}

rust::String StepReading::product(uint32_t entity) const {
  // As the file's bytes give it: what isn't UTF-8 replaced, never a reason to stop.
  return rust::String::lossy(reading_->product(static_cast<int>(entity)));
}

std::unique_ptr<std::string> StepReading::brep(uint32_t solid) const {
  // Written as the kernel's bridge writes one (bridge.cpp, brep_bytes): no triangles.
  std::ostringstream out(std::ios::binary);
  BinTools::Write(solid_of(placed_, solid), out, false, false, BinTools_FormatVersion_CURRENT);
  if (!out) {
    throw Standard_Failure("writing the B-rep failed");
  }
  return std::make_unique<std::string>(std::move(out).str());
}

bool StepReading::closed(uint32_t solid) const {
  return silico_step::closed(solid_of(placed_, solid));
}

double StepReading::tolerance(uint32_t solid) const {
  return silico_step::largest_tolerance(solid_of(placed_, solid));
}

uint64_t StepReading::unplaced() const { return reading_->unplaced(placed_); }

uint32_t StepReading::triangulated() const { return reading_->triangulated(); }

uint32_t StepReading::other_files() const { return reading_->other_files(); }

std::unique_ptr<StepReading> step_reading(rust::Slice<const uint8_t> file) {
  return std::make_unique<StepReading>(file);
}

} // namespace silico
