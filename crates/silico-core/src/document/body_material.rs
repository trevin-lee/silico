//! What each body of a document is made of (docs/design/quantities-and-materials.md, section
//! 3.3): its own `material`, on the feature it starts at, or else the part's, or none. Read
//! from the text alone, down the `base` links as they're written, so what's suppressed says
//! nothing of it, and neither does what's built.

use super::pattern_gate::roots;
use super::{Document, Feature, FeatureId, FeatureIndex, MaterialId};

/// Where a body's material is set (docs/design/quantities-and-materials.md, section 3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialFrom {
    /// On the feature the body starts at: its own.
    Feature,
    /// On the document: the part's, which a body with none of its own has.
    Part,
}

impl MaterialFrom {
    /// Both, in the order the contract lists them.
    pub const ALL: [MaterialFrom; 2] = [MaterialFrom::Feature, MaterialFrom::Part];

    /// As a read writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            MaterialFrom::Feature => "feature",
            MaterialFrom::Part => "part",
        }
    }
}

/// The feature each solid's body starts at, and the material in force for it, worked out once
/// for a document the gate took: each question then costs a look-up, not a walk down a chain.
pub(crate) struct BodyMaterials<'a> {
    document: &'a Document,
    index: FeatureIndex,
    /// By place in the timeline: the place of the feature its chain starts at.
    starts: Vec<usize>,
}

impl<'a> BodyMaterials<'a> {
    pub(crate) fn of(document: &'a Document) -> Self {
        let index = FeatureIndex::new(document.features.iter().map(|feature| &feature.id));
        let starts = roots(&document.features, &|id| place(document, &index, id));
        BodyMaterials {
            document,
            index,
            starts,
        }
    }

    /// The feature the body that `id`'s solid is of starts at, `id` itself where it has no
    /// `base`; none for a feature the document hasn't.
    pub(crate) fn start(&self, id: &FeatureId) -> Option<&'a Feature> {
        let start = self.starts.get(place(self.document, &self.index, id)?)?;
        self.document.features.get(*start)
    }

    /// The material in force for `id`'s solid: its body's own, or else the part's, or none.
    pub(crate) fn in_force(&self, id: &FeatureId) -> Option<&'a MaterialId> {
        self.in_force_from(id).map(|(material, _)| material)
    }

    /// As [`in_force`](Self::in_force), with where it's set.
    pub(crate) fn in_force_from(&self, id: &FeatureId) -> Option<(&'a MaterialId, MaterialFrom)> {
        let own = self.start(id)?.material.as_ref();
        own.map(|material| (material, MaterialFrom::Feature))
            .or_else(|| {
                let part = self.document.material.as_ref();
                part.map(|material| (material, MaterialFrom::Part))
            })
    }
}

