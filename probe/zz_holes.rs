
/// TEMPORARY: many holes, and each kind of wrong reading by its smallest example.
fn zz_many(seed: u8) {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
    let limit = std::time::Duration::from_secs(
        std::env::var("ZZ_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(600),
    );
    let begun = std::time::Instant::now();
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &[seed; 32]);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let mut wrong: std::collections::BTreeMap<String, (usize, Vec<(usize, String)>)> = Default::default();
    let mut tried = 0;
    let (mut ported, mut opened, mut not_cut) = (0, 0, 0);
    let (mut ledged, mut rooted, mut ledged_wide) = (0, 0, 0);
    let nuts = [8.6, 9.0, 10.5, 13.0, 16.0];
    while begun.elapsed() < limit {
        let Ok(tree) = made().new_tree(&mut runner) else {
            println!("P too many turned away");
            continue;
        };
        let made = tree.current();
        let across = nuts[tried % nuts.len()];
        tried += 1;
        ported += usize::from(!made.ports.is_empty());
        opened += usize::from(made.is_opened());
        ledged += usize::from(made.ledge.is_some());
        rooted += usize::from(made.ledge.is_some_and(|ledge| ledge.root > 0.0));
        ledged_wide += usize::from(made.ledge.is_some_and(|ledge| ledge.wide > R));
        let made_too = made.clone();
        let judged = std::panic::catch_unwind(move || match made_too.build() {
            Some(part) => judge(&made_too, &part, across),
            None => Err("not cut".to_owned()),
        });
        let what = match judged {
            Ok(Ok(())) => continue,
            // OCCT's refusal, and no reading: counted apart.
            Ok(Err(what)) if what == "not cut" => {
                not_cut += 1;
                println!("P turned away: {made:?}");
                continue;
            }
            Ok(Err(what)) => what,
            Err(panic) => format!(
                "panicked: {}",
                panic.downcast_ref::<String>().cloned().unwrap_or_default()
            ),
        };
        let kind: String = what.chars().filter(|c| !c.is_ascii_digit()).take(60).collect();
        let size = made.lengths.len() + 2 * made.ports.len() + usize::from(made.ledge.is_some());
        let said = format!("{what} || levels {:?} nut {across} {made:?}", made.levels());
        let entry = wrong.entry(kind).or_default();
        entry.0 += 1;
        entry.1.push((size, said));
        entry.1.sort();
        entry.1.truncate(12);
    }
    println!("P seed {seed}: {tried} holes, {ported} with a port, {opened} opened by one, {ledged} with a ledge, {rooted} of them rounded and {ledged_wide} in a wider part, {not_cut} not cut, {} read wrong", wrong.values().map(|w| w.0).sum::<usize>());
    for (kind, (count, said)) in wrong {
        for (_, said) in said {
            println!("P {count} of [{kind}]: {}", said.chars().take(2200).collect::<String>());
        }
    }
}

#[test]
fn zz_new_40() {
    zz_many(40);
}
#[test]
fn zz_new_41() {
    zz_many(41);
}
#[test]
fn zz_new_42() {
    zz_many(42);
}
#[test]
fn zz_new_43() {
    zz_many(43);
}
#[test]
fn zz_old_44() {
    zz_many(44);
}
#[test]
fn zz_old_45() {
    zz_many(45);
}
#[test]
fn zz_old_46() {
    zz_many(46);
}
#[test]
fn zz_old_47() {
    zz_many(47);
}

#[test]
fn zz_more_48() {
    zz_many(48);
}

#[test]
fn zz_more_49() {
    zz_many(49);
}

#[test]
fn zz_more_50() {
    zz_many(50);
}

#[test]
fn zz_more_51() {
    zz_many(51);
}

#[test]
fn zz_last_52() {
    zz_many(52);
}

#[test]
fn zz_last_53() {
    zz_many(53);
}

#[test]
fn zz_last_54() {
    zz_many(54);
}

#[test]
fn zz_last_55() {
    zz_many(55);
}

/// TEMPORARY: what OCCT leaves of an edge that a port's middle is all but level with.
#[test]
fn zz_last_near() {
    let lid = bar(0.0, 10.0, 4.5);
    for off in [-1e-3, -2.5e-4, -1.33e-4, 0.0, 1.33e-4, 2.5e-4, 1e-3] {
        let made = Made {
            lengths: vec![Turned { long: 20.5, from: R, to: R }],
            bottom: Bottom::Neck,
            ports: vec![Port {
                level: -20.5 + off,
                radius: 0.770_853,
                aside: -1.073_044,
                way: FRAC_PI_2,
                through: true,
            }],
            ledge: None,
        };
        let part = made.build().unwrap();
        for face in part.rounds_down(AT, R) {
            for &edge in &part.topology.face_edges[face as usize - 1] {
                let it = &part.description.edges[edge as usize - 1];
                let levels = [it.start[2], it.middle[2], it.end[2]].map(|z| (z + 20.5) * 1e6);
                println!("P near {off:e}: face {face} edge {edge} nm from the end {levels:.1?} {:.60}", format!("{:?}", it.curve));
            }
        }
        let walls = [wall(0, lid.round(AT, 4.5)), wall(1, highest(&part).unwrap())];
        let entries = walls.map(|wall| Entry::Walls(vec![wall]));
        let parts = [&lid, &part];
        let faults = read_across(&parts, &entries, 6.0, 12.0, Some(16.0)).map_err(|r| r.faults);
        println!("P near {off:e}: clamped {:.300}", format!("{faults:?}"));
        let stacks = read_across(&parts, &entries, 8.0, 12.0, None).unwrap();
        let foot = tapped(&stacks[0]);
        println!("P near {off:e}: tapped {:?} {:?}", whole_to(&parts, foot), end_of(&parts, foot));
    }
}
