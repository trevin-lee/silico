//! One element's entry as the core's `elements` lists it (its type, area, length, ends, normal,
//! axis, radius, position), found in its body's listing page by page, by the name it's held by
//! (its own, or one of its aliases): what a selection's measures are, and what tells a flat face
//! from another for Look At.
//!
//! The read is asked and polled, never waited on, so neither app's UI thread waits (ARCHITECTURE.md,
//! invariant 4). An answer read from another revision than the one asked of is dropped: the
//! rebuild that published that model has its own ask.

use std::sync::Arc;

use silico_core::command::elements::{Cursor, ENTRIES_AT_MOST, Entry, Listed};
use silico_core::command::{
    ModelChoice, Problems, Response, Revision, Running, SessionId, Sessions,
};
use silico_core::document::FeatureId;
use silico_core::kernel::Clients;
use silico_core::naming::Name;
use silico_core::{Error, ErrorCode};

/// What an element is read of: the model it was found in, its body there, and the name it's held
/// by.
#[derive(Debug, Clone)]
pub struct Sought {
    pub model: ModelChoice,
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
    /// `sought` read through `sessions` of `session`'s model.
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
        sought.model,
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
