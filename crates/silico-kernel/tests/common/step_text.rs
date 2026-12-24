//! STEP files written by hand, an entity at a time, for the tests of the STEP reader
//! (docs/ports/step-import.md): what a file says is its test's to know, never OCCT's writer's.
//! A solid is a polyhedron of planar faces, or a cone's frustum; a part is a product with one
//! representation; an assembly places parts by occurrences, and a mapped item places a
//! representation's shapes in another.

use std::collections::BTreeMap;

/// An entity's number (`#107`): never its place in the file, so a reader that gave the one for
/// the other would be caught.
pub type Id = u32;

/// The number of the file's `n`th entity, from 0: 100, 107, 114, …
fn nth(n: usize) -> Id {
    100 + 7 * u32::try_from(n).unwrap()
}

/// A STEP file's text as it's written.
#[derive(Debug, Clone, Default)]
pub struct StepText {
    entities: Vec<String>,
    context: Option<Id>,
}

/// A product: its definition, and the representation of its shape.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub definition: Id,
    pub shape: Id,
}

/// What a file's lengths are in.
#[derive(Debug, Clone, Copy)]
pub enum Length {
    /// An SI prefix of the metre (`.MILLI.`, or `$` for none).
    Metre(&'static str),
    /// A unit of so many millimetres, by its name.
    Converted(&'static str, f64),
    None,
}

/// What a file's angles are in.
#[derive(Debug, Clone, Copy)]
pub enum Angle {
    Radian,
    Degree,
    None,
}

/// A number as STEP writes one: with a point, and a capital E.
pub fn real(value: f64) -> String {
    let text = format!("{value:?}").replace('e', "E");
    match text.split_once('E') {
        Some((digits, exponent)) if !digits.contains('.') => format!("{digits}.E{exponent}"),
        _ => text,
    }
}

fn list(ids: &[Id]) -> String {
    let ids: Vec<String> = ids.iter().map(|id| format!("#{id}")).collect();
    format!("({})", ids.join(","))
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|x| x / length)
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The corners of a box `size` across with its least corner at `at`, and its faces, each
/// counter-clockwise seen from outside: at the least x, then the greatest, then y's, then z's.
pub fn box_of(at: [f64; 3], size: [f64; 3]) -> (Vec<[f64; 3]>, Vec<Vec<usize>>) {
    // Corner n is at the greater x if n's bit 0 is set, the greater y by bit 1, z by bit 2.
    let corners = (0..8)
        .map(|n: usize| [0, 1, 2].map(|k| at[k] + if n >> k & 1 == 1 { size[k] } else { 0.0 }))
        .collect();
    let faces = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ]
    .map(Vec::from)
    .to_vec();
    (corners, faces)
}

impl StepText {
    /// A file in millimetres and radians.
    pub fn new() -> Self {
        Self::in_units(Length::Metre(".MILLI."), Angle::Radian)
    }

    pub fn in_units(length: Length, angle: Angle) -> Self {
        let mut file = Self::default();
        file.set_units(length, angle);
        file
    }

