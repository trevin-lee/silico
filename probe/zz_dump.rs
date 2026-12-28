
/// TEMPORARY: every face and edge of `part`, for its reading to be worked again by hand.
fn zz_dump(what: &str, part: &Part) {
    let at = |p: [f64; 3]| format!("{:.7} {:.7} {:.7}", p[0], p[1], p[2]);
    for (n, face) in (1..).zip(&part.description.faces) {
        let edges = &part.topology.face_edges[n - 1];
        println!("P {what} F{n} {:?} edges {edges:?}", face.surface);
    }
    for (n, edge) in (1..).zip(&part.description.edges) {
        let ends = &part.topology.edge_vertices[n - 1];
        println!(
            "P {what} E{n} {ends:?} [{}] [{}] [{}] {:?}",
            at(edge.start),
            at(edge.middle),
            at(edge.end),
            edge.curve
        );
    }
}

#[test]
fn zz_dump_the_seventh() {
    let turned = |long: f64, from: f64, to: f64| Turned { long, from, to };
    let made = Made {
        lengths: vec![
            turned(2.2, 7.0, 7.0),
            turned(4.0, 4.0, 4.5),
            turned(29.4, 3.4, 3.4),
            turned(2.5, 5.0, 5.0),
            turned(1.9, 3.4, 4.0),
        ],
        bottom: Bottom::Through,
        ports: vec![
            Port {
                level: -34.47101328847275,
                radius: 2.632502176680614,
                aside: 1.0174921980774758,
                way: 3.141592653589793,
                through: true,
            },
            Port {
                level: -28.656673971987516,
                radius: 1.7778231805565874,
                aside: -0.6546511967136642,
                way: 4.71238898038469,
                through: false,
            },
        ],
        ledge: None,
    };
    let part = made.build().unwrap();
    println!("P seventh {:?}", judge(&made, &part, 16.0));
    zz_dump("seventh", &part);
}
