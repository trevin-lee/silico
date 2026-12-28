//! One element's entry as the core's `elements` lists it (its type, area, length, ends, normal,
//! axis, radius, position), found in its body's listing page by page, by the name it's held by
//! (its own, or one of its aliases): what a selection's measures are, and what tells a flat face
//! from another for Look At.
//!
//! The read is asked and polled, never waited on, so neither app's UI thread waits (ARCHITECTURE.md,
//! invariant 4). It's of the published model, the one on screen (docs/design/m4.1-command-api.md,
//! decision 33): it waits for no rebuild, and is answered though the file has since been refused.
//! An answer read from another revision than the one asked of is dropped: the rebuild that
//! published that model has its own ask.

use std::sync::Arc;

use silico_core::command::elements::{Cursor, ENTRIES_AT_MOST, Entry, Listed};
use silico_core::command::{
    ModelChoice, Problems, Response, Revision, Running, SessionId, Sessions,
};
use silico_core::document::FeatureId;
use silico_core::kernel::Clients;
use silico_core::naming::Name;
use silico_core::{Error, ErrorCode};

/// What an element is read of: the revision of the model it was found in, its body there, and the
/// name it's held by.
#[derive(Debug, Clone)]
pub struct Sought {
    pub revision: Revision,
    pub body: FeatureId,
    pub name: Arc<Name>,
}

/// An element's read under way: a page of its body's listing out.
pub struct ElementRead {
    sought: Sought,
    running: Running<Listed>,
    /// The most entries a page asks for.
    limit: u32,
    pages: u64,
}

/// What a poll of an [`ElementRead`] came to.
pub enum Polled {
    /// The read goes on: its page is still out, or didn't hold the element and the next is asked.
    Reading(ElementRead),
    /// The element's entry, or the core's refusal of its body's listing.
    Answered(Box<Result<Entry, Problems>>),
    /// Read from another revision than the one asked of, and dropped.
    Dropped,
}

impl ElementRead {
    /// `sought` read through `sessions` of `session`'s published model.
    pub fn start<P: Clients + 'static>(
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        sought: Sought,
    ) -> ElementRead {
        ElementRead::paged(sessions, session, sought, ENTRIES_AT_MOST)
    }

    /// [`start`](Self::start), `limit` entries a page at most: fewer than the core's most in a
    /// test of the paging.
    pub fn paged<P: Clients + 'static>(
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        sought: Sought,
        limit: u32,
    ) -> ElementRead {
        ElementRead {
            running: page(sessions, session, &sought, None, limit),
            sought,
            limit,
            pages: 1,
        }
    }

    /// How many pages of the listing it has asked for.
    pub fn pages(&self) -> u64 {
        self.pages
    }

    /// The read moved on: its page taken if it has come, and the next asked for an element that
    /// page didn't hold.
    pub fn poll<P: Clients + 'static>(
        self,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
    ) -> Polled {
        let ElementRead {
            sought,
            running,
            limit,
            pages,
        } = self;
        let response = match running.try_take() {
            Ok(response) => response,
            Err(running) => {
                return Polled::Reading(ElementRead {
                    sought,
                    running,
                    limit,
                    pages,
                });
            }
        };
        let listed = match taken(sought.revision, response) {
            None => return Polled::Dropped,
            Some(Err(problems)) => return Polled::Answered(Box::new(Err(problems))),
            Some(Ok(listed)) => listed,
        };
        let named = |entry: &Entry| {
            *entry.name == *sought.name
                || entry
                    .aliases
                    .iter()
                    .any(|alias| *alias.name == *sought.name)
        };
        if let Some(entry) = listed.entries.into_iter().find(named) {
            return Polled::Answered(Box::new(Ok(entry)));
        }
        match listed.next {
            Some(next) => Polled::Reading(ElementRead {
                running: page(sessions, session, &sought, Some(next), limit),
                sought,
                limit,
                pages: pages + 1,
            }),
            None => Polled::Answered(Box::new(Err(unlisted(&sought.name, &sought.body)))),
        }
    }

    /// The read cancelled and let go: its answer, if it comes, goes nowhere.
    pub fn cancel(self) {
        self.running.cancel();
    }
}

/// The page of `sought`'s body's listing after `after`, `limit` entries at most, asked.
fn page<P: Clients + 'static>(
    sessions: &Arc<Sessions<P>>,
    session: &SessionId,
    sought: &Sought,
    after: Option<Cursor>,
    limit: u32,
) -> Running<Listed> {
    sessions.elements(
        session,
        ModelChoice::Published,
        Some(sought.body.clone()),
        after,
        limit,
    )
}

/// `response`'s result, if it's of the model of `revision` it was asked of: none for one read
/// from another revision (a model published after it was asked), which the rebuild that
/// published it asks again.
pub fn taken<T>(revision: Revision, response: Response<T>) -> Option<Result<T, Problems>> {
    match &response.model {
        Some(model) if model.revision != revision => {
            tracing::debug!(
                asked = revision.number(),
                read = model.revision.number(),
                "a measure read of another model: dropped"
            );
            None
        }
        _ => Some(response.result),
    }
}

