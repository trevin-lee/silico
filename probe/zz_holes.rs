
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
    let mut wrong: std::collections::BTreeMap<String, (usize, usize, String)> = Default::default();
    let mut tried = 0;
    let nuts = [8.6, 9.0, 10.5, 13.0, 16.0];
    while begun.elapsed() < limit {
        let Ok(tree) = made().new_tree(&mut runner) else {
            println!("P too many turned away");
            continue;
        };
        let made = tree.current();
        let across = nuts[tried % nuts.len()];
        tried += 1;
        let made_too = made.clone();
        let judged = std::panic::catch_unwind(move || judge(&made_too, across));
        let what = match judged {
            Ok(Ok(())) => continue,
            Ok(Err(what)) => what,
            Err(panic) => format!(
                "panicked: {}",
                panic.downcast_ref::<String>().cloned().unwrap_or_default()
            ),
        };
        let kind: String = what.chars().filter(|c| !c.is_ascii_digit()).take(60).collect();
        let size = made.lengths.len() + 2 * made.ports.len() + usize::from(made.ledge.is_some());
        let said = format!("{what} || levels {:?} nut {across} {made:?}", made.levels());
        let entry = wrong.entry(kind).or_insert((0, usize::MAX, String::new()));
        entry.0 += 1;
        if size < entry.1 {
            entry.1 = size;
            entry.2 = said;
        }
    }
    println!("P seed {seed}: {tried} holes, {} wrong", wrong.values().map(|w| w.0).sum::<usize>());
    for (kind, (count, _, said)) in wrong {
        println!("P {count} of [{kind}]: {}", said.chars().take(2200).collect::<String>());
    }
}

#[test]
fn zz_many_1() {
    zz_many(1);
}
#[test]
fn zz_many_2() {
    zz_many(2);
}
#[test]
fn zz_many_3() {
    zz_many(3);
}
#[test]
fn zz_many_4() {
    zz_many(4);
}
