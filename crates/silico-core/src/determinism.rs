//! What this crate's determinism references share: the generator their inputs come from, and
//! how what they come to is held to a file of `tests/determinism/`, which every checked
//! platform must give byte for byte (ARCHITECTURE.md, invariant 5).

/// A small generator of integers alone, the same on every platform. The references' inputs
/// are its numbers, so a change to it is a change to each of them.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(crate) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Holds `text` to the reference `file`, or, where the environment has `rewrite`, writes it
/// there.
#[track_caller]
pub(crate) fn hold(file: &str, rewrite: &str, text: &str) {
    let path = format!(
        "{}/../../tests/determinism/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os(rewrite).is_some() {
        std::fs::write(path, text).unwrap();
        return;
    }
    let reference = std::fs::read_to_string(&path).unwrap();
    if reference == text {
        return;
    }
    let want: Vec<&str> = reference.lines().collect();
    let got: Vec<&str> = text.lines().collect();
    let differing: Vec<String> = want
        .iter()
        .zip(&got)
        .filter(|(want, got)| want != got)
        .map(|(want, got)| format!("reference {want}\n     this {got}"))
        .collect();
    let first = differing.iter().take(5).cloned().collect::<Vec<_>>();
    panic!(
        "{} of {} lines differ from {path} (first 5):\n{}",
        differing.len() + want.len().abs_diff(got.len()),
        want.len(),
        first.join("\n")
    );
}