/// Why an element found in `body` isn't in its listing: what found it and the listing read one
/// model, so it's a bug, said as one.
fn unlisted(name: &Name, body: &FeatureId) -> Problems {
    Error::new(
        ErrorCode::Internal,
        format!("{name} was found in {body}'s solid, but its listing doesn't hold it"),
    )
    .with_element(name.to_string())
    .with_suggestion("select it again; if it's still not measured, report it")
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use silico_core::cache::Cache;
    use silico_core::command::ReadCommand;
    use silico_core::fake::FakeKernel;
    use silico_core::naming::{Maker, PrimitiveKind};

    /// Two blocks apart on the fake kernel, whose every listing is a box's 6 faces, 12 edges, and
    /// 8 vertices, in that order.
    const BLOCKS: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "features": [
        {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 4, "width": 2, "height": 1},
        {"id": "a91cw0de", "type": "box", "v": 1, "name": "Other", "position": [10, 0, 0], "length": 4, "width": 2, "height": 1}
    ]}"#;

    /// [`BLOCKS`] open in a session, its first model published, and the directory of its file.
    fn built() -> (tempfile::TempDir, Arc<Sessions<Arc<FakeKernel>>>, SessionId) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("blocks.silico");
        std::fs::write(&path, BLOCKS).unwrap();
        let kernel = Arc::new(FakeKernel::new(1).unwrap());
        let sessions = Arc::new(Sessions::with_cache_opener(kernel, |dir| {
            Cache::unsealed(dir)
        }));
        let session = sessions.open(&path, false).wait().result.unwrap().session;
        let built = sessions.elements(&session, ModelChoice::Current, None, None, 1);
        assert_eq!(built.wait().model.unwrap().revision.number(), 1);
        (dir, sessions, session)
    }

    /// The element `name`, sought in the first block of the model of `revision`.
    fn sought(name: &str, revision: u64) -> Sought {
        let makers = |_: &FeatureId| Some(Maker::Itself(PrimitiveKind::Box));
        Sought {
            revision: Revision::from_number(revision).unwrap(),
            body: FeatureId::new("k7f2qx3m").unwrap(),
            name: Arc::new(Name::parse(name, &makers).unwrap()),
        }
    }

    /// What a read of the first block's element `name`, of `revision`, came to, five entries a
    /// page: how many pages it asked for, and its answer, none if it was dropped.
    fn read(name: &str, revision: u64) -> (u64, Option<Result<Entry, Problems>>) {
        let (_dir, sessions, session) = built();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut read = ElementRead::paged(&sessions, &session, sought(name, revision), 5);
        loop {
            let pages = read.pages();
            match read.poll(&sessions, &session) {
                Polled::Reading(reading) => read = reading,
                Polled::Answered(answer) => return (pages, Some(*answer)),
                Polled::Dropped => return (pages, None),
            }
            assert!(Instant::now() < deadline, "{name} was never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn an_element_is_found_on_the_page_of_its_bodys_listing_that_holds_it() {
        // The 1st and the 26th of 26 entries.
        for (name, at) in [("k7f2qx3m.box.Face1", 1), ("k7f2qx3m.box.Vertex8", 6)] {
            let (pages, answer) = read(name, 1);
            let entry = answer.unwrap().unwrap();
            assert_eq!((entry.name.to_string().as_str(), pages), (name, at));
        }
    }

    #[test]
    fn an_element_its_bodys_listing_doesnt_hold_is_said_once_every_page_is_read() {
        let (pages, answer) = read("a91cw0de.box.Face1", 1);
        let problems = answer.unwrap().unwrap_err();
        assert_eq!(pages, 6);
        assert_eq!(problems.errors()[0].code(), ErrorCode::Internal);
        assert_eq!(problems.errors()[0].elements(), ["a91cw0de.box.Face1"]);
    }

    #[test]
    fn an_answer_of_another_revision_is_dropped() {
        assert_eq!(read("k7f2qx3m.box.Face1", 9), (1, None));
    }

    #[test]
    fn a_read_cancelled_is_stopped_and_one_only_let_go_runs_on() {
        let (_dir, sessions, session) = built();
        for cancelled in [true, false] {
            // Its page's work is the test's: begun, it waits till the read has been cancelled or
            // let go, then tells whether the core has stopped it.
            let (begun, has_begun) = mpsc::channel();
            let (go, wait) = mpsc::channel::<()>();
            let (told, tells) = mpsc::channel();
            let sought = sought("k7f2qx3m.box.Face1", 1);
            let of = sought.clone();
            let running = sessions.read_model(
                &session,
                ReadCommand::Elements,
                ModelChoice::Published,
                move |read| {
                    begun.send(()).unwrap();
                    wait.recv().unwrap();
                    told.send(read.stopped()).unwrap();
                    Err(unlisted(&of.name, &of.body))
                },
            );
            has_begun.recv().unwrap();
            let read = ElementRead {
                sought,
                running,
                limit: ENTRIES_AT_MOST,
                pages: 1,
            };
            if cancelled {
                read.cancel();
            } else {
                drop(read);
            }
            go.send(()).unwrap();
            assert_eq!(tells.recv(), Ok(cancelled));
        }
    }
}
