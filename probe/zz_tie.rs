
/// Two grooves alike, each round a hole, one on either side of a line midway: which is named?
#[test]
fn zz_tie() {
    let (mut first, mut other) = (0, 0);
    for n in 0..80u32 {
        let along = 0.1 * f64::from(n) + if n % 2 == 0 { 0.0 } else { 47.3 };
        let is_x = n % 4 < 2;
        let at = |by: f64| if is_x { [along + by, 3.0] } else { [3.0, along + by] };
        let [x, y] = at(0.0);
        let mut plate = Part::block([x - 60.0, y - 60.0, -10.0], [120.0, 120.0, 20.0]);
        let groove = make(&Primitive::Torus {
            major_radius: 6.0,
            minor_radius: 2.0,
        });
        let groove = groove.unwrap();
        for by in if n % 8 < 4 { [-20.0, 20.0] } else { [20.0, -20.0] } {
            let [x, y] = at(by);
            let cut = translate(&groove, [x, y, 0.0]).unwrap().shape;
            plate = plate.bored([x, y], 5.0, -11.0, 11.0).less(&cut);
        }
        let own = [plate.flat(2, -10.0), plate.flat(2, 10.0)];
        let count = u32::try_from(plate.description.faces.len()).unwrap();
        let is_ring = |face: &u32| {
            let face = &plate.description.faces[*face as usize - 1];
            matches!(face.surface, Surface::Torus { .. })
        };
        let rings: Vec<u32> = (1..=count).filter(is_ring).collect();
        let ask = |except: &[u32]| nearest(&plate.shape, line([x, y, -10.0], [x, y, 9.0], except));
        let found = ask(&own);
        let alone = rings.iter().map(|ring| {
            let others: Vec<u32> = (1..=count).filter(|face| face != ring).collect();
            ask(&others).distance
        });
        let alone: Vec<f64> = alone.collect();
        if found.face == rings[0] { first += 1 } else { other += 1 }
        println!("T {along:.1} {is_x}: {rings:?} alone {alone:?}, named {} at {}", found.face, found.distance);
    }
    println!("T the first by number {first} times, another {other}");
}
