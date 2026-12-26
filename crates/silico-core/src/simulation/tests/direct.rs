//! A direct solver of the tests' own, in `ccx`'s place: it factors in doubles too, so a thin
//! part's answer comes out of it as spoiled.

use std::sync::Mutex;

use silico_protocol::Blob;
use silico_protocol::vec3::dot;

use super::super::balance::each_free;
use super::super::element::work;
use super::super::*;
use super::road::moved;
use crate::Error;
use crate::simulation_worker::{Solver, SolverOutput, Solving, StopSolve};

/// A deck's stiffness over what it leaves free, factored: L, by rows, whose product with
/// itself turned over it is.
pub(super) struct Direct {
    nodes: usize,
    free: Vec<(usize, [f64; 3])>,
    factor: Vec<Vec<f64>>,
    /// The first column of each row that isn't 0.
    first: Vec<usize>,
}

impl Direct {
    pub fn new(deck: &Deck) -> Self {
        let nodes = deck.mesh.nodes().len();
        let mut free = Vec::new();
        each_free(deck, |node, along| free.push((node, along)));
        let mut of = vec![Vec::new(); nodes];
        for (row, (node, _)) in free.iter().enumerate() {
            of[*node].push(row);
        }
        let mut factor: Vec<_> = (0..free.len()).map(|row| vec![0.0; row + 1]).collect();
        let mut first: Vec<_> = (0..free.len()).collect();
        // Each element by itself, moved at one node in one direction at a time.
        for has in deck.mesh.elements() {
            let has = has.map(|node| node as usize);
            let places = has.map(|node| deck.mesh.nodes()[node]).to_vec();
            let numbers = std::array::from_fn(|k| k as u32);
            let alone = Mesh::new(places, vec![numbers]).unwrap();
            for (k, node) in has.into_iter().enumerate() {
                for &column in &of[node] {
                    let mut moved = vec![[0.0; 3]; 10];
                    moved[k] = free[column].1;
                    let forces = work(&alone, deck.material, &moved).unwrap().internal;
                    for (force, node) in forces.into_iter().zip(has) {
                        for &row in of[node].iter().filter(|row| **row >= column) {
                            factor[row][column] += dot(free[row].1, force);
                            first[row] = first[row].min(column);
                        }
                    }
                }
            }
        }
        for row in 0..factor.len() {
            let (above, below) = factor.split_at_mut(row);
            let own = &mut below[0];
            for column in first[row]..row {
                let from = first[row].max(first[column]);
                let gone = along(&own[from..column], &above[column][from..column]);
                own[column] = (own[column] - gone) / above[column][column];
            }
            let gone = along(&own[first[row]..row], &own[first[row]..row]);
            own[row] = f64::sqrt(own[row] - gone);
        }
        Self {
            nodes,
            free,
            factor,
            first,
        }
    }

    /// How far these forces move each node.
    pub fn moved(&self, forces: &[[f64; 3]]) -> Vec<[f64; 3]> {
        let load = self
            .free
            .iter()
            .map(|(node, along)| dot(*along, forces[*node]));
        let mut by: Vec<_> = load.collect();
        for row in 0..by.len() {
            let has = &self.factor[row][self.first[row]..row];
            by[row] = (by[row] - along(has, &by[self.first[row]..row])) / self.factor[row][row];
        }
        for row in (0..by.len()).rev() {
            by[row] /= self.factor[row][row];
            for column in self.first[row]..row {
                by[column] -= self.factor[row][column] * by[row];
            }
        }
        let mut moved = vec![[0.0; 3]; self.nodes];
        for ((node, along), by) in self.free.iter().zip(by) {
            for axis in 0..3 {
                moved[*node][axis] += along[axis] * by;
            }
        }
        moved
    }
}

fn along(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// A solver that takes its loads from the deck's own text, as `ccx` does, and keeps each deck.
pub(super) struct Reads {
    mesh: Mesh,
    direct: Direct,
    pub asked: Mutex<Vec<String>>,
}

impl Reads {
    /// One for `deck`, whatever's loaded there.
    pub fn new(deck: &Deck) -> Self {
        Self {
            mesh: deck.mesh.clone(),
            direct: Direct::new(deck),
            asked: Mutex::default(),
        }
    }
}

impl Solver for Reads {
    fn solve_deck(
        &self,
        deck: Blob,
        _: Solving<'_>,
        _: &dyn Fn(StopSolve),
    ) -> Result<SolverOutput, Error> {
        let text = String::from_utf8(deck.as_bytes().to_vec()).unwrap();
        let mut forces = vec![[0.0; 3]; self.mesh.nodes().len()];
        let (_, loads) = text.split_once("*CLOAD\n").unwrap();
        for line in loads.lines().take_while(|line| !line.starts_with('*')) {
            let mut parts = line.split(',');
            let [node, axis, force] = std::array::from_fn(|_| parts.next().unwrap());
            let [node, axis] = [node, axis].map(|number| number.parse::<usize>().unwrap());
            forces[node - 1][axis - 1] = force.parse().unwrap();
        }
        self.asked.lock().unwrap().push(text);
        Ok(moved(&self.mesh, &self.direct.moved(&forces)))
    }
}
