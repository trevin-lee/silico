//! The deck: the text `ccx` reads (docs/design/simulation.md, section 6).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use silico_protocol::vec3::cross;

use super::number::{exact, written};
use super::pairs::Pair;
use super::{Elastic, Held, Lame, Mesh, Sound, greatest};
use crate::Error;
use crate::document::write_decimal;

/// What a static study's deck is written from. It holds no text, so no name, note, or path of
/// the document's can reach `ccx`, whose `*INCLUDE` reads any file.
#[derive(Debug, Clone, Copy)]
pub struct Static<'a> {
    pub mesh: &'a Sound,
    pub material: Elastic,
    /// In the document's order, as `loads` are.
    pub fixtures: &'a [ShownFixture],
    pub loads: &'a [ShownLoad],
    /// What holds each node that anything holds.
    pub held: &'a BTreeMap<u32, Held>,
    /// The force on each node, from every load.
    pub forces: &'a [[Pair; 3]],
}

/// A fixture as the deck shows it to whoever opens it: the solver uses none of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownFixture {
    pub kind: FixtureKind,
    pub nodes: BTreeSet<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixtureKind {
    Fixed,
    Roller,
}

impl FixtureKind {
    fn as_str(self) -> &'static str {
        match self {
            FixtureKind::Fixed => "fixed",
            FixtureKind::Roller => "roller",
        }
    }
}

/// A load, shown as a [`ShownFixture`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownLoad {
    Force(BTreeSet<u32>),
    Pressure(BTreeSet<u32>),
    /// On every node, which needs no set.
    Gravity,
}

/// A deck, and the numbers `ccx` reads in it, which are the ones to judge its answer by: a
/// few have lost their last digits to its 20 characters.
#[derive(Debug, Clone, PartialEq)]
pub struct Deck {
    pub(super) text: String,
    pub(super) mesh: Mesh,
    pub(super) material: Lame,
    /// One a node.
    pub(super) forces: Vec<[f64; 3]>,
    /// What the solve was asked for, to more digits than those were written in.
    pub(super) loads: Vec<[Pair; 3]>,
    /// By node, then by the component each settles.
    pub(super) rows: Vec<Row>,
}

/// What the deck holds of one node: `along` · its movement = 0. A row with one component is a
/// `*BOUNDARY`'s, and any other is an `*EQUATION`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Row {
    pub node: u32,
    /// The component the others settle, which the deck names first.
    pub settles: usize,
    pub along: [f64; 3],
}

