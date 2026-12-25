//! Why a mesh doesn't count, and how its nodes and faces are said.

use std::collections::BTreeSet;

/// Why a mesh doesn't count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsound {
    pub cause: String,
    /// The body's faces where that is, by number, each once. Empty where it isn't known.
    pub faces: Vec<u32>,
}

/// `nodes` as a message lists them, from 1: `1, 2, and 3`.
pub(super) fn said(nodes: &[u32]) -> String {
    crate::listed(&from_1(nodes))
}

/// The numbers of `nodes`, from 1.
pub(super) fn from_1(nodes: &[u32]) -> Vec<String> {
    let number = |node: &u32| (u64::from(*node) + 1).to_string();
    nodes.iter().map(number).collect()
}

/// `face 1`, or `faces 1 and 2`.
pub(super) fn faces_said(faces: &BTreeSet<u32>) -> String {
    let numbers: Vec<_> = faces.iter().map(u32::to_string).collect();
    let word = if numbers.len() == 1 { "face" } else { "faces" };
    format!("{word} {}", crate::listed(&numbers))
}
