//! What a feature's timeline item shows of the rebuild ([`Step`], [`step_of_each`]): its
//! health once none is running, and while one runs, its feature's state as `status` says it.
//! Both apps' timelines draw from it (the egui app's `timeline`, and the GPUI app's as it's
//! ported).

use std::collections::BTreeMap;

use silico_core::command::{Rebuild, RebuildState, Revision, StepState};
use silico_core::document::FeatureId;
use silico_core::timeline::{Entry, Health};

/// What a feature's item shows of the rebuild.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// No rebuild running (or the feature suppressed): its health, as the newest timeline
    /// marks it.
    Settled(Health),
    /// Built in the running rebuild, as `status` says it (its solid made, or kept from
    /// before; a sketch, solved).
    Built,
    /// A step of it running, as `status` says it.
    Running,
    /// Not known to be built: not started, between its steps, or failed (said once the
    /// rebuild ends).
    Queued,
}

impl Step {
    /// Its words, after the feature's type (the item's description, and its tooltip's).
    pub fn words(self) -> &'static str {
        match self {
            Step::Settled(health) => crate::words::health_words(health),
            Step::Built => "Built",
            Step::Running => "Rebuilding",
            Step::Queued => "Queued",
        }
    }
}

/// What each of `entries`, the document's features at revision `listed` (the timeline's
/// `revision`), shows of `rebuild`, the session's, as `status` gives it. Nothing is shown
/// built unless `status` says it is (a check still to come may fail it yet, and the item
/// turns to its health when the rebuild ends).
///
/// While it runs, each item's step is its feature's state in `status` alone
/// (`Progress::features`, joined to the listing by the feature's ID): running if a step of
/// it runs (every one running spins, the parallel branches' too), built once its solid is
/// made (or kept from before), and queued otherwise, till the rebuild ends and its health
/// shows. One snapshot says every item's step, so none is inferred from another's: the
/// timeline's listing can be another revision's than the rebuild's (a move or an edit
/// answered, its timeline not read yet, or the other way), and an input it lists may not
/// be one the rebuild has, nor a feature running have its inputs built (a pad's prism runs
/// beside its base's step). Across revisions an ID removed and given to a new feature shows
/// the new one's state until the timeline is read. A feature `status` doesn't list (one the
/// rebuild's revision hasn't, or suppressed there) is queued. SEAM: a feature `status` says
/// failed, blocked, or faulted shows queued until the rebuild ends; the timeline could mark
/// it at once.
///
/// A suppressed feature is never rebuilt: it stays suppressed throughout, if `entries` are
/// the revision rebuilt.
pub fn step_of_each(entries: &[Entry], listed: Revision, rebuild: Option<&Rebuild>) -> Vec<Step> {
    let settled = || {
        entries
            .iter()
            .map(|entry| Step::Settled(entry.health))
            .collect()
    };
    let Some(rebuild) = rebuild.filter(|rebuild| rebuild.state == RebuildState::Running) else {
        return settled();
    };
    let states: BTreeMap<&FeatureId, StepState> = rebuild
        .progress
        .iter()
        .flat_map(|progress| progress.features.iter())
        .collect();
    let same = rebuild.revision == listed;
    entries
        .iter()
        .map(|entry| {
            if same && (entry.suppressed || entry.health == Health::Suppressed) {
                return Step::Settled(Health::Suppressed);
            }
            match states.get(&entry.id) {
                Some(StepState::Running) => Step::Running,
                Some(StepState::Built) => Step::Built,
                Some(
                    StepState::Queued | StepState::Failed | StepState::Blocked | StepState::Faulted,
                )
                | None => Step::Queued,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silico_core::command::Progress;

    fn entry(id: &str, kind: &'static str, inputs: &[&str], health: Health) -> Entry {
        Entry {
            id: FeatureId::new(id).unwrap(),
            kind,
            name: id.to_owned(),
            suppressed: health == Health::Suppressed,
            inputs: inputs.iter().map(|i| FeatureId::new(i).unwrap()).collect(),
            health,
            problems: u64::from(health == Health::Error),
            warnings: u64::from(health == Health::Warning),
        }
    }

    /// A rebuild of the listed revision in `state`, `status` saying each of `states`, with
    /// no running label (`step_of_each` reads only the states; `label_alone` sets one).
    fn rebuild(state: RebuildState, states: &[(&str, StepState)]) -> Rebuild {
        Rebuild {
            revision: Revision::OPENED,
            state,
            progress: Some(Progress {
                done: 0,
                steps: 0,
                running: None,
                features: states
                    .iter()
                    .map(|(id, state)| (FeatureId::new(id).unwrap(), *state))
                    .collect(),
                elapsed: std::time::Duration::ZERO,
            }),
        }
    }

    const LISTED: Revision = Revision::OPENED;

    /// A plate, a sketch on its own, a pin off to the side, a pad of the sketch on the
    /// plate, a cut of the pad by the pin, and a suppressed fillet of the cut.
    fn part() -> Vec<Entry> {
        vec![
            entry("b0000001", "box", &[], Health::Healthy),
            entry("s0000001", "sketch", &[], Health::Healthy),
            entry("c0000001", "cylinder", &[], Health::Warning),
            entry(
                "p0000001",
                "pad",
                &["b0000001", "s0000001"],
                Health::Healthy,
            ),
            entry("m0000001", "cut", &["p0000001", "c0000001"], Health::Error),
            entry("f0000001", "fillet", &["m0000001"], Health::Suppressed),
        ]
    }

    /// `part`'s steps with `rebuild` of the revision it lists.
    fn steps(rebuild: Option<&Rebuild>) -> Vec<Step> {
        step_of_each(&part(), LISTED, rebuild)
    }

    use StepState::{Blocked, Failed, Faulted};

    /// `part`'s unsuppressed features, `status` saying each as given.
    fn said([b, s, c, p, m]: [StepState; 5]) -> [(&'static str, StepState); 5] {
        [
            ("b0000001", b),
            ("s0000001", s),
            ("c0000001", c),
            ("p0000001", p),
            ("m0000001", m),
        ]
    }

    #[test]
    fn with_no_rebuild_running_each_item_is_its_health() {
        use Health::*;
        let want = [Healthy, Healthy, Warning, Healthy, Error, Suppressed].map(Step::Settled);
        let states = said([
            StepState::Built,
            StepState::Built,
            StepState::Queued,
            StepState::Running,
            StepState::Queued,
        ]);
        for state in [
            RebuildState::Idle,
            RebuildState::Done,
            RebuildState::Stopped,
            RebuildState::Faulted,
        ] {
            assert_eq!(steps(Some(&rebuild(state, &states))), want, "{state:?}");
        }
        assert_eq!(steps(None), want);
    }

    #[test]
    fn while_a_rebuild_runs_each_item_is_its_features_state_in_status() {
        use Step::*;
        let suppressed = Settled(Health::Suppressed);
        let running =
            |states: [StepState; 5]| steps(Some(&rebuild(RebuildState::Running, &said(states))));
        // The plate and the sketch built, the pad and the pin, on another branch, both
        // running, the cut queued; the fillet stays suppressed.
        assert_eq!(
            running([
                StepState::Built,
                StepState::Built,
                StepState::Running,
                StepState::Running,
                StepState::Queued
            ]),
            [Built, Built, Running, Running, Queued, suppressed]
        );
        // The pad's prism running beside its plate's step (it sweeps the sketch alone): the
        // plate, its input, isn't shown built till `status` says it is.
        assert_eq!(
            running([
                StepState::Running,
                StepState::Built,
                StepState::Queued,
                StepState::Running,
                StepState::Queued
            ]),
            [Running, Built, Queued, Running, Queued, suppressed]
        );
        // The cut running: every feature before it built, the pin too.
        assert_eq!(
            running([
                StepState::Built,
                StepState::Built,
                StepState::Built,
                StepState::Built,
                StepState::Running
            ]),
            [Built, Built, Built, Built, Running, suppressed]
        );
        // Failed, blocked, or faulted mid-run: queued, its health said once the rebuild ends.
        assert_eq!(
            running([Failed, StepState::Built, Faulted, Blocked, Blocked]),
            [Queued, Built, Queued, Queued, Queued, suppressed]
        );
        // Nothing said yet (no feature listed, or no progress), or a running label alone:
        // every unsuppressed one queued.
        let mut label_alone = rebuild(RebuildState::Running, &[]);
        if let Some(progress) = label_alone.progress.as_mut() {
            progress.running = Some("p0000001 pad".to_owned());
        }
        let no_progress = Rebuild {
            progress: None,
            ..rebuild(RebuildState::Running, &[])
        };
        for nothing in [
            rebuild(RebuildState::Running, &[]),
            label_alone,
            no_progress,
        ] {
            assert_eq!(
                steps(Some(&nothing)),
                [Queued, Queued, Queued, Queued, Queued, suppressed],
                "{nothing:?}"
            );
        }
    }

    #[test]
    fn a_rebuild_of_another_revision_shows_each_feature_as_its_status_says() {
        use Step::*;
        // The timeline lists revision 1; the rebuild runs revision 2 (the plate edited, its
        // timeline not read yet), the pad running. The plate and the sketch are built in
        // the status that names the pad running, whichever revision the timeline lists: the
        // two reads are never put together (issue #562).
        let states = said([
            StepState::Built,
            StepState::Built,
            StepState::Queued,
            StepState::Running,
            StepState::Queued,
        ]);
        let newer = Rebuild {
            revision: LISTED.next().unwrap(),
            ..rebuild(RebuildState::Running, &states)
        };
        // The fillet too follows `status`, which doesn't list it (suppressed in revision 2
        // too, or removed there): queued.
        assert_eq!(
            steps(Some(&newer)),
            [Built, Built, Queued, Running, Queued, Queued]
        );
        // And the other way: a rebuild of an older revision than the one listed.
        let older = rebuild(RebuildState::Running, &states);
        assert_eq!(
            step_of_each(&part(), LISTED.next().unwrap(), Some(&older)),
            [Built, Built, Queued, Running, Queued, Queued]
        );
        // A feature the rebuild's revision hasn't (removed there): queued.
        let removed = Rebuild {
            revision: LISTED.next().unwrap(),
            ..rebuild(RebuildState::Running, &states[..4])
        };
        assert_eq!(
            steps(Some(&removed)),
            [Built, Built, Queued, Running, Queued, Queued]
        );
        // `status` in an order of its own (the cut before the pad, as after a move), with a
        // feature the listing hasn't: each item is still its own feature's state, by ID.
        let moved = Rebuild {
            revision: LISTED.next().unwrap(),
            ..rebuild(
                RebuildState::Running,
                &[
                    ("n0000001", StepState::Running),
                    ("m0000001", StepState::Built),
                    ("c0000001", StepState::Running),
                    ("p0000001", StepState::Queued),
                    ("s0000001", StepState::Built),
                    ("b0000001", StepState::Queued),
                ],
            )
        };
        assert_eq!(
            steps(Some(&moved)),
            [Queued, Built, Running, Queued, Built, Queued]
        );
        // Ended, each item is its health whichever revision it was.
        let done = Rebuild {
            state: RebuildState::Done,
            ..newer
        };
        assert_eq!(
            steps(Some(&done)),
            [
                Health::Healthy,
                Health::Healthy,
                Health::Warning,
                Health::Healthy,
                Health::Error,
                Health::Suppressed
            ]
            .map(Settled)
        );
    }

    #[test]
    fn the_inputs_listed_play_no_part_a_cycle_or_an_unknown_one_included() {
        // Never in a checked document; the steps come from `status`, not a walk of them.
        let entries = [
            entry(
                "a0000001",
                "box",
                &["b0000001", "x0000009"],
                Health::Healthy,
            ),
            entry("b0000001", "box", &["a0000001"], Health::Healthy),
        ];
        assert_eq!(
            step_of_each(
                &entries,
                LISTED,
                Some(&rebuild(
                    RebuildState::Running,
                    &[
                        ("a0000001", StepState::Running),
                        ("b0000001", StepState::Queued)
                    ]
                ))
            ),
            [Step::Running, Step::Queued]
        );
    }

    #[test]
    fn a_feature_marked_suppressed_stays_suppressed_whatever_its_health_says() {
        // The timeline marks a feature `suppressed` from the document, its health from the
        // model read: either one says it's never rebuilt.
        let flagged = Entry {
            suppressed: true,
            ..entry("a0000001", "box", &[], Health::Healthy)
        };
        let marked = Entry {
            suppressed: false,
            ..entry("b0000001", "box", &[], Health::Suppressed)
        };
        let running = rebuild(
            RebuildState::Running,
            &[
                ("a0000001", StepState::Queued),
                ("b0000001", StepState::Queued),
                ("c0000001", StepState::Running),
            ],
        );
        assert_eq!(
            step_of_each(
                &[
                    flagged,
                    marked,
                    entry("c0000001", "box", &[], Health::Healthy)
                ],
                LISTED,
                Some(&running)
            ),
            [
                Step::Settled(Health::Suppressed),
                Step::Settled(Health::Suppressed),
                Step::Running
            ]
        );
    }

    #[test]
    fn a_steps_words_are_its_health_settled_and_the_rebuilds_while_it_runs() {
        for (step, words) in [
            (Step::Settled(Health::Healthy), "Healthy"),
            (Step::Settled(Health::Warning), "Warning"),
            (Step::Settled(Health::Error), "Error"),
            (Step::Settled(Health::Suppressed), "Suppressed"),
            (Step::Settled(Health::Unknown), "Not built"),
            (Step::Built, "Built"),
            (Step::Running, "Rebuilding"),
            (Step::Queued, "Queued"),
        ] {
            assert_eq!(step.words(), words, "{step:?}");
        }
    }
}
