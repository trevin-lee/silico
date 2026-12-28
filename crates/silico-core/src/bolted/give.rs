//! How much a screw stretches and the plates it clamps are squeezed, per newton (the study's
//! rows 2 and 3, VDI 2230's formulas as ECSS-E-HB-32-23A has them in 7.5 and 7.6), and how
//! much further than the screw the plates grow as they warm (row 12).

use std::f64::consts::PI;

use crate::document::Length;

use super::{End, Form, Joint, Key, Known, Missing, Needs, Part, Screw, both, disc, given, mm};

/// One layer of what's clamped: a washer or a plate.
pub(super) struct Layer {
    pub part: Part,
    pub thickness: Length,
    pub hole: Length,
    pub elastic_modulus: Option<f64>,
    pub thermal_expansion: Option<f64>,
}

/// What's clamped, from the head.
pub(super) fn layers(joint: &Joint) -> Vec<Layer> {
    let washer = |part, washer: &super::Washer| Layer {
        part,
        thickness: washer.thickness,
        hole: washer.inner_diameter,
        elastic_modulus: washer.elastic_modulus,
        thermal_expansion: washer.thermal_expansion,
    };
    let head = joint
        .head_washer
        .iter()
        .map(|w| washer(Part::HeadWasher, w));
    let plates = joint.plates.iter().enumerate().map(|(i, plate)| Layer {
        part: Part::Plate(i),
        thickness: plate.thickness,
        hole: plate.hole,
        elastic_modulus: plate.elastic_modulus,
        thermal_expansion: plate.thermal_expansion,
    });
    let nut = match &joint.end {
        End::Tapped { .. } => None,
        End::Nut { washer, .. } => washer.as_ref(),
    };
    let nut = nut.map(|w| washer(Part::NutWasher, w));
    head.chain(plates).chain(nut).collect()
}

/// The grip: how thick the layers are together, in whole nanometres.
pub(super) fn grip(layers: &[Layer]) -> i128 {
    layers.iter().map(|l| i128::from(l.thickness.nm())).sum()
}

/// The values' sum, in their order, or everything any of them needs.
fn sum(values: impl Iterator<Item = Known>) -> Known {
    let mut sum = 0.0;
    let mut needs = Needs::new();
    for value in values {
        match value {
            Ok(value) => sum += value,
            Err(missing) => needs.extend(missing),
        }
    }
    if needs.is_empty() {
        Ok(sum)
    } else {
        Err(needs)
    }
}

/// How much the screw stretches over `grip`, mm/N: its cylinder head as 0.4 of a diameter
/// of a bar as thick as its shank, its shank, its free thread as a bar as thick as its root,
/// and, where the two threads meet, half a diameter more of that and, of what it turns into,
/// 0.4 of a diameter of a nut or 0.33 of a tapped plate.
pub(super) fn screw(joint: &Joint, form: &Form, grip: i128) -> Known {
    let screw = &joint.screw;
    let (part, elastic_modulus, meeting) = match joint.end {
        End::Tapped {
            elastic_modulus, ..
        } => (Part::TappedPlate, elastic_modulus, 0.33),
        End::Nut {
            elastic_modulus, ..
        } => (Part::Nut, elastic_modulus, 0.4),
    };
    let (bar, root) = (disc(form.nominal_diameter), disc(form.root_diameter));
    let shank = i128::from(screw.shank.nm());
    let own = 0.4 * form.nominal_diameter / bar
        + mm(shank) / bar
        + mm(grip - shank) / root
        + 0.5 * form.nominal_diameter / root;
    let moduli = both(
        &given(screw.elastic_modulus, Part::Screw, Key::ElasticModulus),
        &given(elastic_modulus, part, Key::ElasticModulus),
    );
    moduli.map(|(screw, end)| own / screw + meeting * form.nominal_diameter / bar / end)
}

/// The space the force spreads through in the plates: from `start` across at a head or nut,
/// `slope` wider a side for each millimetre on its way, to `width` across and no wider.
pub(super) struct Cone {
    pub start: Length,
    /// Never less than `start`.
    pub width: Length,
    /// Above 0 where the width is more than the start; else never read.
    pub slope: f64,
}

impl Cone {
    /// Row 3's: how fast it spreads is VDI's fit, by the grip and by the width there is,
    /// each over the start. The fit is for a force with room to spread: with none, or over a
    /// way so short that the fit has it narrow, the force goes straight.
    pub(super) fn vdi(grip: i128, start: Length, width: Length, two: bool) -> Self {
        let start = start.min(width);
        let across = start.nm() as f64;
        let x = grip as f64 / across;
        let y = width.nm() as f64 / across;
        let slope = if two {
            0.362 + 0.032 * libm::log(x / 2.0) + 0.153 * libm::log(y)
        } else {
            0.348 + 0.013 * libm::log(x) + 0.193 * libm::log(y)
        };
        Cone {
            start,
            width: if slope > 0.0 { width } else { start },
            slope,
        }
    }

