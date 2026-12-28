//! What Look At turns to (Ctrl+8; Fusion's Look At, SolidWorks' Normal To): the one face
//! selected, if the core's measures of it say it's planar, from its outward normal. Its entry is
//! read as it's selected, so the turn waits for nothing; till it's come, or where there's no flat
//! face, Look At says so in the egui app's words and the view stays.
//!
//! SEAM: in sketch mode Look At turns to the sketch (the port's step 7), and the face's entry is
//! read once for this and the selection's measures (step 6's).

use std::sync::Arc;

use silico_core::command::elements::Entry;
use silico_core::command::{ModelChoice, Problems, SessionId, Sessions};
use silico_core::kernel::Clients;
use silico_ui::element::{ElementRead, Polled, Sought};
use silico_ui::words::{LOOK_AT_NO_FACE, LOOK_AT_UNMEASURABLE, LOOK_AT_UNMEASURED};

use crate::viewport::Face;

/// The face selected, and its entry once it's read.
#[derive(Default)]
pub(crate) struct LookAt {
    face: Option<Face>,
    read: Option<ElementRead>,
    entry: Option<Result<Entry, Problems>>,
}

impl LookAt {
    /// Kept up with the `face` selected of `session`'s model: its entry read once it's another
    /// (another face, or the same of a model read since), and taken once it's come.
    pub(crate) fn follow<P: Clients + 'static>(
        &mut self,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        face: Option<Face>,
    ) {
        if self.face != face {
            self.stop();
            self.read = face.clone().map(|face| {
                let sought = Sought {
                    model: ModelChoice::Current,
                    revision: face.revision,
                    body: face.body,
                    name: face.name,
                };
                ElementRead::start(sessions, session, sought)
            });
            self.face = face;
        }
        if let Some(read) = self.read.take() {
            match read.poll(sessions, session) {
                Polled::Reading(read) => self.read = Some(read),
                Polled::Answered(entry) => self.entry = Some(*entry),
                Polled::Dropped => {}
            }
        }
    }

    /// The read cancelled and what's held let go: nothing keeps the document's close waiting,
    /// and no other document's face is taken for this one's.
    pub(crate) fn stop(&mut self) {
        self.face = None;
        self.entry = None;
        if let Some(read) = self.read.take() {
            read.cancel();
        }
    }

    /// The outward normal of the `face` selected, if one is and it's flat; or what Look At says
    /// instead.
    pub(crate) fn toward(&self, face: Option<&Face>) -> Result<[f64; 3], &'static str> {
        let Some(face) = face else {
            return Err(LOOK_AT_NO_FACE);
        };
        let entry = self.entry.as_ref();
        match entry.filter(|_| self.face.as_ref() == Some(face)) {
            Some(Ok(entry)) => entry.normal.ok_or(LOOK_AT_NO_FACE),
            Some(Err(_)) => Err(LOOK_AT_UNMEASURABLE),
            None => Err(LOOK_AT_UNMEASURED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use silico_core::document::FeatureId;
    use silico_core::naming::{Maker, Name, PrimitiveKind};

    use crate::testing::opened;

    /// The block's face `name`, as a read of `session` as it is now gives it, of the feature
    /// `body`.
    fn face<P: Clients + 'static>(
        sessions: &Sessions<P>,
        session: &SessionId,
        body: &str,
        name: &str,
    ) -> Face {
        let makers = |_: &FeatureId| Some(Maker::Itself(PrimitiveKind::Box));
        Face {
            revision: sessions.status(session).session.unwrap().revision,
            body: FeatureId::new(body).unwrap(),
            name: Arc::new(Name::parse(name, &makers).unwrap()),
        }
    }

    #[test]
    fn a_face_is_measured_once_its_selected_and_what_it_isnt_yet_is_said() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        let read = |look_at: &mut LookAt, face: &Face| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                look_at.follow(&sessions, &session, Some(face.clone()));
                if look_at.read.is_none() {
                    return;
                }
                assert!(Instant::now() < deadline, "the face was never measured");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let mut look_at = LookAt::default();
        assert_eq!(look_at.toward(None), Err(LOOK_AT_NO_FACE));
        let first = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        assert_eq!(look_at.toward(Some(&first)), Err(LOOK_AT_UNMEASURED));
        // The fake kernel describes each face as of no plane: measured, it's not flat.
        read(&mut look_at, &first);
        assert_eq!(look_at.toward(Some(&first)), Err(LOOK_AT_NO_FACE));
        // Another selected, but not read of yet: its own answer, not the first's.
        let second = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face2");
        assert_eq!(look_at.toward(Some(&second)), Err(LOOK_AT_UNMEASURED));
        // One the core refuses: of a body the document hasn't.
        let missing = face(&sessions, &session, "zzzzzzzz", "k7f2qx3m.box.Face1");
        read(&mut look_at, &missing);
        assert_eq!(look_at.toward(Some(&missing)), Err(LOOK_AT_UNMEASURABLE));
        // Let go, nothing of it is held; and none selected holds none.
        look_at.stop();
        assert_eq!(look_at.toward(Some(&missing)), Err(LOOK_AT_UNMEASURED));
        read(&mut look_at, &first);
        look_at.follow(&sessions, &session, None);
        assert!(look_at.entry.is_none() && look_at.face.is_none());
    }

    #[test]
    fn an_answer_of_another_revision_than_the_selections_is_never_its_measure() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        let first = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        crate::testing::edit(&sessions, &session, 41);
        let mut look_at = LookAt::default();
        let deadline = Instant::now() + Duration::from_secs(10);
        look_at.follow(&sessions, &session, Some(first.clone()));
        while look_at.read.is_some() {
            assert!(Instant::now() < deadline, "the face was never answered");
            std::thread::sleep(Duration::from_millis(5));
            look_at.follow(&sessions, &session, Some(first.clone()));
        }
        assert_eq!(look_at.toward(Some(&first)), Err(LOOK_AT_UNMEASURED));
    }
}