/// The place of the feature `id` in `document`, by its `index`.
fn place(document: &Document, index: &FeatureIndex, id: &FeatureId) -> Option<usize> {
    index.get(id, |at| {
        document.features.get(at).map(|feature| &feature.id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part of steel, and one body of it that's aluminium: a block (a pad), drilled, then
    /// cut by a sphere left to the part's; and a cylinder of the part's, on its own.
    const PART: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11,
      "materials": [{"id": "a6082t05", "name": "EN AW-6082-T6"}, {"id": "s355j216", "name": "S355J2"}],
      "material": "s355j216",
      "features": [
        {"id": "s0000001", "type": "sketch", "v": 1, "name": "Outline", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}], "lines": [], "circles": [{"id": "ca000001", "center": "pa000001", "radius": 20, "construction": false}], "arcs": [], "constraints": []},
        {"id": "p0000001", "type": "pad", "v": 1, "name": "Block", "sketch": "s0000001", "extent": {"type": "one_side", "length": 10, "reversed": false}, "material": "a6082t05"},
        {"id": "h0000001", "type": "hole", "v": 1, "name": "Bore", "suppressed": true, "base": "p0000001", "sketch": "s0000001", "diameter": 5, "head": {"type": "none"}, "extent": {"type": "through_all", "reversed": false}},
        {"id": "b0000001", "type": "sphere", "v": 1, "name": "Ball", "position": [0, 0, 10], "radius": 8},
        {"id": "c0000001", "type": "cut", "v": 1, "name": "Dish", "base": "h0000001", "tool": "b0000001"},
        {"id": "d0000001", "type": "cylinder", "v": 1, "name": "Pin", "position": [90, 0, 0], "radius": 4, "height": 30}
      ]}"#;

    fn id(text: &str) -> FeatureId {
        FeatureId::new(text).unwrap()
    }

    #[test]
    fn a_solid_is_of_what_its_body_starts_as_through_what_is_suppressed_and_else_of_the_parts() {
        let document = crate::document::read(PART.as_bytes()).unwrap();
        crate::document::validate(&document).unwrap();
        let bodies = BodyMaterials::of(&document);
        for (feature, start, material, from) in [
            ("p0000001", "p0000001", "a6082t05", MaterialFrom::Feature),
            // Down a suppressed feature's `base` as any other's: section 3.3.
            ("h0000001", "p0000001", "a6082t05", MaterialFrom::Feature),
            // A boolean's body is its base's, never its tool's: section 3.4.
            ("c0000001", "p0000001", "a6082t05", MaterialFrom::Feature),
            ("b0000001", "b0000001", "s355j216", MaterialFrom::Part),
            ("d0000001", "d0000001", "s355j216", MaterialFrom::Part),
        ] {
            let feature = id(feature);
            assert_eq!(bodies.start(&feature).unwrap().id.as_str(), start);
            assert_eq!(bodies.in_force(&feature).unwrap().as_str(), material);
            let set = bodies.in_force_from(&feature).unwrap();
            assert_eq!((set.0.as_str(), set.1), (material, from));
        }
        assert_eq!(bodies.start(&id("zzzzzzzz")), None);
        assert_eq!(bodies.in_force(&id("zzzzzzzz")), None);
    }

    #[test]
    fn a_body_through_a_pad_a_hole_a_pattern_and_a_fillet_is_of_its_starts_each_suppressed_or_not()
    {
        // The design's section 9: a block of aluminium in a part of steel, a pad on it, holes,
        // a pattern of them, and a fillet.
        let text = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11,
          "materials": [{"id": "a6082t05", "name": "EN AW-6082-T6"}, {"id": "s355j216", "name": "S355J2"}],
          "material": "s355j216",
          "features": [
            {"id": "s0000001", "type": "sketch", "v": 1, "name": "Outline", "plane": "xy", "points": [{"id": "pa000001", "x": 5, "y": 5, "construction": false}], "lines": [], "circles": [{"id": "ca000001", "center": "pa000001", "radius": 2, "construction": false}], "arcs": [], "constraints": []},
            {"id": "b0000001", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10, "material": "a6082t05"},
            {"id": "p0000001", "type": "pad", "v": 1, "name": "Boss", "base": "b0000001", "sketch": "s0000001", "extent": {"type": "one_side", "length": 15, "reversed": false}},
            {"id": "h0000001", "type": "hole", "v": 1, "name": "Bore", "base": "p0000001", "sketch": "s0000001", "diameter": 1, "head": {"type": "none"}, "extent": {"type": "through_all", "reversed": false}},
            {"id": "q0000001", "type": "linear_pattern", "v": 1, "name": "Row", "base": "h0000001", "copies": {"type": "features", "features": ["h0000001"]}, "directions": [{"along": "x", "reversed": false, "distribution": {"type": "spacing", "length": 6}, "count": 3}], "skip": []},
            {"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "q0000001", "edges": ["b0000001.box.Edge1"], "radius": 1}
          ]}"#;
        let document = crate::document::read(text.as_bytes()).unwrap();
        crate::document::validate(&document).unwrap();
        let of = |document: &Document| {
            BodyMaterials::of(document)
                .in_force(&id("f0000001"))
                .map(ToString::to_string)
        };
        assert_eq!(of(&document).as_deref(), Some("a6082t05"));
        for at in 1..document.features.len() {
            let mut suppressed = document.clone();
            suppressed.features[at].suppressed = true;
            assert_eq!(of(&suppressed).as_deref(), Some("a6082t05"), "{at}");
        }
    }

    #[test]
    fn a_part_without_a_material_leaves_a_body_without_one_of_its_own_without_any() {
        let mut document = crate::document::read(PART.as_bytes()).unwrap();
        document.material = None;
        let bodies = BodyMaterials::of(&document);
        assert_eq!(bodies.in_force(&id("d0000001")), None);
        assert_eq!(
            bodies.in_force(&id("c0000001")).map(MaterialId::as_str),
            Some("a6082t05")
        );
    }
}