impl Deck {
    /// Writes `study`'s deck, or none where every node is held every way: nothing can move, and
    /// `ccx` has no answer to that (section 7.2). Refused, as a bug of the caller's, where a
    /// number isn't finite or has digits of the document's that `ccx` wouldn't read; where a
    /// force, a held node, or a set's has no node of the mesh; and where a node is held along
    /// no direction, or along one twice. So it is where a fixture or a load has no node, or a
    /// fixture one that's held less than it holds it: such a study would be solved without it,
    /// and balance.
    pub fn write(study: &Static<'_>) -> Result<Option<Self>, Error> {
        let mesh = study.mesh.mesh();
        let (nodes, elements) = (mesh.nodes.len(), mesh.elements.len());
        let _span = tracing::debug_span!("write_deck", nodes, elements).entered();
        if study.forces.len() != nodes {
            return Err(Error::bug(format!(
                "a study has {} nodes' forces, and its mesh has {nodes} nodes",
                study.forces.len()
            )));
        }
        let mut text = String::from("** Units: mm, N, MPa, t, s\n*NODE, NSET=Nall\n");
        let mut read = Vec::with_capacity(nodes);
        for (node, at) in mesh.nodes.iter().enumerate() {
            let (texts, at) = three(*at)?;
            let _ = writeln!(text, "{},{}", node + 1, texts.join(","));
            read.push(at);
        }
        text.push_str("*ELEMENT, TYPE=C3D10, ELSET=E1\n");
        for (element, has) in mesh.elements.iter().enumerate() {
            let _ = write!(text, "{}", element + 1);
            for node in has {
                let _ = write!(text, ",{}", u64::from(*node) + 1);
            }
            text.push('\n');
        }
        for (number, fixture) in (1_usize..).zip(study.fixtures) {
            let _ = writeln!(text, "** Fixture {number}: {}", fixture.kind.as_str());
            set(&mut text, 'H', number, &fixture.nodes, nodes)?;
            for node in &fixture.nodes {
                let missing = match (fixture.kind, study.held.get(node)) {
                    (_, Some(Held::All)) | (FixtureKind::Roller, Some(_)) => continue,
                    (_, None) => "nothing holds it",
                    (FixtureKind::Fixed, Some(_)) => "it isn't held every way",
                };
                return Err(Error::bug(format!(
                    "fixture {number} of a study has node {}, and {missing}",
                    u64::from(*node) + 1
                )));
            }
        }
        for (number, load) in (1_usize..).zip(study.loads) {
            let (kind, on) = match load {
                ShownLoad::Force(on) => ("force", Some(on)),
                ShownLoad::Pressure(on) => ("pressure", Some(on)),
                ShownLoad::Gravity => ("gravity", None),
            };
            let _ = writeln!(text, "** Load {number}: {kind}");
            if let Some(on) = on {
                set(&mut text, 'L', number, on, nodes)?;
            }
        }
        let Elastic { pascals, poisson } = study.material;
        let (modulus, by_modulus) = exact(write_decimal(pascals.into(), PASCAL_DECIMALS))?;
        let (poisson, by_poisson) = exact(poisson.to_string())?;
        let _ = write!(
            text,
            "*MATERIAL, NAME=M1\n*ELASTIC\n{modulus},{poisson}\n*SOLID SECTION, ELSET=E1, MATERIAL=M1\n"
        );
        let rows = rows(study.held, nodes)?;
        hold(&mut text, &rows)?;
        text.push_str("*STEP\n*STATIC, SOLVER=SPOOLES\n");
        let mut forces = Vec::with_capacity(nodes);
        let mut title = "*CLOAD\n";
        for (node, force) in study.forces.iter().enumerate() {
            let (texts, force) = three(force.map(Pair::nearest))?;
            for (axis, (component, pushes)) in texts.iter().zip(force).enumerate() {
                if pushes != 0.0 {
                    text.push_str(std::mem::take(&mut title));
                    let _ = writeln!(text, "{},{},{component}", node + 1, axis + 1);
                }
            }
            forces.push(force);
        }
        text.push_str("*NODE OUTPUT, DOUBLE\nU\n*END STEP\n");
        if rows.len() == 3 * nodes {
            return Ok(None);
        }
        Ok(Some(Self {
            text,
            mesh: Mesh {
                nodes: read,
                elements: mesh.elements.clone(),
            },
            material: Lame::new(by_modulus, by_poisson),
            forces,
            loads: study.forces.to_vec(),
            rows,
        }))
    }

    /// What `ccx` is given.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The same, which the deck then has no more: it can be 200 MB, and what the answer is
    /// judged by is all the rest.
    pub fn take_text(&mut self) -> String {
        std::mem::take(&mut self.text)
    }

    /// The mesh, each node where `ccx` reads it to be.
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// The force on each node.
    pub fn forces(&self) -> &[[f64; 3]] {
        &self.forces
    }
}

/// A megapascal's decimals, down to the pascal.
const PASCAL_DECIMALS: u32 = 6;

/// Writes the set of a fixture's or a load's nodes, 16 to a line, the most `ccx` reads.
/// Refused where there are none, or one isn't among the mesh's, of which there are `there`.
fn set(
    text: &mut String,
    letter: char,
    number: usize,
    nodes: &BTreeSet<u32>,
    there: usize,
) -> Result<(), Error> {
    let bug = |what: String| Error::bug(format!("a study's set {letter}{number} has {what}"));
    match nodes.last() {
        None => return Err(bug("no node".to_string())),
        Some(&last) if last as usize >= there => {
            let last = u64::from(last) + 1;
            return Err(bug(format!("node {last}, and its mesh has {there}")));
        }
        Some(_) => {}
    }
    let _ = writeln!(text, "*NSET, NSET={letter}{number}");
    for (at, node) in nodes.iter().enumerate() {
        let before = match at % 16 {
            0 if at == 0 => "",
            0 => "\n",
            _ => ",",
        };
        let _ = write!(text, "{before}{}", u64::from(*node) + 1);
    }
    text.push('\n');
    Ok(())
}

