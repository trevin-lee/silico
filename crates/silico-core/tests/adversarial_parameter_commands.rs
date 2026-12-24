//! Hostile calls of M7.5's parameter commands (docs/design/m7.0-parameters.md, section 6), by
//! name as a transport makes them: names and values of every shape, thousands of readers, and
//! a long random run of edits held at every step to a model of the block kept here, whose
//! rename is a word's replacement written over again, with no part of the code under test.

use std::sync::Arc;

use serde_json::{Value, json};
use silico_core::cache::Cache;
use silico_core::command::Sessions;
use silico_core::document::{MAX_PARAMETERS, NamingScheme};
use silico_core::fake::FakeKernel;
use tempfile::TempDir;

use crate::calls;
use crate::sessions::answer;

struct Opened {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
}

/// A document of these parameters (each its name, kind, and value's JSON) and a box whose
/// length is `length`, open as `s1`, a transaction begun.
fn opened(parameters: &[(String, &str, String)], length: &str) -> Opened {
    opened_of(
        parameters,
        &format!(
            r#"{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": {length}, "width": 20, "height": 10}}"#
        ),
    )
}

/// A document of these parameters and `features`, as [`opened`] opens one.
fn opened_of(parameters: &[(String, &str, String)], features: &str) -> Opened {
    let listed: Vec<String> = parameters
        .iter()
        .map(|(name, kind, value)| {
            format!(r#"{{"name": "{name}", "kind": "{kind}", "value": {value}}}"#)
        })
        .collect();
    let text = format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, "parameters": [{}], "features": [{features}]}}"#,
        NamingScheme::NUMBER,
        listed.join(", ")
    );
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let sessions =
        Sessions::with_cache_opener(Arc::new(FakeKernel::new(2).unwrap()), move |cache| {
            Cache::with_secret(cache, &secret)
        });
    let path = dir.path().join("a.silico");
    std::fs::write(&path, text).unwrap();
    answer(sessions.open(&path, false)).session.unwrap();
    let f = Opened {
        _dir: dir,
        sessions,
    };
    f.ok("begin", json!({}));
    f
}

fn length(name: &str, value: &str) -> (String, &'static str, String) {
    (name.to_owned(), "length", value.to_owned())
}

impl Opened {
    /// The command's envelope, its session `s1` and, for an edit, the revision now.
    fn call(&self, name: &str, mut request: Value) -> Value {
        request["session"] = json!("s1");
        let text = calls::call(&self.sessions, name, &request.to_string()).text;
        serde_json::from_str(&text).unwrap()
    }

    fn ok(&self, name: &str, request: Value) -> Value {
        let envelope = self.call(name, request);
        assert_eq!(envelope["ok"], true, "{name}: {envelope}");
        envelope["result"].clone()
    }

    fn revision(&self) -> Value {
        self.call("status", json!({}))["session"]["revision"].clone()
    }

    fn edit(&self, name: &str, mut request: Value) -> Value {
        request["revision"] = self.revision();
        self.call(name, request)
    }

    fn edited(&self, name: &str, request: Value) -> Value {
        let envelope = self.edit(name, request);
        assert_eq!(envelope["ok"], true, "{name}: {envelope}");
        envelope["result"].clone()
    }

    /// The refusal's first error, the document unchanged and still editable.
    fn refused(&self, name: &str, request: Value) -> Value {
        let (text, at) = (self.text(), self.revision());
        let envelope = self.edit(name, request);
        assert_eq!(envelope["ok"], false, "{name}: {envelope}");
        assert_eq!((self.text(), self.revision()), (text, at));
        let first = envelope["errors"][0].clone();
        assert!(!first["message"].as_str().unwrap().is_empty());
        assert!(first["message"].as_str().unwrap().len() < 1000, "{first}");
        first
    }

