//! The documents open in the window: New, Open, Save, Save As, Revert, and Close, and what
//! each asks first, as the egui app has them (docs/design/m5.0-app.md, section 4;
//! docs/ux/solidworks.md, §6). Each is a session of the core's; every command runs off the UI
//! thread and is taken as it answers ([`Documents::poll`]), never waited for.
//!
//! Nothing here is GPUI's: the shell draws what these say, opens the file dialog
//! [`Documents::take_panel`] asks for, and gives back its answer.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use silico_core::command::{
    Begun, Closed, Committed, Opened, Problems, Response, RolledBack, Running, SessionId,
    SessionInfo, Sessions,
};
use silico_core::disk::Disk;
use silico_core::kernel::Clients;
use silico_ui::files::{EXTENSION, document_path, folder_of, name_of};
use silico_ui::words::{nothing_to_save_words, saved_words};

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

    /// The next thing asked of it sent, if nothing it was asked before is still to answer.
    /// What there's to say, if there's nothing to do.
    fn advance<P: Clients + 'static>(&mut self, sessions: &Sessions<P>) -> Option<String> {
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
                        return Some(nothing_to_save_words(self.name()));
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
                Ask::Revert { close: false } => None,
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
                        if began.is_some() {
                            // The transaction begun for it holds nothing: rolled back, before
                            // anything else is asked.
                            self.asks.push_front(Ask::Revert { close: false });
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
    untitled: u32,
    /// What the person is asked, the first first.
    asking: VecDeque<Asking>,
    /// The file dialog wanted or open, and whether it's been taken to be opened.
    panel: Option<(Panel, bool)>,
    /// The folder a dialog last picked in.
    folder: Option<PathBuf>,
    /// Whether every document is closing, for the window to close, and the changed untitled
    /// parts still to be asked a file for.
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
            panel: None,
            folder: None,
            quitting: false,
            quit_saves: VecDeque::new(),
            problem: None,
            note: None,
        }
    }

    /// The documents open, in the order they opened.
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

    /// Whether a quit has closed every document: the window may close.
    pub fn quit(&self) -> bool {
        self.quitting && self.open.is_empty() && self.opening.is_empty()
    }

    fn find(&mut self, id: &SessionId) -> Option<&mut Document> {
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

    /// A new, untitled part, with no file till its first save: "Untitled", then
    /// "Untitled 2", and so on.
    pub fn new_part(&mut self) {
        if self.quitting {
            return;
        }
        self.hush();
        self.untitled += 1;
        let name = match self.untitled {
            1 => "Untitled".to_owned(),
            n => format!("Untitled {n}"),
        };
        let running = self.sessions.open_untitled();
        self.opened_next(name, running);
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
        if !self.quitting && self.panel.is_none() {
            self.hush();
            self.panel = Some((Panel::Open, false));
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
        let Some(document) = self.find(&id) else {
            return;
        };
        if document.path.is_none() {
            self.ask_save_as(id, close);
        } else {
            document.asks.push_back(Ask::Save { close });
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
        if self.find(&id).is_none() {
            return;
        }
        match &mut self.panel {
            None => self.panel = Some((Panel::SaveAs { session: id, close }, false)),
            Some((
                Panel::SaveAs {
                    session,
                    close: closes,
                },
                _,
            )) if *session == id => {
                *closes |= close;
            }
            Some(_) => self.note = Some("A file dialog is already open".to_owned()),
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
        let Some(document) = self.find(&id) else {
            return;
        };
        if document.changed {
            self.ask(Asking::Close(id));
        } else {
            document.asks.push_back(Ask::Close);
        }
        self.hush();
    }

    /// Closes every document for the window to close ([`quit`](Self::quit)), asking first if
    /// any holds edits.
    pub fn ask_quit(&mut self) {
        if self.quitting {
            return;
        }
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
                if let Some(document) = self.find(&session) {
                    document.asks.push_back(Ask::SaveAs {
                        path,
                        replace: true,
                        close,
                    });
                }
            }
            (_, Answer::Cancel) | (Asking::Revert(_), Answer::Save) => {}
            (Asking::Close(id), Answer::Save) => self.save_of(id, true),
            (Asking::Close(id), Answer::Go) => {
                if let Some(document) = self.find(&id) {
                    document.asks.push_back(Ask::Revert { close: true });
                }
            }
            (Asking::Quit, Answer::Save) => self.close_all(true),
            (Asking::Quit, Answer::Go) => self.close_all(false),
            (Asking::Revert(id), Answer::Go) => {
                if let Some(document) = self.find(&id) {
                    document.asks.push_back(Ask::Revert { close: false });
                }
            }
        }
    }

    /// The file dialog to open now, taken once: what its answer is given back for, and what it
    /// starts with.
    pub fn take_panel(&mut self) -> Option<(Panel, Suggested)> {
        let (panel, taken) = self.panel.as_mut().filter(|(_, taken)| !taken)?;
        *taken = true;
        let panel = panel.clone();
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
        let Some((panel, _)) = self.panel.take() else {
            return;
        };
        let refused = match answer {
            Ok(Some(path)) => match path.into_os_string().into_string() {
                Ok(path) => {
                    self.folder = folder_of(&path).or_else(|| self.folder.take());
                    match panel {
                        Panel::Open => self.open(path),
                        Panel::SaveAs { session, close } => {
                            let (path, added) = document_path(path);
                            if let Some(document) = self.find(&session) {
                                document.asks.push_back(Ask::SaveAs {
                                    path,
                                    // The dialog asked about a file it named, never about
                                    // one named by the extension added.
                                    replace: !added,
                                    close,
                                });
                            }
                        }
                    }
                    return;
                }
                Err(path) => Some(format!(
                    "{} isn't UTF-8, so it can't be named exactly: rename it, or pick another",
                    Path::new(&path).display()
                )),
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

    /// `id`'s document, which was to close, stays open: a quit under way stops.
    fn not_closed(&mut self, id: &SessionId) {
        if self.quitting {
            self.quitting = false;
            self.quit_saves.clear();
            self.note = Some(format!("Quit stopped: {} wasn't closed", self.name(id)));
        }
    }

    /// Every command's answer taken, if it has come, and the next thing asked of each document
    /// sent. Whether the document shown is another than before.
    pub fn poll(&mut self) -> bool {
        let before = self.shown;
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
            if let Some(note) = document.advance(&self.sessions) {
                self.note = Some(note);
            }
            if document.work.is_none() {
                document.look(&self.sessions);
            }
        }
        for id in refused {
            self.not_closed(&id);
        }
        self.next_quit_save();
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
        self.shown != before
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
        let mut document = Document::new(opened, untitled, number);
        if self.quitting {
            // Asked for before the quit: closed at once.
            document.asks.push_back(Ask::Close);
        }
        let at = self.open.partition_point(|d| d.number < number);
        let newest = at == self.open.len();
        self.open.insert(at, document);
        if newest {
            self.shown = Some(id);
        }
    }

    /// The next of a quit's untitled parts asked for a file, once nothing else is asked.
    fn next_quit_save(&mut self) {
        while self.quitting && self.asking.is_empty() && self.panel.is_none() {
            let Some(id) = self.quit_saves.pop_front() else {
                return;
            };
            self.save_of(id, true);
        }
    }
}

/// The first problem's words.
fn said(problems: &Problems) -> String {
    problems.errors().first().map_or_else(
        || "The core refused it without saying why.".to_owned(),
        |e| e.message().to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use crate::testing::{BLOCK, edit, sessions};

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
    }

    #[test]
    fn a_refused_open_is_said_in_the_cores_words_till_the_next_command() {
        let (dir, sessions) = blocks(&["a.silico"]);
        let missing = dir.path().join("missing.silico");
        let refused = sessions.open(&missing, false).wait().result.err().unwrap();
        let mut documents = Documents::new(sessions);
        documents.open(&missing);
        until(&mut documents, "it's refused", |d| d.problem().is_some());
        assert_eq!(documents.problem(), Some(refused.errors()[0].message()));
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
        // Named as it is, its dialog has asked already.
        std::fs::write(dir.path().join("other.silico"), BLOCK).unwrap();
        documents.save_as();
        let (_, suggested) = documents.take_panel().unwrap();
        assert_eq!(suggested.name, "taken.silico");
        documents.picked(Ok(Some(dir.path().join("other.silico"))));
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
        documents.ask_quit();
        documents.answer(Answer::Go);
        until(&mut documents, "the quit is done", Documents::quit);
        assert!(holds(&dir, "a.silico", 40));
        let mut documents = Documents::new(sessions);
        assert!(!documents.quit());
        documents.ask_quit();
        assert!(documents.quit());
        assert_eq!(documents.asking(), None);
    }
}
