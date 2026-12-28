//! The documents open in the window: New, Open, Save, Save As, Revert, and Close, and what
//! each asks first, as the egui app has them (docs/design/m5.0-app.md, section 4;
//! docs/ux/solidworks.md, §6). Each is a session of the core's; every command runs off the UI
//! thread and is taken as it answers ([`Documents::poll`]), never waited for.
//!
//! Nothing here is GPUI's: the shell draws what these say, opens the file dialog
//! [`Documents::take_panel`] asks for, and gives back its answer.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use silico_core::command::{
    Begun, Closed, Committed, Opened, Problems, Response, RolledBack, Running, SessionId,
    SessionInfo, Sessions,
};
use silico_core::disk::Disk;
use silico_core::kernel::Clients;
use silico_ui::files::{EXTENSION, document_path, folder_of, name_of};
use silico_ui::words::{
    DIALOG_OPEN, not_utf8_words, nothing_to_save_words, quit_stopped_words, said, saved_words,
    untitled_name,
};

/// What the person is asked before edits are dropped or a file replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asking {
    /// Whether to save a changed document before closing it.
    Close(SessionId),
    /// Whether to save the changed documents before quitting.
    Quit,
    /// Whether to drop a document's unsaved edits to go back to its file.
    Revert(SessionId),
    /// Whether to replace the file a Save As found at `path`; then closed, if `close`.
    Replace {
        session: SessionId,
        path: String,
        close: bool,
    },
}

/// The answer to what's [`Asking`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Nothing done: the document stays open, its edits held.
    Cancel,
    /// Close's and Quit's Save.
    Save,
    /// Close's and Quit's Don't save, Revert's discard, and Replace.
    Go,
}

/// The platform's file dialog to open, and what its answer is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Panel {
    /// One to pick a document to open.
    Open,
    /// One to name the file `session`'s document is saved as; then closed, if `close`.
    SaveAs { session: SessionId, close: bool },
}

/// What a dialog to save a file starts with: its folder, if the document has one, and the
/// file's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggested {
    pub folder: Option<PathBuf>,
    pub name: String,
}

/// The file dialog asked for: still to be opened by the shell, or open.
enum Dialog {
    Wanted(Panel),
    Open(Panel),
}

impl Dialog {
    fn panel(&mut self) -> &mut Panel {
        match self {
            Dialog::Wanted(panel) | Dialog::Open(panel) => panel,
        }
    }
}

/// Whether the platform's save dialog has asked before replacing the file it gives back. Not
/// known on macOS: GPUI cuts a third dotted part off the name once the dialog has answered
/// (`part.silico.s` is given back as `part.silico`), so the file it asked about, if it asked,
/// may be another; so a file found there is asked about again.
const DIALOG_ASKED: bool = !cfg!(target_os = "macos");

/// What a document is asked to do, once what was asked of it before has answered; then to
/// close, if `close`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ask {
    Save {
        close: bool,
    },
    SaveAs {
        path: String,
        replace: bool,
        close: bool,
    },
    Revert {
        close: bool,
    },
    /// The transaction begun for a save that was refused rolled back, if it still holds nothing.
    Unbegin,
    Close,
}

/// A document's command running.
enum Work {
    Save {
        running: Running<Committed>,
        close: bool,
    },
    SaveAs {
        running: Running<Committed>,
        /// The transaction begun for it, its refusal (if it's refused) said by the save's.
        began: Option<Running<Begun>>,
        path: String,
        close: bool,
    },
    Revert {
        running: Running<RolledBack>,
        close: bool,
    },
    Close(Running<Closed>),
}

/// Why a document did nothing of what it was asked.
enum Idle {
    /// Its file is as it is: what to say.
    Saved(String),
    /// It was to close, and has edits nobody was asked about.
    Edited,
}

/// A document open in the window.
pub struct Document {
    id: SessionId,
    /// Its file's path, as it was opened or last saved as: none for an untitled part.
    path: Option<String>,
    /// The name an untitled part goes by.
    untitled: String,
    /// The number of the open that made it ([`Opening::number`]).
    number: u64,
    /// Whether a transaction is open, whether it changed the document, and whether its file
    /// is as the session last read or wrote it: as `status` last said.
    transaction: bool,
    changed: bool,
    matches_file: bool,
    asks: VecDeque<Ask>,
    work: Option<Work>,
    closed: bool,
}

impl Document {
    fn new(opened: Opened, untitled: String, number: u64) -> Self {
        Document {
            id: opened.session,
            path: opened.path,
            untitled,
            number,
            transaction: false,
            changed: false,
            matches_file: false,
            asks: VecDeque::new(),
            work: None,
            closed: false,
        }
    }

    /// Its session.
    pub fn id(&self) -> &SessionId {
        &self.id
    }

    /// Its file's path: none for an untitled part, till its first save.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// The name it goes by: its file's, or an untitled part's own.
    pub fn name(&self) -> &str {
        match &self.path {
            Some(path) => name_of(path),
            None => &self.untitled,
        }
    }

    /// Whether it holds edits its file hasn't.
    pub fn unsaved(&self) -> bool {
        self.changed
    }

    /// Whether it's to close: nothing more is asked of it.
    pub fn closing(&self) -> bool {
        self.closed
            || matches!(
                self.work,
                Some(
                    Work::Close(_)
                        | Work::Save { close: true, .. }
                        | Work::SaveAs { close: true, .. }
                        | Work::Revert { close: true, .. }
                )
            )
            || self.asks.iter().any(|ask| {
                matches!(
                    ask,
                    Ask::Close
                        | Ask::Save { close: true }
                        | Ask::SaveAs { close: true, .. }
                        | Ask::Revert { close: true }
                )
            })
    }

    /// Whether the window closing now would lose something of it: a save asked for or running,
    /// or edits the person hasn't said to drop.
    // SEAM: an edit still queued isn't among what `status` says; the first edits the window
    // makes (step 4) are counted here, and in `unsaved`, till they answer.
    fn holds(&self) -> bool {
        let saving = matches!(self.work, Some(Work::Save { .. } | Work::SaveAs { .. }))
            || self
                .asks
                .iter()
                .any(|ask| matches!(ask, Ask::Save { .. } | Ask::SaveAs { .. }));
        let dropping = matches!(self.work, Some(Work::Revert { close: true, .. }))
            || self.asks.contains(&Ask::Revert { close: true });
        saving || (self.changed && !dropping)
    }

    /// Whether the Save As asked for or running closes it, if there is one: its file is named
    /// already.
    fn naming(&mut self) -> Option<&mut bool> {
        if let Some(Work::SaveAs { close, .. }) = &mut self.work {
            return Some(close);
        }
        self.asks.iter_mut().find_map(|ask| match ask {
            Ask::SaveAs { close, .. } => Some(close),
            _ => None,
        })
    }

    /// Whether Save does anything: edits to save, or an untitled part, whose first save writes
    /// it whether it has any.
    pub fn can_save(&self) -> bool {
        !self.closing() && (self.changed || self.path.is_none())
    }

    /// Whether Revert does anything: edits to drop.
    pub fn can_revert(&self) -> bool {
        !self.closing() && self.changed
    }