    /// How much a layer is squeezed that runs from `from` to `to`, in half nanometres from
    /// the start: by a cone while the force spreads, then by a sleeve.
    fn squeezes(&self, layer: &Layer, from: i128, to: i128) -> Known {
        let hole = layer.hole;
        let less = |a: Length, b: Length| mm(i128::from(a.nm()) - i128::from(b.nm()));
        let more = |a: Length, b: Length| mm(i128::from(a.nm()) + i128::from(b.nm()));
        let halves = |x: i128| x as f64 / 2e6;
        let widens = |over: f64| 2.0 * self.slope * over;
        // How far it goes before it's as wide as the plates.
        let full = if self.width > self.start {
            less(self.width, self.start) / (2.0 * self.slope)
        } else {
            0.0
        };
        let (near, far) = (halves(from), halves(to));

        let elastic_modulus = given(layer.elastic_modulus, layer.part, Key::ElasticModulus);
        // The force's width as it comes to the layer, less the hole's: it only widens.
        let (across, wider) = if near < full {
            (self.start, widens(near))
        } else {
            (self.width, 0.0)
        };
        let bears = less(across, hole) + wider;
        if bears <= 0.0 {
            let mut needs = elastic_modulus.err().unwrap_or_default();
            needs.insert(Missing::Reach {
                part: layer.part,
                width: Length::from_nm(across.nm() + (wider * 1e6).round() as i64),
            });
            return Err(needs);
        }
        // Each per unit of modulus. The study's ln[(a + h)(b − h)/((a − h)(b + h))], from a
        // to b across, is ln[1 + 2h(b − a)/((a − h)(b + h))], which a thin layer doesn't
        // round away.
        let cone = if near < full {
            let till = far.min(full);
            let length = if far <= full {
                halves(to - from)
            } else {
                full - near
            };
            let ends = bears * (more(self.start, hole) + widens(till));
            let spread = libm::log1p(2.0 * hole.mm() * widens(length) / ends);
            spread / (PI * hole.mm() * self.slope)
        } else {
            0.0
        };
        let sleeve = if far > full {
            let length = if near >= full {
                halves(to - from)
            } else {
                far - full
            };
            4.0 * length / (PI * (less(self.width, hole) * more(self.width, hole)))
        } else {
            0.0
        };
        elastic_modulus.map(|modulus| (cone + sleeve) / modulus)
    }

    /// How much `layers` are squeezed, in the order the force comes to them, as far as
    /// `end`, in half nanometres.
    fn squeezes_to<'a>(&self, layers: impl Iterator<Item = &'a Layer>, end: i128) -> Known {
        let mut from = 0;
        sum(layers.map_while(|layer| {
            let to = (from + 2 * i128::from(layer.thickness.nm())).min(end);
            let squeezed = (from < end).then(|| self.squeezes(layer, from, to));
            from = to;
            squeezed
        }))
    }

    /// How much `layers` are squeezed by a force that spreads from both ends and is widest
    /// halfway, or from the head alone.
    pub(super) fn gives(&self, layers: &[Layer], two: bool) -> Known {
        // In half nanometres, so half of it is whole.
        let whole = 2 * grip(layers);
        if two {
            let head = self.squeezes_to(layers.iter(), whole / 2);
            let nut = self.squeezes_to(layers.iter().rev(), whole / 2);
            sum([head, nut].into_iter())
        } else {
            self.squeezes_to(layers.iter(), whole)
        }
    }
}

/// How much what's clamped is squeezed, mm/N, the force starting `start` across: at both
/// ends where there's a `nut`, and at the head alone where a plate is tapped.
pub(super) fn plates(layers: &[Layer], start: Length, width: Length, nut: bool) -> Known {
    Cone::vdi(grip(layers), start, width, nut).gives(layers, nut)
}

/// How much further than the screw the layers grow, mm for each kelvin: each layer by how
/// much more than the screw it expands, so a joint of one metal grows by exactly nothing.
pub(super) fn growth(layers: &[Layer], screw: &Screw) -> Known {
    let of_screw = given(screw.thermal_expansion, Part::Screw, Key::ThermalExpansion);
    sum(layers.iter().map(|layer| {
        let of_layer = given(layer.thermal_expansion, layer.part, Key::ThermalExpansion);
        both(&of_layer, &of_screw).map(|(layer_expands, screw_expands)| {
            (layer_expands - screw_expands) / 1e6 * layer.thickness.mm()
        })
    }))
}
