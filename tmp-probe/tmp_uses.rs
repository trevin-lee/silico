//! Breaks one statement at a time of a good STEP file that says where a shape goes, and prints
//! each file that then reads otherwise with nothing named, or that ends the worker.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use silico_core::step_worker::{StepReader, StepWorkers};
use silico_protocol::vec3::dot;
use silico_protocol::{Blob, StepCame, StepRead};
use std::time::Instant;
const KINDS: [&str; 14] = [
    "ADVANCED_BREP_SHAPE_REPRESENTATION", "SHAPE_REPRESENTATION", "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION",
    "ITEM_DEFINED_TRANSFORMATION", "MAPPED_ITEM", "NEXT_ASSEMBLY_USAGE_OCCURRENCE", "PRODUCT_DEFINITION_SHAPE",
    "REPRESENTATION_MAP", "SHAPE_DEFINITION_REPRESENTATION", "SHAPE_REPRESENTATION_RELATIONSHIP",
    "REPRESENTATION_RELATIONSHIP", "CAMERA_USAGE", "CAMERA_IMAGE", "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
];
fn where_all(read: &StepRead) -> Vec<[i64; 4]> {
    let mut all: Vec<[i64; 4]> = read.placed().map(|(at, shape)| match &shape.came {
        StepCame::Solid(s) => {
            let c = s.summary.center;
            let p = at.place.0.map(|[x, y, z, by]| ((dot([x, y, z], c) + by) * 1e4).round() as i64);
            [(s.summary.volume * 10.0).round() as i64, p[0], p[1], p[2]]
        }
        _ => [i64::MIN; 4],
    }).collect();
    all.sort();
    all
}
fn near(a: &[[i64; 4]], b: &[[i64; 4]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 2))
}
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let most: f64 = std::env::args().nth(2).unwrap().parse().unwrap();
    let text: Vec<u8> = std::fs::read(&path).unwrap();
    let start = Instant::now();
    let mut statements: Vec<(usize, usize, String)> = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if text[at] == b'#' && (at == 0 || text[at - 1] == b'\n') {
            let mut end = at;
            let mut quoted = false;
            while end < text.len() && (quoted || text[end] != b';') {
                quoted ^= text[end] == b'\'';
                end += 1;
            }
            let says = &text[at..end];
            if let Some(eq) = says.iter().position(|&b| b == b'=') {
                let from = at + eq + 1 + says[eq + 1..].iter().take_while(|b| b.is_ascii_whitespace()).count();
                let body = &text[from..end];
                let several = body.first() == Some(&b'(');
                let from = from + if several { 1 + body[1..].iter().take_while(|b| b.is_ascii_whitespace()).count() } else { 0 };
                let kind: String = text[from..end].iter().take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || **b == b'_').map(|&b| b as char).collect();
                if KINDS.contains(&kind.as_str()) {
                    statements.push((from, end, kind));
                }
            }
            at = end;
        }
        at += 1;
    }
    let shell = {
        let s = String::from_utf8_lossy(&text);
        let k = s.find("CLOSED_SHELL").unwrap();
        let line = s[..k].rfind('#').unwrap();
        s[line..].chars().take_while(|c| *c == '#' || c.is_ascii_digit()).collect::<String>()
    };
    let workers = StepWorkers::new();
    let read = |bytes: Vec<u8>| workers.read_step(Blob::inline(bytes), &|_| {}).map(|(read, _)| read);
    let good = read(text.clone()).unwrap();
    let places = where_all(&good);
    let named = good.left_out.total;
    let (mut tried, mut refused, mut said, mut same, mut silent, mut ended) = (0, 0, 0, 0, 0, 0);
    let total = statements.len();
    // The kinds in turn, so none is left for want of time.
    let mut order: Vec<usize> = Vec::new();
    let mut by: std::collections::BTreeMap<&str, Vec<usize>> = Default::default();
    for (n, s) in statements.iter().enumerate() { by.entry(&s.2).or_default().push(n); }
    let mut k = 0;
    while order.len() < total {
        for all in by.values() { if let Some(&n) = all.get(k) { order.push(n); } }
        k += 1;
    }
    'all: for n in order {
        let (from, end, _) = &statements[n];
        let says = &text[*from..*end];
        let mut ways: Vec<Vec<u8>> = vec![[b"X", says].concat()];
        let mut i = 0;
        while i < says.len() {
            if says[i] == b'#' {
                let len = 1 + says[i + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
                for other in ["$", shell.as_str()] {
                    ways.push([&says[..i], other.as_bytes(), &says[i + len..]].concat());
                }
                i += len;
            } else { i += 1; }
        }
        for way in ways {
            if start.elapsed().as_secs_f64() > most { break 'all; }
            tried += 1;
            let file = [&text[..*from], &way, &text[*end..]].concat();
            let how = String::from_utf8_lossy(&way).chars().take(160).collect::<String>();
            match read(file) {
                Err(e) if e.code() == silico_core::ErrorCode::InvalidInput => refused += 1,
                Err(e) => { ended += 1; println!("  ENDED {how}: {}", e.to_string().chars().take(200).collect::<String>()); }
                Ok(r) if r.left_out.total > named => said += 1,
                Ok(r) if near(&where_all(&r), &places) => same += 1,
                Ok(r) => { silent += 1; println!("  SILENT {how}: {} of {}", r.solids.len(), places.len()); }
            }
        }
    }
    println!("{path}: {total} statements, {tried} broken: {refused} refused, {said} named, {same} the same, {silent} SILENT, {ended} ENDED; {:.0} s", start.elapsed().as_secs_f64());
}
