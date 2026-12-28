//! What Look At turns to (Ctrl+8; Fusion's Look At, SolidWorks' Normal To): the one face
//! selected, if the core's measures of it say it's planar, from its outward normal. Its entry is
//! read as it's selected, so the turn waits for nothing; till it's come, or where there's no flat
//! face, Look At says so in the egui app's words and the view stays. The read is of the published
//! model, the one on screen, so it waits for no rebuild.
//!
//! SEAM: in sketch mode Look At turns to the sketch (the port's step 8), and the face's entry is
//! read once for this and the selection's measures (step 6's).

use std::sync::Arc;

use silico_core::command::elements::Entry;
use silico_core::command::{Problems, SessionId, Sessions};
use silico_core::kernel::Clients;
use silico_ui::element::{ElementRead, Polled, Sought};
use silico_ui::words::{LOOK_AT_NO_FACE, LOOK_AT_UNMEASURABLE, LOOK_AT_UNMEASURED};

use crate::viewport::Face;

/// Whether `note` is one of the three things Look At says in place of turning the view.
pub(crate) fn says(note: &str) -> bool {
    [LOOK_AT_NO_FACE, LOOK_AT_UNMEASURED, LOOK_AT_UNMEASURABLE].contains(&note)
}

/// The face selected, and its entry once it's read.
#[derive(Default)]
pub(crate) struct LookAt {
    face: Option<Face>,
    read: Option<ElementRead>,
    entry: Option<Result<Entry, Problems>>,
}

