//! The tree and the printer, from inside: every print reads back to the tree it was printed
//! from (section 3.3), over the grammar's rows and a generated set; and the deepest texts
//! the byte limit lets through are read without exhausting a thread's stack.

use super::parse::{Form, Node};
use super::*;

/// The tree's shape, without its columns: `(+ (n 1) (name w))`.
fn shape(node: &Node) -> String {
    let unit =
        |u: &Option<parse::Suffix>| u.map(|u| format!(" {}", u.word.word())).unwrap_or_default();
    match &node.kind {
        Form::Number {
            plain,
            value,
            unit: u,
        } => {
            format!("(n {plain} {:x}{})", value.to_bits(), unit(u))
        }
        Form::Pi => "pi".to_owned(),
        Form::Name(name) => format!("(name {name})"),
        Form::Group { inner, unit: u } => format!("(group {}{})", shape(inner), unit(u)),
        Form::Call {
            function,
            arguments,
            unit: u,
        } => format!(
            "({} {}{})",
            function.name(),
            arguments.iter().map(shape).collect::<Vec<_>>().join(" "),
            unit(u)
        ),
        Form::Negate(inner) => format!("(neg {})", shape(inner)),
        Form::Binary { op, left, right } => {
            format!("({} {} {})", op.symbol(), shape(left), shape(right))
        }
    }
}

fn round_trip(source: &str) {
    let first = Expression::parse(source).unwrap_or_else(|e| panic!("{source}: {}", e.message()));
    let again = Expression::parse(first.canonical())
        .unwrap_or_else(|e| panic!("{} (from {source}): {}", first.canonical(), e.message()));
    assert_eq!(shape(&first.tree), shape(&again.tree), "{source}");
    assert_eq!(first.canonical(), again.canonical(), "{source}");
}

/// Each of the grammar's rows and the printer's forms reads back as it was printed.
#[test]
fn every_row_prints_back_to_its_tree() {
    for source in [
        "=-2^2",
        "=2^3^2",
        "=2^-1",
        "=-a * b",
        "=4 / 2 mm",
        "=(pi / 3) rad",
        "=max(n, 2) mm",
        "=round(n / 2) mm",
        "=8 - 2 + width",
        "=width + 8 - 2",
        "=max(1, 2)",
        "=sin (30 deg)",
        "=( width-8 )/2",
        "=-(2 mm)^2",
        "=--8",
        "=2 - -8",
        "=2^-1^2",
        "=a^-b^-c",
        "=((((1))))",
        "=1e3 + .5 + 1. + 1.50 + 007 + 2.5e-3",
        "=atan2(1 in, -3 cm) + 1 rad",
        "=hypot(3, 4) ft",
        "=min(a, b, c, -d)",
        "=-pi",
        "=pow(2, 0.5)",
        "=sqrt(a * b) + abs(-c)",
    ] {
        round_trip(source);
    }
}

/// `"=( width-8 )/2"` is written `"=(width - 8) / 2"` (section 3.3), and each number form
/// as its plain decimal.
#[test]
fn the_printer_writes_its_one_spelling() {
    for (source, written) in [
        ("=( width-8 )/2", "=(width - 8) / 2"),
        ("= width ", "=width"),
        ("=1e3", "=1000"),
        ("=.5", "=0.5"),
        ("=1.", "=1"),
        ("=1.50", "=1.5"),
        ("=007", "=7"),
        ("=2.5e-3", "=0.0025"),
        ("=0.0", "=0"),
        ("=00.000e5", "=0"),
        ("=1E+2", "=100"),
        ("=12.5e-1", "=1.25"),
        ("=-2^2", "=-2 ^ 2"),
        ("=sin (30deg)", "=sin(30 deg)"),
        ("=max(1,2,3)mm", "=max(1, 2, 3) mm"),
        ("=-(2mm)^2", "=-(2 mm) ^ 2"),
        ("=(pi/3)rad", "=(pi / 3) rad"),
    ] {
        let expression = Expression::parse(source).unwrap();
        assert_eq!(expression.canonical(), written, "{source}");
        round_trip(source);
    }
}

