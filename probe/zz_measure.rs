
/// TEMPORARY: a cut's distance from where its wall starts, by edges as it's asked now and by a
/// point on the axis, against what's known.
#[cfg(test)]
mod zz_measure {
    use super::*;
    use silico_kernel::{distance, point_distance};
    use silico_protocol::ElementRef;

    /// Each cut's length from the start by edges, by a point one radius before that, and by one ten
    /// before it.
    fn each(part: &Part, foot: &silico_core::bolted::stack::Tapped) -> Vec<(u32, [f64; 3])> {
        let along = foot.hole.along;
        let down = if along[2] < 0.0 { along } else { along.map(|c| -c) };
        let by_point = |edge: u32, far: f64| {
            let at = [0, 1, 2].map(|i| foot.starts.center[i] - far * down[i]);
            let got = point_distance(&part.shape, ElementRef::edge(edge), at).unwrap().distance;
            let radius = foot.starts.radius;
            (got * got - radius * radius).sqrt() - far
        };
        let of = |edge: u32| {
            let arcs = foot.starts.edges.iter();
            let by_edges = arcs.map(|&arc| {
                let pair = [arc, edge].map(ElementRef::edge);
                distance(&part.shape, pair[0], None, pair[1]).unwrap().distance
            });
            let by_edges = by_edges.fold(f64::INFINITY, f64::min);
            (edge, [by_edges, by_point(edge, R), by_point(edge, 10.0 * R)])
        };
        foot.cuts.iter().map(|cut| of(cut.edge)).collect()
    }

    fn read_one(made: &Made, part: &Part) -> Option<silico_core::bolted::stack::Tapped> {
        let _ = made;
        let lid = bar(0.0, 10.0, 4.5);
        let walls = [wall(0, lid.round(AT, 4.5)), wall(1, highest(part)?)];
        let entries = walls.map(|wall| Entry::Walls(vec![wall]));
        let stacks = read_across(&[&lid, part], &entries, 8.0, 12.0, None).ok()?;
        Some(tapped(&stacks[0]).clone())
    }

    #[test]
    fn zz_measure_the_one() {
        let turned = |long: f64, from: f64, to: f64| Turned { long, from, to };
        let port = |level: f64, radius: f64, aside: f64, way: f64| Port {
            level,
            radius,
            aside,
            way,
            through: true,
        };
        let low = port(-26.374001884738234, 4.856576947196201, 1.6445809567843106, 4.71238898038469);
        let cut = port(-9.809826692733694, 0.5159141878983337, -0.8421359141181023, PI);
        for (what, ports) in [("both", vec![low, cut]), ("one", vec![cut])] {
            let made = Made {
                lengths: vec![
                    turned(3.1, 7.0, 3.4),
                    turned(1.5, 5.0, 5.0),
                    turned(5.5, 3.4, 3.4),
                    turned(4.3, 4.5, 3.4),
                    turned(4.0, 3.4, 3.4),
                ],
                bottom: Bottom::Ball,
                ports,
                ledge: None,
            };
            let part = made.build().unwrap();
            println!("P {what}: {:?}", judge(&made, &part, 16.0));
            let foot = read_one(&made, &part).unwrap();
            println!("P {what}: starts {:?} to {:?} cuts {:?}", foot.starts, foot.to, foot.cuts);
            for (edge, by) in each(&part, &foot) {
                println!("P {what}: edge {edge} {by:?} want {}", 9.29391250483536 - 4.6);
            }
            for face in part.rounds_down(AT, R) {
                for &edge in &part.topology.face_edges[face as usize - 1] {
                    let it = &part.description.edges[edge as usize - 1];
                    let ends = [it.start, it.middle, it.end];
                    println!("P {what}: wall {face} edge {edge} {ends:.6?} {:.120}", format!("{:?}", it.curve));
                }
            }
        }
    }

    fn many(seed: u8) {
        use proptest::strategy::ValueTree;
        use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
        let begun = std::time::Instant::now();
        let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &[seed; 32]);
        let mut runner = TestRunner::new_with_rng(Config::default(), rng);
        let (mut cut, mut edges) = (0, 0);
        let mut far = [0; 3];
        let mut most = [0.0_f64; 3];
        let mut apart = [0; 2];
        while begun.elapsed().as_secs() < 420 {
            let Ok(tree) = made().new_tree(&mut runner) else { continue };
            let mut made = tree.current();
            made.ledge = None;
            if made.ports.is_empty() || made.meets() {
                continue;
            }
            let Some(part) = made.build() else { continue };
            let Some(foot) = read_one(&made, &part) else { continue };
            if foot.cuts.is_empty() {
                continue;
            }
            let (starts, ends) = (made.levels()[made.first()], made.levels()[made.first() + 1]);
            let ports = made.ports.iter().filter(|port| port.foot() < starts);
            let want = starts - ports.map(Port::top).fold(ends, f64::max);
            let each = each(&part, &foot);
            cut += 1;
            edges += each.len();
            for (edge, by) in &each {
                for n in 0..2 {
                    if (by[0] - by[n + 1]).abs() > 1e-5 {
                        apart[n] += 1;
                        println!("P apart {seed} edge {edge} {by:?} {made:?}");
                    }
                }
            }
            for n in 0..3 {
                let got = each.iter().map(|(_, by)| by[n]).fold(starts - ends, f64::min);
                let off = (got - want).abs();
                if off > 1e-5 {
                    far[n] += 1;
                    println!("P off {seed} way {n} {got} want {want} {made:?}");
                } else {
                    most[n] = most[n].max(off);
                }
            }
        }
        println!("P seed {seed}: {cut} cut holes, {edges} edges, off by more than 1e-5 {far:?}, else by at most {most:?}, edges apart {apart:?}");
    }

    #[test]
    fn zz_measure_37() {
        many(37);
    }
    #[test]
    fn zz_measure_38() {
        many(38);
    }
    #[test]
    fn zz_measure_39() {
        many(39);
    }
}