    /// The units of every representation made from here on.
    pub fn set_units(&mut self, length: Length, angle: Angle) {
        let mut units = Vec::new();
        let length = match length {
            Length::Metre(prefix) => Some(self.metre(prefix)),
            Length::Converted(name, millimetres) => {
                let by = self.metre(".MILLI.");
                let factor = self.add(format!(
                    "LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#{by})",
                    real(millimetres)
                ));
                let dimensions = self.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
                Some(self.add(format!(
                    "( CONVERSION_BASED_UNIT('{name}',#{factor}) LENGTH_UNIT() \
                     NAMED_UNIT(#{dimensions}) )"
                )))
            }
            Length::None => None,
        };
        units.extend(length);
        let radian =
            |file: &mut Self| file.add("( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )");
        match angle {
            Angle::Radian => units.push(radian(self)),
            Angle::Degree => {
                let by = radian(self);
                let factor = self.add(format!(
                    "PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE({}),#{by})",
                    real(std::f64::consts::PI / 180.0)
                ));
                let dimensions = self.add("DIMENSIONAL_EXPONENTS(0.,0.,0.,0.,0.,0.,0.)");
                units.push(self.add(format!(
                    "( CONVERSION_BASED_UNIT('DEGREE',#{factor}) NAMED_UNIT(#{dimensions}) \
                     PLANE_ANGLE_UNIT() )"
                )));
            }
            Angle::None => {}
        }
        units.push(self.add("( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )"));
        let uncertainty = match length {
            Some(length) => {
                let within = self.add(format!(
                    "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#{length},\
                     'distance_accuracy_value','')"
                ));
                format!("GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{within})) ")
            }
            None => String::new(),
        };
        let context = self.add(format!(
            "( GEOMETRIC_REPRESENTATION_CONTEXT(3) {uncertainty}\
             GLOBAL_UNIT_ASSIGNED_CONTEXT({}) REPRESENTATION_CONTEXT('','') )",
            list(&units)
        ));
        self.context = Some(context);
    }

    fn metre(&mut self, prefix: &str) -> Id {
        self.add(format!(
            "( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT({prefix},.METRE.) )"
        ))
    }

    /// The context representations are made in.
    pub fn context(&self) -> Id {
        self.context.expect("the file's units are set")
    }

    /// Representations made from here on are in the context `id`.
    pub fn set_context(&mut self, id: Id) {
        self.context = Some(id);
    }

    /// Adds `entity` (`PLANE('',#3)`), and gives its number.
    pub fn add(&mut self, entity: impl Into<String>) -> Id {
        self.entities.push(entity.into());
        nth(self.entities.len() - 1)
    }

    /// Every entity's number, in the file's order.
    pub fn ids(&self) -> impl Iterator<Item = Id> + use<> {
        (0..self.entities.len()).map(nth)
    }

    /// The entities written as `kind` is (`CARTESIAN_POINT`), in the file's order.
    pub fn of_kind(&self, kind: &str) -> Vec<Id> {
        self.ids()
            .filter(|&id| self.entity(id).starts_with(kind))
            .collect()
    }

    fn at(&self, id: Id) -> usize {
        self.ids()
            .position(|one| one == id)
            .expect("an entity of the file")
    }

    /// Entity `id` written as `entity` instead.
    pub fn replace(&mut self, id: Id, entity: impl Into<String>) {
        let at = self.at(id);
        self.entities[at] = entity.into();
    }

    /// Entity `id` as it's written.
    pub fn entity(&self, id: Id) -> &str {
        &self.entities[self.at(id)]
    }

    /// The file.
    pub fn text(&self) -> String {
        let mut text = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
                        FILE_NAME('','',(''),(''),'','','');\n\
                        FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n\
                        ENDSEC;\nDATA;\n"
            .to_owned();
        for (entity, id) in self.entities.iter().zip(self.ids()) {
            text.push_str(&format!("#{id} = {entity};\n"));
        }
        text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        text
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.text().into_bytes()
    }

    pub fn point(&mut self, at: [f64; 3]) -> Id {
        let [x, y, z] = at.map(real);
        self.add(format!("CARTESIAN_POINT('',({x},{y},{z}))"))
    }

    pub fn direction(&mut self, along: [f64; 3]) -> Id {
        let [x, y, z] = along.map(real);
        self.add(format!("DIRECTION('',({x},{y},{z}))"))
    }

    /// A frame at `at`, its z along `z` and its x along `x`.
    pub fn placement(&mut self, at: [f64; 3], z: [f64; 3], x: [f64; 3]) -> Id {
        let (at, z, x) = (self.point(at), self.direction(z), self.direction(x));
        self.add(format!("AXIS2_PLACEMENT_3D('',#{at},#{z},#{x})"))
    }

    pub fn vertex(&mut self, at: [f64; 3]) -> Id {
        let at = self.point(at);
        self.add(format!("VERTEX_POINT('',#{at})"))
    }