/// A small generator of integers alone, the same on every platform.
pub(super) struct Rng(pub(super) u64);

impl Rng {
    pub(super) fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A text the grammar reads, of about `budget` atoms, spelled with random spacing.
pub(super) fn generated(rng: &mut Rng, budget: u32) -> String {
    let space = |rng: &mut Rng| if rng.below(3) == 0 { " " } else { "" };
    let units = ["mm", "cm", "m", "in", "ft", "deg", "rad"];
    let atom = |rng: &mut Rng| -> String {
        match rng.below(6) {
            0 => format!("{}", rng.below(1000)),
            1 => format!("{}.{:03}e{}", rng.below(100), rng.below(1000), rng.below(5)),
            2 => format!(".{}", rng.below(100) + 1),
            3 => "pi".to_owned(),
            4 => ["a", "width", "n_2", "_x"][rng.below(4) as usize].to_owned(),
            _ => format!("{} {}", rng.below(90) + 1, units[rng.below(7) as usize]),
        }
    };
    if budget <= 1 {
        return atom(rng);
    }
    let (s1, s2) = (space(rng), space(rng));
    match rng.below(7) {
        0 => {
            let ops = ["+", "-", "*", "/", "^"];
            let op = ops[rng.below(5) as usize];
            let mut left = generated(rng, budget / 2);
            // A unit word is no `^`'s base (section 2.2): one in parentheses is.
            if op == "^" && units.iter().any(|unit| left.ends_with(unit)) {
                left = format!("({left})");
            }
            format!("{left}{s1}{op}{s2}{}", generated(rng, budget / 2))
        }
        1 => format!("-{}", generated(rng, budget - 1)),
        2 => format!("({s1}{}{s2})", generated(rng, budget - 1)),
        3 => format!(
            "({}){s1}{}",
            generated(rng, budget - 1),
            units[rng.below(7) as usize]
        ),
        4 => {
            let functions = ["sin", "sqrt", "abs", "floor", "exp", "round", "ln"];
            format!(
                "{}{s1}({})",
                functions[rng.below(7) as usize],
                generated(rng, budget - 1)
            )
        }
        5 => {
            let functions = ["atan2", "pow", "hypot", "min", "max"];
            format!(
                "{}({},{s2}{})",
                functions[rng.below(5) as usize],
                generated(rng, budget / 2),
                generated(rng, budget / 2)
            )
        }
        _ => format!("{} {s2}+ {}", generated(rng, budget / 2), atom(rng)),
    }
}

/// The tree's depth as section 2.6 counts it, from the tree: each parenthesis, each
/// function's arguments, each unary minus, and each `^`'s right side.
fn tree_depth(node: &Node) -> usize {
    match &node.kind {
        Form::Number { .. } | Form::Pi | Form::Name(_) => 0,
        Form::Group { inner, .. } | Form::Negate(inner) => 1 + tree_depth(inner),
        Form::Call { arguments, .. } => 1 + arguments.iter().map(tree_depth).max().unwrap_or(0),
        Form::Binary {
            op: parse::Op::Power,
            left,
            right,
        } => tree_depth(left).max(1 + tree_depth(right)),
        Form::Binary { left, right, .. } => tree_depth(left).max(tree_depth(right)),
    }
}

/// Every generated text that reads prints back to its tree, and its print prints itself;
/// and the depth counted from its tokens is its tree's.
#[test]
fn generated_texts_print_back_to_their_trees() {
    let mut rng = Rng(0x7e57_e4e5);
    let mut read = 0;
    for _ in 0..5000 {
        let budget = 1 + rng.below(24) as u32;
        let source = format!("={}", generated(&mut rng, budget));
        if let Ok(expression) = Expression::parse(&source) {
            round_trip(&source);
            let tokens = lex::tokens(source.get(1..).unwrap()).unwrap();
            assert_eq!(
                parse::depth(&tokens),
                tree_depth(&expression.tree),
                "{source}"
            );
            read += 1;
        }
    }
    // Most read: the generator writes the grammar, but `^` of `^` and a depth past 64 can
    // be refused.
    assert!(read > 4500, "{read} of 5000 read");
}

/// The deepest texts the byte limit lets through, read on a thread with Rust's default
/// stack for spawned threads (2 MiB), as a session's thread is: each refused for its depth,
/// not by exhausting the stack.
#[test]
fn the_deepest_texts_under_the_byte_limit_are_refused_for_their_depth() {
    let texts = [
        (format!("={}1", "-".repeat(999)), 999),
        (format!("={}1{}", "(".repeat(499), ")".repeat(499)), 499),
        (format!("={}1{}", "sin(".repeat(199), ")".repeat(199)), 199),
        (format!("=2{}", "^2".repeat(499)), 499),
        (format!("=2{}", "^-2".repeat(333)), 666),
        (format!("={}1{}", "-(".repeat(250), ")".repeat(250)), 500),
        // Unclosed: refused at the level past 64, the depth the whole text reaches.
        (format!("={}1", "(".repeat(900)), 900),
    ];
    // And the longest chains the printed limit lets through, read and evaluated: 250 terms
    // deep on the left.
    let chains = [
        format!("=1{}", "+1".repeat(249)),
        format!("=1{}", "*1".repeat(249)),
        format!("=1{}", "-1".repeat(249)),
        format!("=1 mm{}", "/1".repeat(248)),
    ];
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            for (text, depth) in &texts {
                let error = Expression::parse(text).unwrap_err();
                assert!(
                    error.message().ends_with(&format!(
                        "nests {depth} deep, more than the 64 an expression may"
                    )),
                    "{}",
                    error.message()
                );
            }
            for text in &chains {
                let expression = Expression::parse(text).unwrap();
                let none: &[(&str, Quantity)] = &[];
                expression.evaluate(none).unwrap();
                round_trip(text);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Depth counts each parenthesis, each function's arguments, each unary minus, and each
/// `^`'s right side: 64 of them read, 65 don't, the refusal giving the depth.
#[test]
fn depth_is_counted_as_the_design_counts_it() {
    let at = |depth: usize| -> [String; 4] {
        [
            format!("={}1", "-".repeat(depth)),
            format!("={}1{}", "(".repeat(depth), ")".repeat(depth)),
            format!("={}30 deg{}", "abs(".repeat(depth), ")".repeat(depth)),
            format!("=1{}", "^1".repeat(depth)),
        ]
    };
    for text in at(64) {
        Expression::parse(&text).unwrap_or_else(|e| panic!("{text}: {}", e.message()));
    }
    for text in at(65) {
        let error = Expression::parse(&text).unwrap_err();
        assert!(
            error
                .message()
                .ends_with("nests 65 deep, more than the 64 an expression may"),
            "{}",
            error.message()
        );
    }
    // Mixed: -( counts two a level.
    let text = format!("={}1{}", "-(".repeat(33), ")".repeat(33));
    let error = Expression::parse(&text).unwrap_err();
    assert!(
        error.message().contains("nests 66 deep"),
        "{}",
        error.message()
    );
}

#[test]
fn a_rename_replaces_the_words_that_name_the_parameter_and_no_other() {
    for (text, from, to, renamed) in [
        ("=w", "w", "depth", Some("=depth")),
        ("=w * w - w2 + wide", "w", "d", Some("=d * d - w2 + wide")),
        // In a group, under a minus, on both sides, and in each argument of a call.
        (
            "=-(w + 1 mm) / max(2 * w, abs(w), 3 mm)",
            "w",
            "d",
            Some("=-(d + 1 mm) / max(2 * d, abs(d), 3 mm)"),
        ),
        ("=3 * pitch - 2 mm", "w", "d", None),
        // Names are exact.
        ("=Width / 2", "width", "d", None),
        ("=2 in + a", "a", "b", Some("=2 in + b")),
    ] {
        let expression = Expression::parse(text).unwrap();
        assert_eq!(
            expression.renamed(from, to).as_deref(),
            renamed,
            "{text}: {from} to {to}"
        );
        // Its own text is as it was.
        assert_eq!(expression.canonical(), text);
    }
}