    /// What `status` says of it now.
    fn look<P: Clients + 'static>(&mut self, sessions: &Sessions<P>) {
        if let Ok(status) = sessions.status(&self.id).result {
            self.transaction = status.transaction.is_some();
            self.changed = status.transaction.is_some_and(|t| t.changed);
            self.matches_file = status.disk == Some(Disk::Unchanged);
        }
    }

    /// The next thing asked of it sent, if nothing it was asked before is still to answer; or
    /// why there's nothing to send. Then what's asked after is still to be sent.
    fn advance<P: Clients + 'static>(&mut self, sessions: &Sessions<P>) -> Option<Idle> {
        while self.work.is_none() && !self.closed {
            let ask = self.asks.pop_front()?;
            self.look(sessions);
            self.work = match ask {
                Ask::Save { close } if self.transaction => Some(Work::Save {
                    running: sessions.commit(&self.id),
                    close,
                }),
                Ask::Save { close: false } => {
                    // The file is as the document is, said where it's known to be so.
                    if self.matches_file {
                        return Some(Idle::Saved(nothing_to_save_words(self.name())));
                    }
                    None
                }
                Ask::SaveAs {
                    path,
                    replace,
                    close,
                } => {
                    // A Save As commits a transaction, one with nothing changed too.
                    let began = (!self.transaction).then(|| sessions.begin(&self.id));
                    Some(Work::SaveAs {
                        running: sessions.save_as(&self.id, path.clone(), replace),
                        began,
                        path,
                        close,
                    })
                }
                Ask::Close if self.changed => {
                    self.asks.clear();
                    return Some(Idle::Edited);
                }
                // `close` is refused inside a transaction: one that changed nothing is rolled
                // back first.
                Ask::Revert { close: true } | Ask::Close if self.transaction => {
                    Some(Work::Revert {
                        running: sessions.rollback(&self.id),
                        close: true,
                    })
                }
                Ask::Revert { close: false } if self.transaction => Some(Work::Revert {
                    running: sessions.rollback(&self.id),
                    close: false,
                }),
                Ask::Unbegin if self.transaction && !self.changed => Some(Work::Revert {
                    running: sessions.rollback(&self.id),
                    close: false,
                }),
                Ask::Revert { close: false } | Ask::Unbegin => None,
                Ask::Save { close: true } | Ask::Revert { close: true } | Ask::Close => {
                    Some(Work::Close(sessions.close(&self.id)))
                }
            };
        }
        None
    }
}

/// What a document's command came to.
enum Ended {
    /// It did what it was asked: what to say of it, if anything.
    Done(Option<String>),
    /// It was refused, `closing` if it was to close the document, which stays open.
    Refused { why: String, closing: bool },
    /// A Save As found a file at the path it was given.
    Exists { path: String, close: bool },
}

impl Document {
    /// Its running command's answer taken, if it has come.
    fn answered<P: Clients + 'static>(&mut self, sessions: &Sessions<P>) -> Option<Ended> {
        let ended = match self.work.take()? {
            Work::Save { running, close } => match running.try_take() {
                Ok(Response {
                    session, result, ..
                }) => match result {
                    Ok(committed) => {
                        let said = if close {
                            None
                        } else if committed.written {
                            Some(self.saved(session.as_ref()))
                        } else {
                            self.matches_file
                                .then(|| nothing_to_save_words(self.name()))
                        };
                        self.then_close(close);
                        Ended::Done(said)
                    }
                    Err(problems) => Ended::Refused {
                        why: said(&problems),
                        closing: close,
                    },
                },
                Err(running) => {
                    self.work = Some(Work::Save { running, close });
                    return None;
                }
            },
            Work::SaveAs {
                running,
                began,
                path,
                close,
            } => match running.try_take() {
                Ok(Response {
                    session, result, ..
                }) => match result {
                    Ok(committed) => {
                        self.path = Some(committed.path);
                        let said = (!close).then(|| self.saved(session.as_ref()));
                        self.then_close(close);
                        Ended::Done(said)
                    }
                    Err(problems) => {
                        // A close asked for behind it was to follow the save: it doesn't go ahead
                        // without one.
                        let behind = (self.asks.iter())
                            .any(|ask| matches!(ask, Ask::Close | Ask::Save { close: true }));
                        if behind {
                            self.asks.clear();
                        }
                        let close = close || behind;
                        if began.is_some() {
                            // The transaction begun for it holds nothing: rolled back, before
                            // anything else is asked.
                            self.asks.push_front(Ask::Unbegin);
                        }
                        let advice = problems.errors().first().and_then(|e| e.suggestion());
                        if advice == Some(silico_core::file::REPLACE_ADVICE) {
                            Ended::Exists { path, close }
                        } else if advice == Some(silico_core::file::OWN_FILE_ADVICE) {
                            // Its own file, by any path to it: a Save.
                            let at = usize::from(began.is_some());
                            self.asks.insert(at, Ask::Save { close });
                            Ended::Done(None)
                        } else {
                            Ended::Refused {
                                why: said(&problems),
                                closing: close,
                            }
                        }
                    }
                },
                Err(running) => {
                    self.work = Some(Work::SaveAs {
                        running,
                        began,
                        path,
                        close,
                    });
                    return None;
                }
            },
            Work::Revert { running, close } => match running.try_take() {
                Ok(Response { result, .. }) => match result {
                    Ok(_) => {
                        self.then_close(close);
                        Ended::Done(None)
                    }
                    Err(problems) => Ended::Refused {
                        why: said(&problems),
                        closing: close,
                    },
                },
                Err(running) => {
                    self.work = Some(Work::Revert { running, close });
                    return None;
                }
            },
            Work::Close(running) => match running.try_take() {
                Ok(Response { result, .. }) => match result {
                    Ok(Closed) => {
                        self.closed = true;
                        Ended::Done(None)
                    }
                    Err(problems) => Ended::Refused {
                        why: said(&problems),
                        closing: true,
                    },
                },
                Err(running) => {
                    self.work = Some(Work::Close(running));
                    return None;
                }
            },
        };
        self.look(sessions);
        Some(ended)
    }

    /// Closed next, if `close`, whatever was asked after.
    fn then_close(&mut self, close: bool) {
        if close {
            self.asks.clear();
            self.asks.push_back(Ask::Close);
        }
    }

    /// What a save that wrote it says, `session` as the save left it.
    fn saved(&self, session: Option<&SessionInfo>) -> String {
        saved_words(self.name(), session.map(|s| s.revision.number()))
    }
}

/// An open under way: its number, in the order asked; the name an untitled part is given; and
/// its command.
struct Opening {
    number: u64,
    untitled: String,
    running: Running<Opened>,
}

/// The documents open in the window, the one shown, and what's asked of the person.
pub struct Documents<P: Clients + 'static> {
    sessions: Arc<Sessions<P>>,
    opening: Vec<Opening>,
    open: Vec<Document>,
    shown: Option<SessionId>,
    /// How many opens have been asked for, and how many untitled parts.
    opens: u64,
    untitled: u64,
    /// What the person is asked, the first first.
    asking: VecDeque<Asking>,
    dialog: Option<Dialog>,
    /// The folder a dialog last picked in.
    folder: Option<PathBuf>,
    /// Whether the window is to close, once what the documents hold is saved or dropped, and
    /// the changed untitled parts still to be asked a file for.
    quitting: bool,
    quit_saves: VecDeque<SessionId>,
    problem: Option<String>,
    note: Option<String>,
}