    /// The line through two points, from the first toward the second.
    pub fn line(&mut self, from: [f64; 3], to: [f64; 3]) -> Id {
        let (origin, along) = (self.point(from), self.direction(unit(sub(to, from))));
        let along = self.add(format!("VECTOR('',#{along},1.)"));
        self.add(format!("LINE('',#{origin},#{along})"))
    }

    /// A face of `surface`, whose normal points out, bounded by the edges `around`, in order,
    /// each run as it's stored or against that; the first loop its outer one.
    fn face(&mut self, surface: Id, loops: &[Vec<(Id, bool)>]) -> Id {
        let mut bounds = Vec::new();
        for (n, around) in loops.iter().enumerate() {
            let edges: Vec<Id> = around
                .iter()
                .map(|&(edge, forward)| {
                    self.add(format!(
                        "ORIENTED_EDGE('',*,*,#{edge},.{}.)",
                        if forward { "T" } else { "F" }
                    ))
                })
                .collect();
            let around = self.add(format!("EDGE_LOOP('',{})", list(&edges)));
            let bound = if n == 0 {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            bounds.push(self.add(format!("{bound}('',#{around},.T.)")));
        }
        self.add(format!(
            "ADVANCED_FACE('',{},#{surface},.T.)",
            list(&bounds)
        ))
    }

    /// The planar faces of a polyhedron: `corners`, and `faces` as the corners each goes
    /// round, counter-clockwise from outside. Each edge is one two faces share.
    pub fn faces(&mut self, corners: &[[f64; 3]], faces: &[Vec<usize>]) -> Vec<Id> {
        let vertices: Vec<Id> = corners.iter().map(|&at| self.vertex(at)).collect();
        let mut edges: BTreeMap<(usize, usize), Id> = BTreeMap::new();
        faces
            .iter()
            .map(|corner| {
                let ends = |i: usize| (corner[i], corner[(i + 1) % corner.len()]);
                let mut around = Vec::new();
                for (from, to) in (0..corner.len()).map(ends) {
                    if let Some(&edge) = edges.get(&(to, from)) {
                        around.push((edge, false));
                        continue;
                    }
                    let line = self.line(corners[from], corners[to]);
                    let edge = self.add(format!(
                        "EDGE_CURVE('',#{},#{},#{line},.T.)",
                        vertices[from], vertices[to]
                    ));
                    edges.insert((from, to), edge);
                    around.push((edge, true));
                }
                let [a, b, c] = [0, 1, 2].map(|i| corners[corner[i]]);
                let x = unit(sub(b, a));
                let normal = unit(cross(x, sub(c, b)));
                let frame = self.placement(a, normal, x);
                let plane = self.add(format!("PLANE('',#{frame})"));
                self.face(plane, &[around])
            })
            .collect()
    }

    /// A solid bounded by `faces`.
    pub fn solid(&mut self, faces: &[Id]) -> Id {
        let shell = self.add(format!("CLOSED_SHELL('',{})", list(faces)));
        self.add(format!("MANIFOLD_SOLID_BREP('',#{shell})"))
    }

    /// A solid that comes with no face: its one is a plane's, bounded by a point.
    pub fn faceless(&mut self) -> Id {
        let vertex = self.vertex([0.0; 3]);
        let around = self.add(format!("VERTEX_LOOP('',#{vertex})"));
        let bound = self.add(format!("FACE_OUTER_BOUND('',#{around},.T.)"));
        let frame = self.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let plane = self.add(format!("PLANE('',#{frame})"));
        let face = self.add(format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"));
        self.solid(&[face])
    }

    /// A box `size` across, its least corner at `at`.
    pub fn block(&mut self, at: [f64; 3], size: [f64; 3]) -> Id {
        let (corners, faces) = box_of(at, size);
        let faces = self.faces(&corners, &faces);
        self.solid(&faces)
    }

    /// A cone's frustum about z from the origin: `base` its radius at z = 0, narrowing by
    /// `half_angle` (as the file's units write 45°) to `top` at z = `base` − `top`.
    pub fn frustum(&mut self, base: f64, top: f64, half_angle: f64) -> Id {
        let height = base - top;
        let (up, down, x) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
        let round = |file: &mut Self, radius: f64, z: f64| {
            let vertex = file.vertex([radius, 0.0, z]);
            let frame = file.placement([0.0, 0.0, z], up, x);
            let circle = file.add(format!("CIRCLE('',#{frame},{})", real(radius)));
            let edge = file.add(format!("EDGE_CURVE('',#{vertex},#{vertex},#{circle},.T.)"));
            (vertex, edge)
        };
        let (low, bottom) = round(self, base, 0.0);
        let (high, above) = round(self, top, height);
        let seam = self.line([base, 0.0, 0.0], [top, 0.0, height]);
        let seam = self.add(format!("EDGE_CURVE('',#{low},#{high},#{seam},.T.)"));
        let under = self.placement([0.0; 3], down, x);
        let under = self.add(format!("PLANE('',#{under})"));
        let over = self.placement([0.0, 0.0, height], up, x);
        let over = self.add(format!("PLANE('',#{over})"));
        // A cone widens along its axis, so this one's points down, from its wide end's plane.
        let side = self.placement([0.0, 0.0, 0.0], down, x);
        let side = self.add(format!(
            "CONICAL_SURFACE('',#{side},{},{})",
            real(base),
            real(half_angle)
        ));
        let faces = [
            self.face(under, &[vec![(bottom, false)]]),
            self.face(over, &[vec![(above, true)]]),
            self.face(
                side,
                &[vec![
                    (bottom, true),
                    (seam, true),
                    (above, false),
                    (seam, false),
                ]],
            ),
        ];
        self.solid(&faces)
    }

    /// A shape representation of `items`, of the kind `kind`
    /// (`ADVANCED_BREP_SHAPE_REPRESENTATION`).
    pub fn representation(&mut self, kind: &str, items: &[Id]) -> Id {
        let origin = self.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let items = [&[origin][..], items].concat();
        let context = self.context();
        self.add(format!("{kind}('',{},#{context})", list(&items)))
    }

    /// A product named `name` (as the file writes it) whose shape is `items`.
    pub fn part(&mut self, name: &str, items: &[Id]) -> Part {
        let shape = self.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", items);
        Part {
            definition: self.product(name, shape),
            shape,
        }
    }

    /// The definition of a product named `name` whose shape is the representation `shape`.
    pub fn product(&mut self, name: &str, shape: Id) -> Id {
        self.product_called(&format!("{name} id"), name, shape)
    }

    /// The same, its id `id`.
    pub fn product_called(&mut self, id: &str, name: &str, shape: Id) -> Id {
        let application = self.add("APPLICATION_CONTEXT('mechanical design')");
        let context = self.add(format!("PRODUCT_CONTEXT('',#{application},'mechanical')"));
        let product = self.add(format!("PRODUCT('{id}','{name}','',(#{context}))"));
        let formation = self.add(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let context = self.add(format!(
            "PRODUCT_DEFINITION_CONTEXT('part definition',#{application},'design')"
        ));
        let definition = self.add(format!(
            "PRODUCT_DEFINITION('design','',#{formation},#{context})"
        ));
        let property = self.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        self.add(format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{property},#{shape})"
        ));
        definition
    }

    /// `child` placed in `parent` at `to` (a frame of `parent`'s): the occurrence's number.
    pub fn place(&mut self, parent: Part, child: Part, to: Id) -> Id {
        let from = self.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let by = self.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{to})"));
        self.place_by(parent, child, by)
    }

    /// `child` placed in `parent` by the transformation `by`: the occurrence's number.
    pub fn place_by(&mut self, parent: Part, child: Part, by: Id) -> Id {
        let used = self.use_unplaced(parent, child);
        let property = self.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{used})"));
        let related = self.add(format!(
            "( REPRESENTATION_RELATIONSHIP('','',#{},#{}) \
             REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{by}) \
             SHAPE_REPRESENTATION_RELATIONSHIP() )",
            child.shape, parent.shape
        ));
        self.add(format!(
            "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{related},#{property})"
        ));
        used
    }