impl LookAt {
    /// Kept up with the `face` selected of `session`'s model: its entry read once it's another
    /// (another face, or the same of a model read since), and taken once it's come. Whether
    /// either was so: what Look At said before may no longer be.
    pub(crate) fn follow<P: Clients + 'static>(
        &mut self,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        face: Option<Face>,
    ) -> bool {
        let another = self.face != face;
        if another {
            self.stop();
            self.read = face.clone().map(|face| {
                let sought = Sought {
                    revision: face.revision,
                    body: face.body,
                    name: face.name,
                };
                ElementRead::start(sessions, session, sought)
            });
            self.face = face;
        }
        let mut answered = false;
        if let Some(read) = self.read.take() {
            match read.poll(sessions, session) {
                Polled::Reading(read) => self.read = Some(read),
                Polled::Answered(entry) => {
                    if let Err(problems) = &*entry
                        && let Some(why) = problems.errors().first()
                    {
                        // Said nowhere else till the selection's measures are (step 6).
                        tracing::warn!(error = %why, "the face selected couldn't be measured");
                    }
                    self.entry = Some(*entry);
                    answered = true;
                }
                Polled::Dropped => {}
            }
        }
        another || answered
    }

    /// The read cancelled and what's held let go: no other document's face is taken for this
    /// one's.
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

    use silico_core::command::ModelChoice;
    use silico_core::document::FeatureId;
    use silico_core::fake::FakeKernel;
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

    /// `session`'s model as it is now built and published, as a mesh read shows it.
    fn built<P: Clients + 'static>(sessions: &Sessions<P>, session: &SessionId) {
        let listed = sessions.elements(session, ModelChoice::Current, None, None, 1);
        listed.wait().result.unwrap();
    }

    /// `look_at` kept up with `face` till its read has answered.
    fn answered<P: Clients + 'static>(
        look_at: &mut LookAt,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        face: &Face,
    ) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            look_at.follow(sessions, session, Some(face.clone()));
            if look_at.read.is_none() {
                return;
            }
            assert!(Instant::now() < deadline, "the face was never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn look_ats_words_are_told_from_what_anything_else_came_to() {
        for words in [
            "Look At: select a flat face first.",
            "Look At: the face selected isn't measured yet.",
            "Look At: the face selected couldn't be measured.",
        ] {
            assert!(says(words), "{words}");
        }
        for words in ["Saved block.silico (revision 4)", "Look At", ""] {
            assert!(!says(words), "{words}");
        }
    }

    // The fake kernel describes each face as of no plane: one that's measured isn't flat.

    #[test]
    fn a_face_followed_tells_of_its_read_begun_and_of_its_answer_once_each() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        built(&sessions, &session);
        let first = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        let mut look_at = LookAt::default();
        assert!(!look_at.follow(&sessions, &session, None));
        assert!(look_at.follow(&sessions, &session, Some(first.clone())));
        let deadline = Instant::now() + Duration::from_secs(10);
        while look_at.entry.is_none() {
            assert!(Instant::now() < deadline, "the face was never answered");
            std::thread::sleep(Duration::from_millis(5));
            let told = look_at.follow(&sessions, &session, Some(first.clone()));
            assert_eq!(told, look_at.entry.is_some());
        }
        assert!(!look_at.follow(&sessions, &session, Some(first)));
        assert!(look_at.follow(&sessions, &session, None));
    }

    #[test]
    fn a_face_is_measured_once_its_selected_and_what_it_isnt_yet_is_said() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        built(&sessions, &session);
        let mut look_at = LookAt::default();
        assert_eq!(look_at.toward(None), Err(LOOK_AT_NO_FACE));
        let first = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        assert_eq!(look_at.toward(Some(&first)), Err(LOOK_AT_UNMEASURED));
        answered(&mut look_at, &sessions, &session, &first);
        assert_eq!(look_at.toward(Some(&first)), Err(LOOK_AT_NO_FACE));
        // Another selected, but not read of yet: its own answer, not the first's.
        let second = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face2");
        assert_eq!(look_at.toward(Some(&second)), Err(LOOK_AT_UNMEASURED));
        // One the core refuses: of a body the document hasn't.
        let missing = face(&sessions, &session, "zzzzzzzz", "k7f2qx3m.box.Face1");
        answered(&mut look_at, &sessions, &session, &missing);
        assert_eq!(look_at.toward(Some(&missing)), Err(LOOK_AT_UNMEASURABLE));
        // Let go, nothing of it is held; and none selected holds none.
        look_at.stop();
        assert_eq!(look_at.toward(Some(&missing)), Err(LOOK_AT_UNMEASURED));
        answered(&mut look_at, &sessions, &session, &first);
        look_at.follow(&sessions, &session, None);
        assert!(look_at.entry.is_none() && look_at.face.is_none());
    }

    #[test]
    fn an_answer_of_another_revision_than_the_selections_is_never_its_measure() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        built(&sessions, &session);
        let first = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        crate::testing::edit(&sessions, &session, 41);
        built(&sessions, &session);
        let mut look_at = LookAt::default();
        answered(&mut look_at, &sessions, &session, &first);
        assert_eq!(look_at.toward(Some(&first)), Err(LOOK_AT_UNMEASURED));
    }

    #[test]
    fn a_face_still_selected_after_an_edit_is_measured_again_and_its_old_measure_let_go() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        built(&sessions, &session);
        let mut look_at = LookAt::default();
        let before = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        answered(&mut look_at, &sessions, &session, &before);
        assert_eq!(look_at.toward(Some(&before)), Err(LOOK_AT_NO_FACE));
        crate::testing::edit(&sessions, &session, 41);
        built(&sessions, &session);
        let after = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        assert_ne!(after.revision, before.revision);
        assert_eq!(look_at.toward(Some(&after)), Err(LOOK_AT_UNMEASURED));
        answered(&mut look_at, &sessions, &session, &after);
        assert_eq!(look_at.toward(Some(&after)), Err(LOOK_AT_NO_FACE));
    }

    #[test]
    fn a_face_of_the_model_shown_is_measured_though_the_file_has_since_been_refused() {
        let (dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        built(&sessions, &session);
        let shown = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        // Another program writes a block 0 long, and the session reads it: refused.
        let refused = crate::testing::BLOCK.replace("\"length\": 40", "\"length\": 0");
        std::fs::write(dir.path().join("block.silico"), refused).unwrap();
        let current = sessions.elements(&session, ModelChoice::Current, None, None, 1);
        assert!(current.wait().result.is_err());
        let mut look_at = LookAt::default();
        answered(&mut look_at, &sessions, &session, &shown);
        assert_eq!(look_at.toward(Some(&shown)), Err(LOOK_AT_NO_FACE));
    }

    #[test]
    fn a_face_of_the_model_shown_is_measured_while_an_edit_since_is_still_being_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("block.silico");
        std::fs::write(&path, crate::testing::BLOCK).unwrap();
        let kernel = Arc::new(FakeKernel::new(1).unwrap());
        let sessions = crate::testing::sessions_on(dir.path(), Arc::clone(&kernel));
        let session = sessions.open(&path, false).wait().result.unwrap().session;
        built(&sessions, &session);
        let shown = face(&sessions, &session, "k7f2qx3m", "k7f2qx3m.box.Face1");
        // The rebuild of a block 41 long, asked for and held on the kernel.
        let held = kernel.hold(|_| true);
        crate::testing::edit(&sessions, &session, 41);
        let rebuilding = sessions.elements(&session, ModelChoice::Current, None, None, 1);
        assert!(kernel.wait_running(1, Duration::from_secs(10)));
        let mut look_at = LookAt::default();
        answered(&mut look_at, &sessions, &session, &shown);
        assert_eq!(look_at.toward(Some(&shown)), Err(LOOK_AT_NO_FACE));
        held.release();
        rebuilding.wait().result.unwrap();
    }
}
