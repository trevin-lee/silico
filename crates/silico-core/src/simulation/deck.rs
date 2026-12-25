//! The deck: the text `ccx` reads (docs/design/simulation.md, section 6).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use silico_protocol::vec3::cross;

use super::number::written;
use super::{Elastic, Held, Lame, Mesh, finite, greatest};
use crate::Error;

/// What a static study's deck is written from. It holds no text, so no name, note, or path of
/// the document's can reach `ccx`, whose `*INCLUDE` reads any file.
#[derive(Debug, Clone, Copy)]
pub struct Static<'a> {
    pub mesh: &'a Mesh,
    pub material: Elastic,
    /// In the document's order, as `loads` are.
    pub fixtures: &'a [Fixture],
    pub loads: &'a [Load],
    /// What holds each node that anything holds.
    pub held: &'a BTreeMap<u32, Held>,
    /// The force on each node, from every load.
    pub forces: &'a [[f64; 3]],
}

/// A fixture as the deck shows it to whoever opens it: the solver uses none of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixture {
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

/// A load, shown as a [`Fixture`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Load {
    pub kind: LoadKind,
    pub nodes: BTreeSet<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadKind {
    Force,
    Pressure,
    /// On every node, so its set isn't written.
    Gravity,
}

impl LoadKind {
    fn as_str(self) -> &'static str {
        match self {
            LoadKind::Force => "force",
            LoadKind::Pressure => "pressure",
            LoadKind::Gravity => "gravity",
        }
    }
}

/// A deck, and the numbers `ccx` reads in it, which are the ones to judge its answer by: a
/// few have lost their last digits to its 20 characters.
#[derive(Debug, Clone, PartialEq)]
pub struct Deck {
    pub text: String,
    pub mesh: Mesh,
    pub material: Lame,
    pub forces: Vec<[f64; 3]>,
    /// By node, then by the component each settles.
    pub rows: Vec<Row>,
}

/// What the deck holds of one node: `along` · its movement = 0. A row with one component is a
/// `*BOUNDARY`'s, and any other is an `*EQUATION`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub node: u32,
    /// The component the others settle, which the deck names first.
    pub settles: usize,
    pub along: [f64; 3],
}

impl Deck {
    /// Writes `study`'s deck. Refused, as a bug of the caller's, where a number isn't finite, a
    /// force or a held node has no node of the mesh, or a number of the material's has more
    /// digits than `ccx` reads.
    pub fn write(study: &Static<'_>) -> Result<Self, Error> {
        let (nodes, elements) = (study.mesh.nodes.len(), study.mesh.elements.len());
        let _span = tracing::debug_span!("write_deck", nodes, elements).entered();
        if study.forces.len() != nodes {
            return Err(Error::bug(format!(
                "a study has {} nodes' forces, and its mesh has {nodes} nodes",
                study.forces.len()
            )));
        }
        let mut text = String::from("** Units: mm, N, MPa, t, s\n*NODE, NSET=Nall\n");
        let mut read = Vec::with_capacity(nodes);
        for (node, at) in study.mesh.nodes.iter().enumerate() {
            let (texts, at) = three(*at)?;
            let _ = writeln!(text, "{},{}", node + 1, texts.join(","));
            read.push(at);
        }
        text.push_str("*ELEMENT, TYPE=C3D10, ELSET=E1\n");
        for (element, has) in study.mesh.elements.iter().enumerate() {
            let _ = write!(text, "{}", element + 1);
            for node in has {
                let _ = write!(text, ",{}", u64::from(*node) + 1);
            }
            text.push('\n');
        }
        for (at, fixture) in study.fixtures.iter().enumerate() {
            let _ = writeln!(text, "** Fixture {}: {}", at + 1, fixture.kind.as_str());
            set(&mut text, 'H', at + 1, &fixture.nodes);
        }
        for (at, load) in study.loads.iter().enumerate() {
            let _ = writeln!(text, "** Load {}: {}", at + 1, load.kind.as_str());
            if load.kind != LoadKind::Gravity {
                set(&mut text, 'L', at + 1, &load.nodes);
            }
        }
        let decimal = |value: super::Decimal| {
            value
                .written()
                .ok_or_else(|| Error::bug(format!("{value:?} doesn't fit a study's deck")))
        };
        let (modulus, by_modulus) = decimal(study.material.modulus)?;
        let (poisson, by_poisson) = decimal(study.material.poisson)?;
        let _ = write!(
            text,
            "*MATERIAL, NAME=M1\n*ELASTIC\n{modulus},{poisson}\n*SOLID SECTION, ELSET=E1, MATERIAL=M1\n"
        );
        let rows = rows(study.held, nodes)?;
        hold(&mut text, &rows)?;
        text.push_str("*STEP\n*STATIC, SOLVER=SPOOLES\n");
        let mut forces = Vec::with_capacity(nodes);
        let mut loaded = false;
        for (node, force) in study.forces.iter().enumerate() {
            let (texts, force) = three(*force)?;
            for (axis, (component, pushes)) in texts.iter().zip(force).enumerate() {
                if pushes != 0.0 {
                    if !loaded {
                        text.push_str("*CLOAD\n");
                        loaded = true;
                    }
                    let _ = writeln!(text, "{},{},{component}", node + 1, axis + 1);
                }
            }
            forces.push(force);
        }
        text.push_str("*NODE OUTPUT, DOUBLE\nU\n*END STEP\n");
        Ok(Self {
            text,
            mesh: Mesh {
                nodes: read,
                elements: study.mesh.elements.clone(),
            },
            material: Lame::new(by_modulus, by_poisson),
            forces,
            rows,
        })
    }
}

/// Writes the set of a fixture's or a load's nodes, 16 to a line, the most `ccx` reads.
fn set(text: &mut String, letter: char, number: usize, nodes: &BTreeSet<u32>) {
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
            // The greatest component is settled by the others, so no coefficient is over 1.
            Held::One(along) => rows.push(row(node, greatest(along), along)?),
            // What's left is one direction, and its greatest component settles the others.
            Held::Two([one, other]) => {
                let left = cross(one, other);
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