    /// `child` said to be used in `parent`, and not where: the occurrence's number.
    pub fn use_unplaced(&mut self, parent: Part, child: Part) -> Id {
        self.add(format!(
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#{},#{},$)",
            parent.definition, child.definition
        ))
    }

    /// A transformation operator that scales by `scale`, with the `axes` it gives.
    pub fn operator(&mut self, at: [f64; 3], scale: f64, axes: [Option<[f64; 3]>; 3]) -> Id {
        let [x, y, z] = axes.map(|axis| match axis {
            Some(axis) => format!("#{}", self.direction(axis)),
            None => "$".to_owned(),
        });
        let at = self.point(at);
        self.add(format!(
            "CARTESIAN_TRANSFORMATION_OPERATOR_3D('','','',{x},{y},#{at},{},{z})",
            real(scale)
        ))
    }

    /// The solid of `corners` and `faces` (as [`StepText::faces`] has them, each a triangle)
    /// as triangles, tied to the solid `of` if there's one.
    pub fn triangles(&mut self, corners: &[[f64; 3]], faces: &[[usize; 3]], of: Option<Id>) -> Id {
        let points: Vec<String> = corners
            .iter()
            .map(|at| format!("({},{},{})", real(at[0]), real(at[1]), real(at[2])))
            .collect();
        let n = corners.len();
        let points = self.add(format!("COORDINATES_LIST('',{n},({}))", points.join(",")));
        let index: Vec<String> = (1..=n).map(|n| n.to_string()).collect();
        let triangles: Vec<String> = faces
            .iter()
            .map(|corner| format!("({},{},{})", corner[0] + 1, corner[1] + 1, corner[2] + 1))
            .collect();
        let face = self.add(format!(
            "TRIANGULATED_FACE('',#{points},{n},((0.,0.,1.)),$,({}),({}))",
            index.join(","),
            triangles.join(",")
        ));
        let of = of.map_or("$".to_owned(), |solid| format!("#{solid}"));
        self.add(format!("TESSELLATED_SOLID('',(#{face}),{of})"))
    }

