//! The golden decks (tests/golden/simulation), each read back into the study it writes: the
//! core judges an answer by a deck it wrote itself, and that has to be the golden one.

use std::collections::BTreeMap;
use std::path::PathBuf;

use silico_core::document::Proportion;
use silico_core::simulation::{
    Deck, Elastic, Facet, FixtureKind, Held, Meshed, ShownFixture, ShownLoad, Sound, Static,
};

fn directory() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/simulation"
    ))
}

/// Every golden deck there is.
pub fn names() -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(directory())
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// `name`'s deck, as the core writes the study its text says, which is that text to the byte.
/// What isn't one of the core's own lines is refused here, or lost and so missed there.
pub fn deck(name: &str) -> Deck {
    let text = std::fs::read_to_string(directory().join(name).join("job.inp")).unwrap();
    let (mut nodes, mut elements) = (Vec::new(), Vec::new());
    let (mut fixtures, mut loads) = (Vec::new(), Vec::new());
    let mut material = None;
    let mut rows: BTreeMap<u32, Vec<[f64; 3]>> = BTreeMap::new();
    let mut pushes = Vec::new();
    let mut card = "";
    for line in text.lines() {
        if let Some(kind) = noted(line, "** Fixture ") {
            fixtures.push(ShownFixture {
                kind: match kind {
                    "fixed" => FixtureKind::Fixed,
                    "roller" => FixtureKind::Roller,
                    _ => panic!("{line}"),
                },
                nodes: [].into(),
            });
            continue;
        }
        if let Some(kind) = noted(line, "** Load ") {
            assert_eq!(kind, "force", "{line}");
            loads.push(ShownLoad::Force([].into()));
            continue;
        }
        if line.starts_with('*') {
            // A set's letter says whose it is.
            card = match line.split_once(", NSET=") {
                Some(("*NSET", set)) => &set[..1],
                _ => line.split(',').next().unwrap(),
            };
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        let place = |field: &str| field.parse::<u32>().unwrap() - 1;
        match card {
            "*NODE" => nodes.push([1, 2, 3].map(|at| number(fields[at]))),
            "*ELEMENT" => elements.push(std::array::from_fn(|at| place(fields[at + 1]))),
            "H" => {
                let fixture: &mut ShownFixture = fixtures.last_mut().unwrap();
                fixture.nodes.extend(fields.into_iter().map(place));
            }
            "L" => match loads.last_mut() {
                Some(ShownLoad::Force(nodes)) => nodes.extend(fields.into_iter().map(place)),
                _ => panic!("{line}"),
            },
            "*ELASTIC" => {
                material = Some(Elastic {
                    pascals: (number(fields[0]) * 1e6).round() as i64,
                    poisson: Proportion::from_billionths((number(fields[1]) * 1e9).round() as i64),
                });
            }
            "*BOUNDARY" => {
                for axis in place(fields[1])..=place(fields[2]) {
                    let mut along = [0.0; 3];
                    along[axis as usize] = 1.0;
                    rows.entry(place(fields[0])).or_default().push(along);
                }
            }
            // How many terms the next line has, which says so itself.
            "*EQUATION" if fields.len() == 1 => {}
            "*EQUATION" => {
                let mut along = [0.0; 3];
                for term in fields.chunks(3) {
                    along[place(term[1]) as usize] = number(term[2]);
                }
                rows.entry(place(fields[0])).or_default().push(along);
            }
            "*CLOAD" => pushes.push((place(fields[0]), place(fields[1]), number(fields[2]))),
            "*NODE OUTPUT" => assert_eq!(line, "U"),
            _ => panic!("{card}: {line}"),
        }
    }
    let held = rows.into_iter().map(|(node, rows)| {
        let held = match rows[..] {
            [one] => Held::One(one),
            [one, other] => Held::Two([one, other]),
            _ => Held::All,
        };
        (node, held)
    });
    let mut forces = vec![[0.0; 3]; nodes.len()];
    for (node, axis, force) in pushes {
        forces[node as usize][axis as usize] = force;
    }
    let deck = Deck::write(&Static {
        mesh: &sound(nodes, elements),
        material: material.unwrap(),
        fixtures: &fixtures,
        loads: &loads,
        held: &held.collect(),
        forces: &forces,
    });
    let deck = deck.unwrap().unwrap();
    assert!(deck.text() == text, "{name}'s deck was misread");
    deck
}

/// The mesh of these, checked as a mesher's is, of a body with one face all round it and so no
/// edge: a deck says nothing of either.
fn sound(nodes: Vec<[f64; 3]>, elements: Vec<[u32; 10]>) -> Sound {
    // Each side of an element, by its corners: a skin's is one element's alone.
    let mut sides: BTreeMap<[u32; 3], Vec<[u32; 6]>> = BTreeMap::new();
    for has in &elements {
        for side in [
            [0, 1, 2, 4, 5, 6],
            [0, 1, 3, 4, 8, 7],
            [1, 2, 3, 5, 9, 8],
            [0, 2, 3, 6, 9, 7],
        ] {
            let side = side.map(|at| has[at]);
            let mut corners = [side[0], side[1], side[2]];
            corners.sort_unstable();
            sides.entry(corners).or_default().push(side);
        }
    }
    let skin = sides.into_values().filter_map(|alike| match alike[..] {
        [nodes] => Some((1, Facet { face: 1, nodes })),
        _ => None,
    });
    let meshed = Meshed {
        nodes,
        elements,
        facets: skin.collect(),
        pieces: Vec::new(),
    };
    meshed.check(&[Vec::new()]).unwrap()
}

/// The kind that a numbered comment starting so gives.
fn noted<'a>(line: &'a str, starts: &str) -> Option<&'a str> {
    Some(line.strip_prefix(starts)?.split_once(": ")?.1)
}

fn number(text: &str) -> f64 {
    text.parse().unwrap()
}