    fn text(&self) -> String {
        self.ok("text", json!({"feature": null, "revision": null}))["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn parameters(&self) -> Vec<Value> {
        self.ok("parameters", json!({"model": "current"}))["parameters"]
            .as_array()
            .unwrap()
            .clone()
    }
}

#[test]
fn hostile_names_are_refused_where_they_are_and_never_repeated_whole() {
    let f = opened(
        &[length("width", "40"), length("half", r#""=width / 2""#)],
        "10",
    );
    let long = "w".repeat(1 << 20);
    for name in [
        "",
        " width",
        "width ",
        "wid th",
        "w\u{0}",
        "w\n",
        "\u{202e}width",
        "wïdth",
        "ｗidth",
        "\"",
        "\\",
        "=width",
        "0",
        "-1",
        "parameters.width",
        "wid.th",
        "$ref",
        &long,
    ] {
        let add =
            json!({"parameter": {"name": name, "kind": "length", "value": 1}, "before": null});
        assert_eq!(
            f.refused("add_parameter", add)["parameter"],
            "parameter.name",
            "{name:.40}"
        );
        let to = f.refused(
            "rename_parameter",
            json!({"parameter": "width", "to": name}),
        );
        assert_eq!(to["parameter"], "to", "{name:.40}");
        for (command, request) in [
            (
                "set_parameter",
                json!({"parameter": name, "field": "value", "value": 1}),
            ),
            ("rename_parameter", json!({"parameter": name, "to": "x"})),
            ("remove_parameter", json!({"parameter": name})),
        ] {
            let error = f.refused(command, request);
            assert_eq!(error["parameter"], "parameter", "{command} {name:.40}");
            assert_eq!(error["code"], "invalid_input");
        }
        let before = f.refused(
            "add_parameter",
            json!({"parameter": {"name": "x", "kind": "length", "value": 1}, "before": name}),
        );
        assert_eq!(before["parameter"], "before", "{name:.40}");
        let field = f.refused(
            "set_parameter",
            json!({"parameter": "width", "field": name, "value": 1}),
        );
        assert_eq!(field["parameter"], "field", "{name:.40}");
    }
    // Every word the language keeps, in any case, and as `to` alike.
    for word in [
        "mm", "MM", "deg", "rad", "in", "pi", "PI", "sin", "Max", "e", "E",
    ] {
        let error = f.refused(
            "rename_parameter",
            json!({"parameter": "width", "to": word}),
        );
        assert_eq!(error["parameter"], "to", "{word}");
        assert!(
            error["message"].as_str().unwrap().contains("is reserved"),
            "{error}"
        );
    }
    // The longest name there is, taken, and its reader with it.
    let most = "w".repeat(64);
    f.edited(
        "rename_parameter",
        json!({"parameter": "width", "to": most}),
    );
    assert_eq!(f.parameters()[1]["expression"], format!("={most} / 2"));
}

#[test]
fn hostile_values_are_refused_at_the_parameter_and_leave_it_as_it_was() {
    let f = opened(
        &[
            length("width", "40"),
            ("n".to_owned(), "number", "2".to_owned()),
        ],
        r#""=width""#,
    );
    let deep = format!("={}width{}", "(".repeat(200), ")".repeat(200));
    let long = format!("={}", "width + ".repeat(200) + "width");
    let nested: Value = (0..60).fold(json!(1), |inner, _| json!([inner]));
    for value in [
        json!(null),
        json!(true),
        json!([40]),
        json!({"value": 40}),
        nested,
        json!(""),
        json!("40"),
        json!("40 mm"),
        json!("="),
        json!("=="),
        json!("=width"),
        json!("=half"),
        json!("=1 / 0"),
        json!("=sqrt(-1)"),
        json!("=width; 1"),
        json!(deep),
        json!(long),
        json!(0.0000001),
        json!(1e300),
        json!("=1e300 * 1e300"),
        json!("=30 deg"),
        // No length for the box, though the parameter takes it.
        json!(0),
        json!("=-1 mm"),
    ] {
        let error = f.refused(
            "set_parameter",
            json!({"parameter": "width", "field": "value", "value": value}),
        );
        let path = error["parameter"].as_str().unwrap();
        assert!(
            path == "parameters.width.value"
                || (path == "length" && error["feature"] == "k7f2qx3m"),
            "{error}"
        );
    }
    for value in [json!(3), json!(["note"]), json!({"note": null})] {
        let error = f.refused(
            "set_parameter",
            json!({"parameter": "width", "field": "note", "value": value}),
        );
        assert_eq!(error["parameter"], "parameters.width.note");
    }
    let nested: Value = (0..100).fold(json!(1), |inner, _| json!([inner]));
    let error = f.refused(
        "set_parameter",
        json!({"parameter": "width", "field": "value", "value": nested}),
    );
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("nest more than 64 deep"),
        "{error}"
    );
    // A note is any text, kept exactly.
    let note = "a\u{0}b\n\"\\\u{202e}\u{feff}ü".to_owned() + &"x".repeat(100_000);
    f.edited(
        "set_parameter",
        json!({"parameter": "width", "field": "note", "value": note}),
    );
    assert_eq!(f.parameters()[0]["note"], note);
    // Still set by the next one.
    f.edited(
        "set_parameter",
        json!({"parameter": "width", "field": "value", "value": "=20 mm * n"}),
    );
    assert_eq!(f.parameters()[0]["value"], 40);
}

#[test]
fn a_thousand_readers_are_read_renamed_and_refused_all_counted_and_a_hundred_listed() {
    // `w`, and 999 parameters each reading it many times over.
    let sum = format!("\"={}\"", vec!["w"; 200].join(" + "));
    let mut parameters = vec![length("w", "1")];
    parameters.extend((1..MAX_PARAMETERS).map(|i| length(&format!("p{i}"), &sum)));
    let f = opened(&parameters, r#""=w""#);
    let read = f.parameters();
    assert_eq!(read[0]["readers_total"], MAX_PARAMETERS);
    assert_eq!(read[0]["readers"].as_array().unwrap().len(), 100);
    assert_eq!(read[0]["readers"][99]["field"], "parameters.p100.value");
    assert!(read[1..].iter().all(|p| p["value"] == 200));
    let refused = f.edit("remove_parameter", json!({"parameter": "w"}));
    assert_eq!(refused["total"], MAX_PARAMETERS + 1);
    assert_eq!(refused["errors"].as_array().unwrap().len(), 100);
    let renamed = f.edited("rename_parameter", json!({"parameter": "w", "to": "u"}));
    assert_eq!(renamed["rewritten_total"], MAX_PARAMETERS);
    assert_eq!(renamed["rewritten"], read[0]["readers"]);
    // Every one rewritten, listed or not.
    let text = f.text();
    assert!(text.contains(r#""length": "=u""#));
    assert!(!text.contains("+ w") && text.contains(r#""=u + u"#));
    assert_eq!(f.parameters()[999]["value"], 200);
}

#[test]
fn a_thousand_of_one_name_give_their_readers_once() {
    // Refused, and answered in a size that's the sum of the two lists, not their product.
    let mut parameters = vec![length("w", "1"); 500];
    parameters.extend((0..500).map(|i| length(&format!("p{i}"), r#""=w""#)));
    let f = opened(&parameters, "10");
    let read = f.parameters();
    let counts: Vec<u64> = read
        .iter()
        .map(|p| p["readers_total"].as_u64().unwrap())
        .collect();
    assert_eq!(counts[0], 500);
    assert_eq!(counts.iter().sum::<u64>(), 500);
}

#[test]
fn a_document_of_expressions_that_each_read_every_parameter_is_read_and_its_answer_small() {
    // 248 names, a letter and a digit each, none reserved and no case twins, all read by each
    // expression: 1 KB of text, 248 readers. Sixty boxes of six: 360 expressions, 89,280
    // readers, of which 100 a name are listed, 24,800. (At the document's 16 MiB, unlisted,
    // they'd pass the response's limit, and it could never be read.)
    let names: Vec<String> = ('a'..='z')
        .flat_map(|c| (0..10).map(move |d| format!("{c}{d}")))
        .take(248)
        .collect();
    let all = format!("\"=max({})\"", names.join(", "));
    let parameters: Vec<_> = names.iter().map(|n| length(n, "1")).collect();
    let boxes: Vec<String> = (0..60)
        .map(|i| {
            format!(
                r#"{{"id": "b{i:07}", "type": "box", "v": 1, "name": "B", "position": [{all}, {all}, {all}], "length": {all}, "width": {all}, "height": {all}}}"#
            )
        })
        .collect();
    let f = opened_of(&parameters, &boxes.join(", "));
    let read = f.parameters();
    assert_eq!(read.len(), 248);
    for held in &read {
        assert_eq!(held["readers_total"], 360);
        assert_eq!(held["readers"].as_array().unwrap().len(), 100);
    }
}

/// The model's parameter: its name, its expression's words (or its plain number), and its
/// value in millimetres.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    name: String,
    /// The names of `=a + b + 1 mm`'s sum, none for a plain number.
    reads: Vec<String>,
    own: i64,
}

impl Held {
    fn text(&self) -> Value {
        if self.reads.is_empty() {
            json!(self.own)
        } else {
            json!(format!("={} + {} mm", self.reads.join(" + "), self.own))
        }
    }
}

/// The value of `name`, by its readings; none past `depth` (a cycle).
fn valued(block: &[Held], name: &str, depth: usize) -> Option<i64> {
    let held = block.iter().find(|h| h.name == name)?;
    let depth = depth.checked_sub(1)?;
    held.reads.iter().try_fold(held.own, |sum, read| {
        Some(sum + valued(block, read, depth)?)
    })
}

/// Each parameter as the model has it, against `parameters`' answer.
fn agree(f: &Opened, block: &[Held]) {
    let read = f.parameters();
    assert_eq!(read.len(), block.len());
    for (read, held) in read.iter().zip(block) {
        assert_eq!(read["name"], held.name);
        assert_eq!(
            read["value"].as_i64(),
            valued(block, &held.name, block.len()),
            "{read}"
        );
        let expression = &read["expression"];
        if held.reads.is_empty() {
            assert_eq!(expression, &Value::Null);
        } else {
            assert_eq!(expression, &held.text());
        }
        let readers: Vec<String> = block
            .iter()
            .filter(|h| h.reads.contains(&held.name))
            .map(|h| format!("parameters.{}.value", h.name))
            .collect();
        let given: Vec<&str> = read["readers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["field"].as_str().unwrap())
            .collect();
        assert_eq!(given, readers);
        assert_eq!(read["readers_total"], readers.len());
        assert_eq!(read["problem"], Value::Null);
    }
}

#[test]
fn a_thousand_random_edits_agree_with_a_model_of_the_block_and_undo_to_the_start() {
    // A linear congruential generator (Knuth's MMIX), its high bits: the same run every time.
    let mut state = 20_261_224_u64;
    let mut below = |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(state >> 33).unwrap() % n
    };
    let f = opened(&[], "10");
    let start = f.text();
    // Few names, some one another's prefixes and case twins, so clashes are common.
    let names = ["a", "ab", "A", "b", "b1", "_", "mm1", "width", "Width"];
    let mut block: Vec<Held> = Vec::new();
    let (mut taken, mut refused) = (0, 0);
    for step in 0..1000 {
        let mut name = || names[below(names.len())].to_owned();
        let (subject, other) = (name(), name());
        let reads: Vec<String> = (0..step % 3).map(|_| name()).collect();
        let own = i64::try_from(1 + below(99)).unwrap();
        let at = block.iter().position(|h| h.name == subject);
        let clash = |block: &[Held], name: &str, but: Option<usize>| {
            block
                .iter()
                .enumerate()
                .any(|(i, h)| Some(i) != but && h.name.eq_ignore_ascii_case(name))
        };
        let mut next = block.clone();
        let (command, request, model_takes) = match below(5) {
            0 | 1 => {
                let held = Held {
                    name: subject.clone(),
                    reads,
                    own,
                };
                let before = block.iter().position(|h| h.name == other);
                let request = json!({
                    "parameter": {"name": subject, "kind": "length", "value": held.text()},
                    "before": before.map(|_| &other),
                });
                next.insert(before.unwrap_or(block.len()), held);
                ("add_parameter", request, !clash(&block, &subject, None))
            }
            2 => {
                let held = Held {
                    name: subject.clone(),
                    reads,
                    own,
                };
                let request = json!({"parameter": subject, "field": "value", "value": held.text()});
                if let Some(at) = at {
                    next[at] = held;
                }
                ("set_parameter", request, at.is_some())
            }
            3 => {
                for held in &mut next {
                    for read in &mut held.reads {
                        if *read == subject {
                            read.clone_from(&other);
                        }
                    }
                }
                if let Some(at) = at {
                    next[at].name.clone_from(&other);
                }
                (
                    "rename_parameter",
                    json!({"parameter": subject, "to": other}),
                    at.is_some() && !clash(&block, &other, at),
                )
            }
            _ => {
                if let Some(at) = at {
                    next.remove(at);
                }
                (
                    "remove_parameter",
                    json!({"parameter": subject}),
                    at.is_some() && !block.iter().any(|h| h.reads.contains(&subject)),
                )
            }
        };
        // Taken only where every parameter left has a value: none unknown, none in a cycle.
        let takes = model_takes
            && next
                .iter()
                .all(|h| valued(&next, &h.name, next.len()).is_some());
        let envelope = f.edit(command, request.clone());
        assert_eq!(
            envelope["ok"], takes,
            "step {step}: {command} {request} on {block:?}: {envelope}"
        );
        if takes {
            taken += 1;
            assert_eq!(
                envelope["result"]["changed"],
                next != block,
                "{command} {request}"
            );
            block = next;
        } else {
            refused += 1;
        }
        agree(&f, &block);
    }
    assert!(taken > 200 && refused > 200, "{taken} taken, {refused} not");
    while f.text() != start {
        f.edited("undo", json!({"to": null}));
    }
    assert!(f.parameters().is_empty());
}