/// What holds each node, as rows of its three components.
fn rows(held: &BTreeMap<u32, Held>, nodes: usize) -> Result<Vec<Row>, Error> {
    let mut rows = Vec::new();
    for (&node, held) in held {
        if node as usize >= nodes {
            return Err(Error::bug(format!(
                "a study holds node {}, and its mesh has {nodes}",
                u64::from(node) + 1
            )));
        }
        match *held {
            Held::All => {
                for axis in 0..3 {
                    rows.push(row(node, axis, unit(axis))?);
                }
            }
            Held::One([0.0, 0.0, 0.0]) => {
                return Err(Error::bug(format!(
                    "a study holds node {} along no direction",
                    u64::from(node) + 1
                )));
            }
            // The greatest component is settled by the others, so no coefficient is over 1.
            Held::One(along) => rows.push(row(node, greatest(along), along)?),
            // What's left is one direction, and its greatest component settles the others.
            Held::Two([one, other]) => {
                let left = cross(one, other);
                if left == [0.0; 3] {
                    return Err(Error::bug(format!(
                        "a study holds node {} along one direction twice",
                        u64::from(node) + 1
                    )));
                }
                let moves = greatest(left);
                for axis in (0..3).filter(|&axis| axis != moves) {
                    let mut along = unit(axis);
                    along[moves] = -left[axis] / left[moves];
                    rows.push(row(node, axis, along)?);
                }
            }
        }
    }
    Ok(rows)
}

/// Writes `rows`, first the components held alone and then the rest.
fn hold(text: &mut String, rows: &[Row]) -> Result<(), Error> {
    let alone = |row: &&Row| terms(row).count() == 1;
    let mut title = "*BOUNDARY\n";
    let mut plain = rows.iter().filter(alone).peekable();
    while let Some(first) = plain.next() {
        text.push_str(std::mem::take(&mut title));
        let mut last = first.settles;
        while let Some(next) =
            plain.next_if(|next| next.node == first.node && next.settles == last + 1)
        {
            last = next.settles;
        }
        let node = u64::from(first.node) + 1;
        let _ = writeln!(text, "{node},{},{}", first.settles + 1, last + 1);
    }
    let mut title = "*EQUATION\n";
    for row in rows.iter().filter(|row| !alone(row)) {
        text.push_str(std::mem::take(&mut title));
        let node = u64::from(row.node) + 1;
        let _ = writeln!(text, "{}", terms(row).count());
        for (at, axis) in terms(row).enumerate() {
            let (coefficient, _) = one(row.along[axis])?;
            let before = if at == 0 { "" } else { "," };
            let _ = write!(text, "{before}{node},{},{coefficient}", axis + 1);
        }
        text.push('\n');
    }
    Ok(())
}

/// The row that keeps `node` from moving along `along`, as the deck's text has its numbers.
fn row(node: u32, settles: usize, along: [f64; 3]) -> Result<Row, Error> {
    let (_, along) = three(along)?;
    Ok(Row {
        node,
        settles,
        along,
    })
}

/// The components a row has, the one it settles first. One that's exactly 0 isn't there.
fn terms(row: &Row) -> impl Iterator<Item = usize> {
    let Row { settles, along, .. } = *row;
    let others = (0..3).filter(move |&axis| axis != settles && along[axis] != 0.0);
    std::iter::once(settles).chain(others)
}

fn unit(axis: usize) -> [f64; 3] {
    let mut along = [0.0; 3];
    along[axis] = 1.0;
    along
}

/// One number as the deck has it, and as `ccx` reads it.
fn one(value: f64) -> Result<(String, f64), Error> {
    written(value).ok_or_else(|| Error::bug(format!("a study's deck was given {value}")))
}

fn three(values: [f64; 3]) -> Result<([String; 3], [f64; 3]), Error> {
    let [(x, by_x), (y, by_y), (z, by_z)] = [one(values[0])?, one(values[1])?, one(values[2])?];
    Ok(([x, y, z], [by_x, by_y, by_z]))
}