    /// A representation of `held` said to be the same shape as `rep`'s, by the relationship
    /// `kind` (`SHAPE_REPRESENTATION_RELATIONSHIP`).
    pub fn tie(&mut self, kind: &str, rep: Id, held: Id) -> Id {
        self.add(format!("{kind}('','',#{rep},#{held})"))
    }

    /// The shapes of the representation `shape` placed as an item at `target` (a frame, or an
    /// operator).
    pub fn mapped(&mut self, shape: Id, target: Id) -> Id {
        let origin = self.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let map = self.add(format!("REPRESENTATION_MAP(#{origin},#{shape})"));
        self.add(format!("MAPPED_ITEM('',#{map},#{target})"))
    }
}

#[test]
fn an_entitys_number_is_never_its_place() {
    let mut file = StepText::new();
    for (id, place) in file.ids().zip(1..) {
        assert_ne!(id, place);
    }
    let point = file.point([1.0, 2.0, 3.0]);
    assert_eq!(file.entity(point), "CARTESIAN_POINT('',(1.0,2.0,3.0))");
    file.replace(point, "PLANE('',$)");
    assert_eq!(file.of_kind("PLANE"), [point]);
    assert!(
        file.text()
            .contains(&format!("\n#{point} = PLANE('',$);\n"))
    );
}

#[test]
fn a_real_is_written_as_step_writes_one() {
    for (value, written) in [
        (0.0, "0.0"),
        (-2.5, "-2.5"),
        (1e-7, "1.E-7"),
        (1.5e300, "1.5E300"),
    ] {
        assert_eq!(real(value), written);
    }
}