impl<P: Clients + 'static> Documents<P> {
    /// None open yet, on `sessions`.
    pub fn new(sessions: Arc<Sessions<P>>) -> Self {
        Documents {
            sessions,
            opening: Vec::new(),
            open: Vec::new(),
            shown: None,
            opens: 0,
            untitled: 0,
            asking: VecDeque::new(),
            dialog: None,
            folder: None,
            quitting: false,
            quit_saves: VecDeque::new(),
            problem: None,
            note: None,
        }
    }

    /// The documents open, in the order they were asked for.
    pub fn list(&self) -> &[Document] {
        &self.open
    }

    /// The document shown.
    pub fn shown(&self) -> Option<&Document> {
        self.open.iter().find(|d| Some(d.id) == self.shown)
    }

    /// Whether a document is still opening.
    pub fn opening(&self) -> bool {
        !self.opening.is_empty()
    }

    /// What the person is asked.
    pub fn asking(&self) -> Option<&Asking> {
        self.asking.front()
    }

    /// Why the last thing asked was refused, if it was, in the core's words.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// What the last thing asked came to, if there's something to say.
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// What a command of the window's own (Look At) came to, `note`, said in place of what the
    /// last came to; or nothing, once it's done what it was asked.
    pub fn say(&mut self, note: Option<String>) {
        self.note = note;
    }

    /// Whether a quit has nothing left to ask or save: the window may close, whatever is still
    /// opening, rebuilding, or closing.
    pub fn quit(&self) -> bool {
        self.quitting
            && self.asking.is_empty()
            && self.quit_saves.is_empty()
            && !self.open.iter().any(Document::holds)
    }

    /// `id`'s document, unless it's to close.
    fn find_open(&mut self, id: &SessionId) -> Option<&mut Document> {
        self.open.iter_mut().find(|d| d.id == *id && !d.closing())
    }

    /// Asked of the person, once, after what's asked already.
    fn ask(&mut self, asking: Asking) {
        if !self.asking.contains(&asking) {
            self.asking.push_back(asking);
        }
    }

    fn hush(&mut self) {
        self.problem = None;
        self.note = None;
    }

    /// What each document holds, as `status` says it now: an edit made since the last poll is
    /// asked about too.
    fn look(&mut self) {
        for document in &mut self.open {
            document.look(&self.sessions);
        }
    }

    /// Shows the document of session `id`, if it's open.
    pub fn show(&mut self, id: &SessionId) {
        if self.open.iter().any(|d| d.id == *id) {
            self.shown = Some(*id);
        }
    }

    /// Opens the document at `path`. Nothing opens while a quit closes them.
    pub fn open(&mut self, path: impl Into<PathBuf>) {
        if self.quitting {
            return;
        }
        self.hush();
        let running = self.sessions.open(path, false);
        self.opened_next(String::new(), running);
    }

    /// A new, untitled part, with no file till its first save.
    pub fn new_part(&mut self) {
        if self.quitting {
            return;
        }
        self.hush();
        self.untitled += 1;
        let running = self.sessions.open_untitled();
        self.opened_next(untitled_name(self.untitled), running);
    }

    fn opened_next(&mut self, untitled: String, running: Running<Opened>) {
        self.opens += 1;
        self.opening.push(Opening {
            number: self.opens,
            untitled,
            running,
        });
    }

    /// Asks for the file dialog that picks a document to open.
    pub fn ask_open(&mut self) {
        if !self.quitting && self.dialog.is_none() {
            self.hush();
            self.dialog = Some(Dialog::Wanted(Panel::Open));
        }
    }

    /// Saves the document shown: an untitled part's first save asks where.
    pub fn save(&mut self) {
        let Some(id) = self.shown else {
            return;
        };
        self.hush();
        self.save_of(id, false);
    }

    fn save_of(&mut self, id: SessionId, close: bool) {
        let Some(document) = self.find_open(&id) else {
            return;
        };
        if document.path.is_some() {
            document.asks.push_back(Ask::Save { close });
        } else if let Some(closes) = document.naming() {
            // Its first save is under way: that one closes it.
            *closes |= close;
        } else {
            self.ask_save_as(id, close);
        }
    }

    /// Asks for the file dialog that names a new file for the document shown.
    pub fn save_as(&mut self) {
        if let Some(id) = self.shown {
            self.hush();
            self.ask_save_as(id, false);
        }
    }

    /// The dialog that names a file for `id`'s document, unless another is open: its own, if
    /// it's that, then closes it too, if `close`.
    fn ask_save_as(&mut self, id: SessionId, close: bool) {
        if self.find_open(&id).is_none() {
            return;
        }
        let Some(dialog) = &mut self.dialog else {
            self.dialog = Some(Dialog::Wanted(Panel::SaveAs { session: id, close }));
            return;
        };
        match dialog.panel() {
            Panel::SaveAs {
                session,
                close: closes,
            } if *session == id => *closes |= close,
            _ => self.note = Some(DIALOG_OPEN.to_owned()),
        }
    }

    /// Goes back to the file of the document shown, asking first, as it drops its edits.
    pub fn revert(&mut self) {
        if let Some(document) = self.shown().filter(|d| d.can_revert()) {
            let id = document.id;
            self.ask(Asking::Revert(id));
        }
    }

    /// Closes the document shown, asking first if it holds edits.
    pub fn close(&mut self) {
        let Some(id) = self.shown else {
            return;
        };
        self.look();
        let Some(document) = self.find_open(&id) else {
            return;
        };
        if document.changed {
            self.ask(Asking::Close(id));
        } else {
            document.asks.push_back(Ask::Close);
        }
        self.hush();
    }

    /// Closes the window ([`quit`](Self::quit)), asking first if any document holds edits.
    pub fn ask_quit(&mut self) {
        if self.quitting {
            return;
        }
        self.look();
        if self.unsaved().is_empty() {
            self.close_all(false);
        } else {
            self.ask(Asking::Quit);
        }
    }

    /// The names of the documents that hold edits.
    pub fn unsaved(&self) -> Vec<&str> {
        self.open
            .iter()
            .filter(|d| d.changed)
            .map(Document::name)
            .collect()
    }

    /// The name of the document what's asked is of, for its words.
    pub fn name(&self, id: &SessionId) -> &str {
        self.open
            .iter()
            .find(|d| d.id == *id)
            .map_or("the document", Document::name)
    }

    /// Every document closed, the changed ones saved first if `save`, else their edits
    /// dropped.
    fn close_all(&mut self, save: bool) {
        self.hush();
        self.quitting = true;
        self.quit_saves.clear();
        for document in self.open.iter_mut().filter(|d| !d.closing()) {
            if document.changed && save && document.path.is_none() {
                self.quit_saves.push_back(document.id);
                continue;
            }
            document.asks.push_back(match (document.changed, save) {
                (true, true) => Ask::Save { close: true },
                (true, false) => Ask::Revert { close: true },
                (false, _) => Ask::Close,
            });
        }
        if self.open.iter().any(Document::holds) {
            self.note = Some("The window closes once the documents are saved".to_owned());
        }
    }

    /// The person's answer to what's asked.
    pub fn answer(&mut self, answer: Answer) {
        let Some(asking) = self.asking.pop_front() else {
            return;
        };
        match (asking, answer) {
            (Asking::Replace { session, close, .. }, Answer::Cancel | Answer::Save) => {
                if close {
                    self.not_closed(&session);
                }
            }
            (
                Asking::Replace {
                    session,
                    path,
                    close,
                },
                Answer::Go,
            ) => {
                if let Some(document) = self.find_open(&session) {
                    document.asks.push_back(Ask::SaveAs {
                        path,
                        replace: true,
                        close,
                    });
                }
            }
            (Asking::Close(id), Answer::Cancel) => self.not_closed(&id),
            (Asking::Close(id), Answer::Save) => self.save_of(id, true),
            (Asking::Close(id), Answer::Go) => {
                if let Some(document) = self.find_open(&id) {
                    document.asks.push_back(Ask::Revert { close: true });
                }
            }
            (Asking::Quit, Answer::Cancel) => {}
            (Asking::Quit, Answer::Save) => self.close_all(true),
            (Asking::Quit, Answer::Go) => self.close_all(false),
            (Asking::Revert(_), Answer::Cancel | Answer::Save) => {}
            (Asking::Revert(id), Answer::Go) => {
                if let Some(document) = self.find_open(&id) {
                    document.asks.push_back(Ask::Revert { close: false });
                }
            }
        }
    }

    /// The file dialog to open now, taken once: what its answer is given back for, and what it
    /// starts with.
    pub fn take_panel(&mut self) -> Option<(Panel, Suggested)> {
        let Some(Dialog::Wanted(panel)) = &self.dialog else {
            return None;
        };
        let panel = panel.clone();
        self.dialog = Some(Dialog::Open(panel.clone()));
        let of = match &panel {
            Panel::Open => self.shown(),
            Panel::SaveAs { session, .. } => self.open.iter().find(|d| d.id == *session),
        };
        let folder = of
            .and_then(Document::path)
            .and_then(folder_of)
            .or_else(|| self.folder.clone());
        let name = match of.map(|d| (d.path(), d.name())) {
            Some((None, name)) => format!("{name}.{EXTENSION}"),
            Some((Some(_), name)) => name.to_owned(),
            None => String::new(),
        };
        Some((panel, Suggested { folder, name }))
    }

    /// The file dialog's answer: the path picked, none if it was cancelled, or why it didn't
    /// open.
    pub fn picked(&mut self, answer: Result<Option<PathBuf>, String>) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let panel = dialog.panel().clone();
        let refused = match answer {
            Ok(Some(path)) => match path.into_os_string().into_string() {
                Ok(path) => {
                    self.folder = folder_of(&path).or_else(|| self.folder.take());
                    match panel {
                        Panel::Open => self.open(path),
                        Panel::SaveAs { session, close } => {
                            let (path, added) = document_path(path);
                            if let Some(document) = self.find_open(&session) {
                                document.asks.push_back(Ask::SaveAs {
                                    path,
                                    // Never about a file named by the extension added.
                                    replace: DIALOG_ASKED && !added,
                                    close,
                                });
                            }
                        }
                    }
                    return;
                }
                Err(path) => Some(not_utf8_words(&path)),
            },
            Ok(None) => None,
            Err(why) => Some(format!("The file dialog didn't open: {why}")),
        };
        if let Panel::SaveAs {
            session,
            close: true,
        } = panel
        {
            self.not_closed(&session);
        }
        if refused.is_some() {
            self.problem = refused;
        }
    }

    /// `id`'s document, which was to close, stays open: a quit under way stops, and what's
    /// still asked for it (a file dialog, a file to replace) saves its document and leaves it
    /// open.
    fn not_closed(&mut self, id: &SessionId) {
        if !self.quitting {
            return;
        }
        self.quitting = false;
        self.quit_saves.clear();
        if let Some(Panel::SaveAs { close, .. }) = self.dialog.as_mut().map(Dialog::panel) {
            *close = false;
        }
        for asking in &mut self.asking {
            if let Asking::Replace { close, .. } = asking {
                *close = false;
            }
        }
        self.note = Some(quit_stopped_words(self.name(id)));
    }

    /// Every command's answer taken, if it has come, and the next thing asked of each document
    /// sent.
    pub fn poll(&mut self) {
        for Opening {
            number,
            untitled,
            running,
        } in std::mem::take(&mut self.opening)
        {
            match running.try_take() {
                Ok(response) => self.opened(number, untitled, response.result),
                Err(running) => self.opening.push(Opening {
                    number,
                    untitled,
                    running,
                }),
            }
        }
        let mut refused = Vec::new();
        for document in &mut self.open {
            match document.answered(&self.sessions) {
                None | Some(Ended::Done(None)) => {}
                Some(Ended::Done(note)) => {
                    self.note = note;
                    self.problem = None;
                }
                Some(Ended::Refused { why, closing }) => {
                    self.problem = Some(why);
                    if closing {
                        refused.push(document.id);
                    }
                }
                Some(Ended::Exists { path, close }) => {
                    self.asking.push_back(Asking::Replace {
                        session: document.id,
                        path,
                        close,
                    });
                }
            }
        }
        for id in refused {
            self.not_closed(&id);
        }
        self.next_quit_save();
        let mut edited = Vec::new();
        for document in &mut self.open {
            while let Some(idle) = document.advance(&self.sessions) {
                match idle {
                    Idle::Saved(note) => self.note = Some(note),
                    Idle::Edited => edited.push(document.id),
                }
            }
            if document.work.is_none() {
                document.look(&self.sessions);
            }
        }
        for id in edited {
            self.ask(Asking::Close(id));
        }
        if self.quitting
            && self.asking.is_empty()
            && self.quit_saves.is_empty()
            && self.dialog.is_none()
            && let Some(document) =
                (self.open.iter()).find(|d| d.changed && d.work.is_none() && d.asks.is_empty())
        {
            // Edited since the quit was asked, and not asked about.
            self.ask(Asking::Close(document.id));
        }
        self.open.retain(|d| !d.closed);
        // What was asked of a document that has closed goes with it.
        let open = &self.open;
        self.asking.retain(|asking| match asking {
            Asking::Close(id) | Asking::Revert(id) => open.iter().any(|d| d.id == *id),
            Asking::Replace { session, .. } => open.iter().any(|d| d.id == *session),
            Asking::Quit => true,
        });
        if self.shown().is_none() {
            self.shown = self.open.last().map(|d| d.id);
        }
    }

    /// An open's answer: its document listed in the order asked, and shown unless one asked for
    /// after it is open; or its refusal said.
    fn opened(&mut self, number: u64, untitled: String, result: Result<Opened, Problems>) {
        let opened = match result {
            Ok(opened) => opened,
            Err(problems) => {
                self.problem = Some(said(&problems));
                return;
            }
        };
        let id = opened.session;
        let at = self.open.partition_point(|d| d.number < number);
        let newest = at == self.open.len();
        self.open
            .insert(at, Document::new(opened, untitled, number));
        if newest {
            self.shown = Some(id);
        }
    }

    /// The next of a quit's untitled parts asked for a file, once nothing else is asked.
    fn next_quit_save(&mut self) {
        while self.quitting && self.asking.is_empty() && self.dialog.is_none() {
            let Some(id) = self.quit_saves.pop_front() else {
                return;
            };
            self.save_of(id, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use crate::testing::{BLOCK, edit, replace, sessions};

    /// A directory holding the block in each file of `files`, and sessions on the fake kernel.
    fn blocks(files: &[&str]) -> (tempfile::TempDir, Arc<Sessions<impl Clients + 'static>>) {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            std::fs::write(dir.path().join(file), BLOCK).unwrap();
        }
        let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
        (dir, sessions)
    }

    /// `documents` polled till `done`, or the test failed naming `what`.
    fn until<P: Clients + 'static>(
        documents: &mut Documents<P>,
        what: &str,
        done: impl Fn(&Documents<P>) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            documents.poll();
            if done(documents) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "waited till {what}: open {:?}, asked {:?}, problem {:?}, note {:?}",
                names(documents),
                documents.asking(),
                documents.problem(),
                documents.note()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn names<P: Clients + 'static>(documents: &Documents<P>) -> Vec<&str> {
        documents.list().iter().map(Document::name).collect()
    }

    /// The document shown edited, its block `length` mm long, and seen to be.
    fn edited<P: Clients + 'static>(documents: &mut Documents<P>, length: u32) -> SessionId {
        let id = *documents.shown().unwrap().id();
        edit(&documents.sessions, &id, length);
        until(documents, "the edit is seen", |d| {
            d.list().iter().any(|d| *d.id() == id && d.unsaved())
        });
        id
    }

    /// Whether the file `name` of `dir` holds a block `length` mm long.
    fn holds(dir: &tempfile::TempDir, name: &str, length: u32) -> bool {
        let text = std::fs::read_to_string(dir.path().join(name)).unwrap();
        text.contains(&format!("\"length\": {length}"))
    }

    #[test]
    fn documents_are_listed_as_they_were_asked_for_and_the_newest_is_shown() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        assert!(documents.shown().is_none() && !documents.opening());
        documents.open(dir.path().join("a.silico"));
        documents.new_part();
        documents.new_part();
        assert!(documents.opening());
        until(&mut documents, "all three are open", |d| !d.opening());
        assert_eq!(names(&documents), ["a.silico", "Untitled", "Untitled 2"]);
        assert_eq!(documents.shown().unwrap().name(), "Untitled 2");
        // Untitled, a part's first save writes it whether it has edits or not.
        assert!(documents.shown().unwrap().can_save());
        assert!(!documents.shown().unwrap().can_revert());
        let first = *documents.list()[0].id();
        documents.show(&first);
        assert_eq!(documents.shown().unwrap().name(), "a.silico");
        assert!(!documents.shown().unwrap().can_save());
        // Closed, unedited, with nothing asked: the last of the rest is shown.
        documents.close();
        assert!(documents.shown().unwrap().closing());
        until(&mut documents, "the first is closed", |d| {
            d.list().len() == 2
        });
        assert_eq!(documents.asking(), None);
        assert_eq!(documents.shown().unwrap().name(), "Untitled 2");
        // One that has closed can't be shown: the one shown stays.
        documents.show(&first);
        assert_eq!(documents.shown().unwrap().name(), "Untitled 2");
    }

    #[test]
    fn a_refused_open_is_said_in_the_cores_words_till_the_next_command() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let missing = dir.path().join("missing.silico");
        let refused = sessions.open(&missing, false).wait().result.err().unwrap();
        let mut documents = Documents::new(sessions);
        documents.open(&missing);
        until(&mut documents, "it's refused", |d| d.problem().is_some());
        // With what it suggests.
        let error = &refused.errors()[0];
        let words = format!("{} ({})", error.message(), error.suggestion().unwrap());
        assert_eq!(documents.problem(), Some(words.as_str()));
        assert!(documents.list().is_empty());
        documents.open(dir.path().join("a.silico"));
        assert_eq!(documents.problem(), None);
        until(&mut documents, "the other is open", |d| d.shown().is_some());
    }

    #[test]
    fn a_save_writes_the_edits_and_one_with_none_says_theres_nothing_to_save() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        edited(&mut documents, 41);
        assert_eq!(documents.unsaved(), ["a.silico"]);
        assert!(documents.shown().unwrap().can_save());
        assert!(documents.shown().unwrap().can_revert());
        assert!(holds(&dir, "a.silico", 40));
        documents.save();
        until(&mut documents, "it's saved", |d| d.note().is_some());
        let note = documents.note().unwrap();
        assert!(note.starts_with("Saved a.silico (revision "), "{note}");
        assert!(holds(&dir, "a.silico", 41));
        assert!(documents.unsaved().is_empty());
        // Said once the file's been compared, off this thread, and found as it was written.
        let deadline = Instant::now() + Duration::from_secs(20);
        while documents.note() != Some("Nothing to save: a.silico matches the file.") {
            assert!(Instant::now() < deadline, "{:?}", documents.note());
            documents.save();
            documents.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_close_asks_of_unsaved_edits_and_does_as_its_answered() {
        for (answer, length) in [(Answer::Go, 40), (Answer::Save, 41)] {
            let (dir, sessions) = blocks(&["a.silico"]);
            let mut documents = Documents::new(sessions);
            documents.open(dir.path().join("a.silico"));
            until(&mut documents, "it's open", |d| d.shown().is_some());
            let id = edited(&mut documents, 41);
            documents.close();
            documents.close();
            assert_eq!(documents.asking(), Some(&Asking::Close(id)));
            assert_eq!(documents.name(&id), "a.silico");
            documents.answer(Answer::Cancel);
            // Asked once, however often it's closed.
            assert_eq!(documents.asking(), None);
            documents.poll();
            assert!(documents.shown().is_some_and(|d| !d.closing()));
            documents.close();
            documents.answer(answer);
            assert!(documents.shown().unwrap().closing());
            until(&mut documents, "it's closed", |d| d.list().is_empty());
            assert!(documents.shown().is_none());
            assert!(holds(&dir, "a.silico", length), "{answer:?}");
            assert_eq!(documents.problem(), None);
        }
    }

    #[test]
    fn a_revert_asks_then_drops_the_edits_and_keeps_the_document_open() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        // With no edits, nothing to ask.
        documents.revert();
        assert_eq!(documents.asking(), None);
        let id = edited(&mut documents, 41);
        documents.revert();
        assert_eq!(documents.asking(), Some(&Asking::Revert(id)));
        documents.answer(Answer::Go);
        until(&mut documents, "the edits are dropped", |d| {
            d.unsaved().is_empty()
        });
        let text = sessions.text(&id, None).wait().result.unwrap();
        assert!(format!("{text:?}").contains("40"));
        assert!(!format!("{text:?}").contains("41"));
        assert_eq!(documents.list().len(), 1);
        assert!(holds(&dir, "a.silico", 40));
    }

    #[test]
    fn a_revert_of_edits_already_gone_does_nothing_and_says_nothing() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let id = edited(&mut documents, 41);
        documents.revert();
        assert_eq!(documents.asking(), Some(&Asking::Revert(id)));
        // Dropped by another client while the person was asked.
        sessions.rollback(&id).wait().result.unwrap();
        documents.answer(Answer::Go);
        documents.poll();
        // Nothing is left to roll back, which would be refused: nothing is sent.
        let document = &documents.list()[0];
        assert!(document.work.is_none() && document.asks.is_empty());
        assert_eq!(documents.problem(), None);
        assert!(documents.unsaved().is_empty());
    }

    #[test]
    fn a_close_that_saves_an_untitled_part_uses_the_dialog_its_save_opened() {
        let (dir, sessions) = blocks(&[]);
        let mut documents = Documents::new(sessions);
        let session = part(&mut documents, 42);
        documents.save();
        documents.close();
        documents.answer(Answer::Save);
        assert_eq!(documents.note(), None);
        let (panel, _) = documents.take_panel().unwrap();
        assert_eq!(
            panel,
            Panel::SaveAs {
                session,
                close: true
            }
        );
        documents.picked(Ok(Some(dir.path().join("part"))));
        until(&mut documents, "it's closed", |d| d.list().is_empty());
        assert_eq!(documents.take_panel(), None);
        assert!(holds(&dir, "part.silico", 42));
    }

    #[test]
    fn a_save_while_anothers_dialog_is_open_is_refused_and_leaves_that_dialog_as_it_was() {
        let (dir, sessions) = blocks(&[]);
        let mut documents = Documents::new(sessions);
        let first = part(&mut documents, 41);
        let second = part(&mut documents, 42);
        documents.show(&first);
        documents.save();
        documents.show(&second);
        documents.close();
        documents.answer(Answer::Save);
        assert_eq!(documents.note(), Some("A file dialog is already open"));
        let (panel, _) = documents.take_panel().unwrap();
        assert_eq!(
            panel,
            Panel::SaveAs {
                session: first,
                close: false
            }
        );
        documents.picked(Ok(Some(dir.path().join("part"))));
        until(&mut documents, "the first is saved", |d| {
            names(d) == ["part.silico", "Untitled 2"] && d.unsaved() == ["Untitled 2"]
        });
        assert!(documents.list().iter().all(|d| !d.closing()));
        assert!(holds(&dir, "part.silico", 41));
    }

    #[test]
    fn an_untitled_part_is_saved_where_the_dialog_says() {
        let (dir, sessions) = blocks(&["taken.silico"]);
        let mut documents = Documents::new(sessions);
        documents.new_part();
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let session = *documents.shown().unwrap().id();
        documents.save();
        let (panel, suggested) = documents.take_panel().unwrap();
        assert_eq!(
            panel,
            Panel::SaveAs {
                session,
                close: false
            }
        );
        assert_eq!(suggested.name, "Untitled.silico");
        assert_eq!(suggested.folder, None);
        // Taken once, and no other dialog while it's open.
        assert_eq!(documents.take_panel(), None);
        documents.ask_open();
        assert_eq!(documents.take_panel(), None);
        // A name with no extension is given one: a file already there by that name is one the
        // dialog never asked about, so it's asked about here.
        documents.picked(Ok(Some(dir.path().join("taken"))));
        until(&mut documents, "the file's found", |d| d.asking().is_some());
        let path = dir.path().join("taken.silico").to_str().unwrap().to_owned();
        assert_eq!(
            documents.asking(),
            Some(&Asking::Replace {
                session,
                path: path.clone(),
                close: false
            })
        );
        documents.answer(Answer::Cancel);
        documents.poll();
        assert!(documents.shown().unwrap().path().is_none());
        assert!(holds(&dir, "taken.silico", 40));
        // The next dialog opens where the last picked.
        documents.save();
        let (_, suggested) = documents.take_panel().unwrap();
        let folder = std::path::absolute(dir.path()).unwrap();
        assert_eq!(suggested.folder, Some(folder.clone()));
        documents.picked(Ok(Some(dir.path().join("taken"))));
        until(&mut documents, "it's asked again", |d| d.asking().is_some());
        documents.answer(Answer::Go);
        until(&mut documents, "it's saved", |d| d.note().is_some());
        let shown = documents.shown().unwrap();
        assert_eq!(shown.name(), "taken.silico");
        assert!(!shown.can_save());
        assert!(!holds(&dir, "taken.silico", 40));
        // Named as it is, its dialog has asked already, but on macOS, where it may have asked
        // about another.
        std::fs::write(dir.path().join("other.silico"), BLOCK).unwrap();
        documents.save_as();
        let (_, suggested) = documents.take_panel().unwrap();
        assert_eq!(suggested.name, "taken.silico");
        documents.picked(Ok(Some(dir.path().join("other.silico"))));
        if cfg!(target_os = "macos") {
            until(&mut documents, "it's asked here", |d| d.asking().is_some());
            documents.answer(Answer::Go);
        }
        until(&mut documents, "it's saved as the other", |d| {
            d.shown().unwrap().name() == "other.silico"
        });
        assert_eq!(documents.asking(), None);
        assert!(!holds(&dir, "other.silico", 40));
    }

    #[test]
    fn a_file_dialog_that_wont_open_is_said_and_one_cancelled_isnt() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        documents.ask_open();
        assert!(matches!(documents.take_panel(), Some((Panel::Open, _))));
        documents.picked(Ok(None));
        assert_eq!(documents.problem(), None);
        documents.ask_open();
        documents.take_panel().unwrap();
        documents.picked(Err("no portal".to_owned()));
        assert_eq!(
            documents.problem(),
            Some("The file dialog didn't open: no portal")
        );
        documents.ask_open();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(dir.path().join("a.silico"))));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        assert_eq!(names(&documents), ["a.silico"]);
    }

    #[test]
    fn a_quit_saves_each_changed_document_and_stops_where_one_isnt_closed() {
        let (dir, sessions) = blocks(&["a.silico", "b.silico"]);
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        edited(&mut documents, 41);
        documents.open(dir.path().join("b.silico"));
        documents.new_part();
        until(&mut documents, "all are open", |d| !d.opening());
        let untitled = edited(&mut documents, 42);
        documents.ask_quit();
        assert_eq!(documents.asking(), Some(&Asking::Quit));
        assert_eq!(documents.unsaved(), ["a.silico", "Untitled"]);
        documents.answer(Answer::Cancel);
        documents.poll();
        assert_eq!(documents.list().len(), 3);
        // Saved: the untitled part asks where, and cancelled there, the quit stops.
        documents.ask_quit();
        documents.answer(Answer::Save);
        until(&mut documents, "the others are closed", |d| {
            d.list().len() == 1
        });
        assert!(holds(&dir, "a.silico", 41));
        assert!(!documents.quit());
        // Nothing opens meanwhile.
        documents.open(dir.path().join("b.silico"));
        documents.new_part();
        assert!(!documents.opening());
        let (panel, _) = documents.take_panel().unwrap();
        assert_eq!(
            panel,
            Panel::SaveAs {
                session: untitled,
                close: true
            }
        );
        documents.picked(Ok(None));
        assert_eq!(
            documents.note(),
            Some("Quit stopped: Untitled wasn't closed")
        );
        documents.poll();
        assert_eq!(names(&documents), ["Untitled"]);
        // Again, named this time: saved, closed, and the window with it.
        documents.ask_quit();
        documents.answer(Answer::Save);
        documents.poll();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(dir.path().join("part"))));
        until(&mut documents, "the quit is done", Documents::quit);
        assert!(holds(&dir, "part.silico", 42));
    }

    #[test]
    fn a_quit_without_saving_drops_the_edits_and_one_with_none_asks_nothing() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        edited(&mut documents, 41);
        // An untitled part's too, and no file is asked for it.
        part(&mut documents, 42);
        documents.ask_quit();
        documents.answer(Answer::Go);
        // At once: nothing is left to save.
        assert!(documents.quit());
        documents.poll();
        assert!(documents.quit());
        assert_eq!(documents.take_panel(), None);
        until(&mut documents, "the quit is done", Documents::quit);
        assert!(holds(&dir, "a.silico", 40));
        let mut documents = Documents::new(sessions);
        assert!(!documents.quit());
        documents.ask_quit();
        assert!(documents.quit());
        assert_eq!(documents.asking(), None);
    }

    /// `documents`, with a new part shown and edited, `length` mm long.
    fn part<P: Clients + 'static>(documents: &mut Documents<P>, length: u32) -> SessionId {
        documents.new_part();
        until(documents, "the part is made", |d| !d.opening());
        edited(documents, length)
    }

    #[test]
    fn a_quit_waits_for_nothing_opening_or_closing_and_asks_nothing_of_the_unedited() {
        let (dir, sessions) = blocks(&["a.silico", "b.silico"]);
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        documents.open(dir.path().join("b.silico"));
        documents.close();
        documents.ask_quit();
        assert_eq!(documents.asking(), None);
        assert_eq!(documents.note(), None);
        // Neither the open under way nor the close is answered yet.
        assert!(documents.quit());
        assert!(documents.opening());
        assert_eq!(names(&documents), ["a.silico"]);
    }

    #[test]
    fn a_quit_whose_save_is_refused_stops_and_the_window_still_works() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let first = edited(&mut documents, 41);
        let untitled = part(&mut documents, 42);
        // Written by another program since: a save of it is refused.
        let theirs = BLOCK.replace("\"length\": 40", "\"length\": 50");
        std::fs::write(dir.path().join("a.silico"), theirs).unwrap();
        documents.ask_quit();
        documents.answer(Answer::Save);
        assert!(!documents.quit());
        assert_eq!(
            documents.note(),
            Some("The window closes once the documents are saved")
        );
        until(&mut documents, "the save is refused", |d| {
            d.problem().is_some()
        });
        assert_eq!(
            documents.note(),
            Some("Quit stopped: a.silico wasn't closed")
        );
        assert!(!documents.quit());
        assert_eq!(names(&documents), ["a.silico", "Untitled"]);
        assert!(documents.list().iter().all(|d| !d.closing()));
        assert!(holds(&dir, "a.silico", 50));
        // The untitled part's dialog, asked for by the quit, now saves it and leaves it open.
        let (panel, _) = documents.take_panel().unwrap();
        assert!(matches!(panel, Panel::SaveAs { session, .. } if session == untitled));
        documents.picked(Ok(Some(dir.path().join("part"))));
        until(&mut documents, "the part is saved", |d| {
            names(d) == ["a.silico", "part.silico"] && d.unsaved() == ["a.silico"]
        });
        assert!(documents.list().iter().all(|d| !d.closing()));
        // And the window works: a part is made, and the first closed, its edits dropped.
        documents.new_part();
        until(&mut documents, "another is made", |d| d.list().len() == 3);
        documents.show(&first);
        documents.close();
        documents.answer(Answer::Go);
        until(&mut documents, "the first is closed", |d| {
            names(d) == ["part.silico", "Untitled 2"]
        });
    }

    #[test]
    fn a_quit_stops_where_a_file_isnt_to_be_replaced() {
        let (dir, sessions) = blocks(&["taken.silico"]);
        let mut documents = Documents::new(sessions);
        let session = part(&mut documents, 42);
        documents.ask_quit();
        documents.answer(Answer::Save);
        documents.poll();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(dir.path().join("taken"))));
        until(&mut documents, "the file's found", |d| d.asking().is_some());
        assert!(matches!(
            documents.asking(),
            Some(Asking::Replace { close: true, .. })
        ));
        assert!(!documents.quit());
        documents.answer(Answer::Cancel);
        documents.poll();
        assert_eq!(
            documents.note(),
            Some("Quit stopped: Untitled wasn't closed")
        );
        assert!(!documents.quit());
        assert_eq!(documents.unsaved(), ["Untitled"]);
        assert_eq!(documents.shown().map(Document::id), Some(&session));
        assert!(holds(&dir, "taken.silico", 40));
        // Replaced this time, and the window closed with it.
        documents.ask_quit();
        documents.answer(Answer::Save);
        documents.poll();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(dir.path().join("taken"))));
        until(&mut documents, "it's asked again", |d| d.asking().is_some());
        documents.answer(Answer::Go);
        until(&mut documents, "the quit is done", Documents::quit);
        assert!(holds(&dir, "taken.silico", 42));
    }

    #[test]
    fn a_quit_waits_for_a_first_save_under_way_and_asks_no_second_file() {
        let (dir, sessions) = blocks(&[]);
        let mut documents = Documents::new(sessions);
        part(&mut documents, 42);
        documents.save();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(dir.path().join("part"))));
        // Its save is asked for; nothing has answered.
        documents.ask_quit();
        documents.answer(Answer::Save);
        assert!(!documents.quit());
        // That save closes it.
        documents.poll();
        assert!(documents.list()[0].closing());
        until(&mut documents, "the quit is done", Documents::quit);
        assert_eq!(documents.take_panel(), None);
        assert!(holds(&dir, "part.silico", 42));
    }

    #[test]
    fn a_quit_asks_a_file_for_each_untitled_part_one_dialog_at_a_time() {
        let (dir, sessions) = blocks(&[]);
        let mut documents = Documents::new(sessions);
        let parts = [part(&mut documents, 41), part(&mut documents, 42)];
        documents.ask_quit();
        documents.answer(Answer::Save);
        for (session, name) in parts.into_iter().zip(["one", "two"]) {
            until(&mut documents, "its dialog is asked for", |d| {
                d.dialog.is_some()
            });
            let (panel, _) = documents.take_panel().unwrap();
            assert_eq!(
                panel,
                Panel::SaveAs {
                    session,
                    close: true
                }
            );
            // While it's open, the next waits.
            documents.poll();
            assert_eq!(documents.take_panel(), None);
            assert_eq!(
                documents.note(),
                Some("The window closes once the documents are saved")
            );
            documents.picked(Ok(Some(dir.path().join(name))));
        }
        until(&mut documents, "the quit is done", Documents::quit);
        assert_eq!(documents.asking(), None);
        assert!(holds(&dir, "one.silico", 41) && holds(&dir, "two.silico", 42));
    }

    #[test]
    fn a_close_asks_of_an_edit_made_since_the_last_poll() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let id = *documents.shown().unwrap().id();
        edit(&sessions, &id, 41);
        documents.close();
        assert_eq!(documents.asking(), Some(&Asking::Close(id)));
        documents.answer(Answer::Cancel);
        // Edited after it was asked to close, before it does: asked, not dropped.
        sessions.rollback(&id).wait().result.unwrap();
        documents.poll();
        documents.close();
        assert_eq!(documents.asking(), None);
        edit(&sessions, &id, 42);
        documents.poll();
        assert_eq!(documents.asking(), Some(&Asking::Close(id)));
        assert!(!documents.shown().unwrap().closing());
        documents.answer(Answer::Save);
        until(&mut documents, "it's closed", |d| d.list().is_empty());
        assert!(holds(&dir, "a.silico", 42));
    }

    #[test]
    fn a_quit_asks_of_an_edit_made_since_the_last_poll() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let id = *documents.shown().unwrap().id();
        edit(&sessions, &id, 41);
        documents.ask_quit();
        assert_eq!(documents.asking(), Some(&Asking::Quit));
        documents.answer(Answer::Cancel);
        sessions.rollback(&id).wait().result.unwrap();
        documents.ask_quit();
        edit(&sessions, &id, 42);
        documents.poll();
        // The quit waits on what's asked of it, and stops if it isn't to close.
        assert_eq!(documents.asking(), Some(&Asking::Close(id)));
        assert!(!documents.quit());
        documents.answer(Answer::Cancel);
        assert!(!documents.quit());
        assert_eq!(
            documents.note(),
            Some("Quit stopped: a.silico wasn't closed")
        );
        assert_eq!(documents.unsaved(), ["a.silico"]);
    }

    #[test]
    fn a_transaction_with_no_edits_is_closed_with_nothing_asked() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let id = *documents.shown().unwrap().id();
        sessions.begin(&id).wait().result.unwrap();
        documents.close();
        assert_eq!(documents.asking(), None);
        until(&mut documents, "it's closed", |d| d.list().is_empty());
        assert_eq!(documents.problem(), None);
        assert!(sessions.status(&id).result.is_err());
    }

    #[test]
    fn a_save_as_to_its_own_file_saves_it() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        edited(&mut documents, 41);
        documents.save_as();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(dir.path().join("a.silico"))));
        until(&mut documents, "it's saved", |d| d.note().is_some());
        let note = documents.note().unwrap();
        assert!(note.starts_with("Saved a.silico (revision "), "{note}");
        assert_eq!(documents.asking(), None);
        assert!(holds(&dir, "a.silico", 41));
    }

    #[test]
    fn a_refused_save_as_leaves_no_transaction_but_one_edited_since() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let id = *documents.shown().unwrap().id();
        let open = || {
            let status = sessions.status(&id).result.unwrap();
            status.transaction.is_some()
        };
        let nowhere = dir.path().join("nowhere").join("b.silico");
        documents.save_as();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(nowhere.clone())));
        until(&mut documents, "it's refused", |d| d.problem().is_some());
        until(&mut documents, "its transaction is gone", |d| {
            !open() && d.list()[0].work.is_none()
        });
        assert_eq!(documents.shown().unwrap().name(), "a.silico");
        // Edited, in the transaction begun for it, before its refusal is taken.
        documents.save_as();
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(nowhere)));
        documents.poll();
        replace(&sessions, &id, 41).wait().result.unwrap();
        until(&mut documents, "it's refused again", |d| {
            d.problem().is_some()
        });
        // Whatever it was then asked has been sent: a command after it has answered.
        documents.poll();
        sessions.text(&id, None).wait().result.unwrap();
        documents.poll();
        assert_eq!(documents.unsaved(), ["a.silico"]);
    }

    #[test]
    fn an_open_answered_late_is_listed_in_its_place_and_doesnt_take_the_window() {
        let (dir, sessions) = blocks(&["a.silico", "b.silico"]);
        let open = |name: &str| sessions.open(dir.path().join(name), false).wait().result;
        let mut documents = Documents::new(Arc::clone(&sessions));
        documents.opened(2, String::new(), open("b.silico"));
        documents.opened(1, String::new(), open("a.silico"));
        assert_eq!(names(&documents), ["a.silico", "b.silico"]);
        assert_eq!(documents.shown().unwrap().name(), "b.silico");
        documents.opened(3, untitled_name(1), sessions.open_untitled().wait().result);
        assert_eq!(names(&documents), ["a.silico", "b.silico", "Untitled"]);
        assert_eq!(documents.shown().unwrap().name(), "Untitled");
    }

    #[test]
    fn a_second_file_dialog_is_refused_while_one_is_open() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        documents.ask_open();
        documents.save_as();
        assert_eq!(documents.note(), Some("A file dialog is already open"));
        assert!(matches!(documents.take_panel(), Some((Panel::Open, _))));
        assert_eq!(documents.take_panel(), None);
    }

    #[test]
    fn a_quit_stops_where_a_save_as_under_way_fails() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let theirs = BLOCK.replace("\"length\": 40", "\"length\": 50");
        std::fs::write(dir.path().join("taken.silico"), theirs).unwrap();
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        let save_as = |documents: &mut Documents<_>, to: PathBuf| {
            documents.save_as();
            documents.take_panel().unwrap();
            documents.picked(Ok(Some(to)));
        };
        save_as(&mut documents, dir.path().join("nowhere").join("b.silico"));
        documents.ask_quit();
        until(&mut documents, "it's refused", |d| d.problem().is_some());
        assert!(!documents.quit());
        assert_eq!(
            documents.note(),
            Some("Quit stopped: a.silico wasn't closed")
        );
        assert!(!documents.shown().unwrap().closing());
        // A file found there: the question holds the quit, and the close, till it's answered.
        save_as(&mut documents, dir.path().join("taken"));
        documents.ask_quit();
        until(&mut documents, "the file's found", |d| d.asking().is_some());
        for _ in 0..20 {
            documents.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(
            documents.asking(),
            Some(Asking::Replace { close: true, .. })
        ));
        assert!(!documents.quit());
        documents.answer(Answer::Go);
        until(&mut documents, "the quit is done", Documents::quit);
        assert!(holds(&dir, "taken.silico", 40));
    }

    #[test]
    fn a_quit_asks_of_a_document_opened_and_edited_during_it() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        part(&mut documents, 42);
        documents.open(dir.path().join("a.silico"));
        documents.ask_quit();
        documents.answer(Answer::Save);
        until(&mut documents, "it's open", |d| !d.opening());
        let late = *documents.list()[1].id();
        documents.show(&late);
        edited(&mut documents, 41);
        documents.take_panel().unwrap();
        documents.picked(Ok(Some(dir.path().join("part"))));
        until(&mut documents, "the part is closed", |d| {
            names(d) == ["a.silico"]
        });
        documents.poll();
        assert_eq!(documents.asking(), Some(&Asking::Close(late)));
        assert!(!documents.quit());
        documents.answer(Answer::Go);
        until(&mut documents, "the quit is done", Documents::quit);
        assert!(holds(&dir, "a.silico", 40));
    }

    #[test]
    fn a_quit_doesnt_wait_for_a_dialog_of_a_document_with_nothing_to_save() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let mut documents = Documents::new(sessions);
        documents.open(dir.path().join("a.silico"));
        until(&mut documents, "it's open", |d| d.shown().is_some());
        documents.save_as();
        documents.take_panel().unwrap();
        documents.ask_quit();
        assert!(documents.quit());
    }
}
