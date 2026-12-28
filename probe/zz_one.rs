
#[test]
fn zz_one() {
    let port = |level: f64, radius: f64, aside: f64, way: f64| Port {
        level,
        radius,
        aside,
        way,
        through: true,
    };
    let big = port(-8.725741845320757, 3.8089005519075334, -1.5145993406970144, 4.71238898038469);
    let small = port(-6.429322732911201, 0.7265293474008392, 1.6961849165908014, 1.2837160822873894);
    let lid = bar(0.0, 10.0, 4.5);
    for (what, ports) in [
        ("both", vec![big.clone(), small.clone()]),
        ("both, the other first", vec![small, big.clone()]),
        ("the big one", vec![big]),
    ] {
        let made = Made {
            lengths: vec![
                Turned { long: 3.9, from: 7.0, to: 6.0 },
                Turned { long: 4.9, from: 3.4, to: 3.4 },
            ],
            bottom: Bottom::Ball,
            ports,
            ledge: None,
        };
        let part = made.build().unwrap();
        println!("Q {what}: judged {:?}", judge(&made, &part, 16.0));
        let over = Entry::Walls(vec![wall(0, lid.round(AT, 4.5))]);
        for top in part.rounds_down(AT, R) {
            let entries = [over.clone(), Entry::Walls(vec![wall(1, top)])];
            let got = read_across(&[&lid, &part], &entries, 8.0, 12.0, None);
            if let Ok(stacks) = got {
                let (parts, foot) = ([&lid, &part], tapped(&stacks[0]));
                println!("Q   by {top}: {:?} {:?}", whole_to(&parts, foot), end_of(&parts, foot));
            }
        }
        for (n, edge) in part.description.edges.iter().enumerate() {
            let ends = [edge.start, edge.middle, edge.end];
            if !ends.iter().any(|at| (-8.9..-8.7).contains(&at[2])) {
                continue;
            }
            let number = u32::try_from(n + 1).unwrap();
            let on: Vec<(usize, &Surface)> = (1..)
                .zip(&part.topology.face_edges)
                .filter(|(_, edges)| edges.contains(&number))
                .map(|(face, _)| (face, &part.description.faces[face - 1].surface))
                .collect();
            let off = ends.map(|[x, y, z]| [libm::hypot(x - AT[0], y - AT[1]), z]);
            println!("Q   edge {number} {:?} long {:.9} off and z {off:?} on {on:?}", edge.curve, edge.length);
        }
    }
}
