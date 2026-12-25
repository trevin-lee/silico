//! The edits of a document's parameters (docs/design/m7.0-parameters.md, section 6.2): each an
//! edit made against a revision, as `set_field` is ([`Session::edit`]): held inside a
//! transaction, one step of its undo stack; committed as its own transaction outside one.
//!
//! [`Session::edit`]: super::Session

use std::sync::Arc;

use super::{
    ParameterPlaced, ParameterRenamed, ParameterSet, Revision, Running, SessionCommand, SessionId,
    Sessions, reclaim,
};
use crate::command::parameter_edit;
use crate::document::json::Node;
use crate::kernel::Clients;

impl<P: Clients + 'static> Sessions<P> {
    /// Adds `parameter`, one as the document writes it (its `note` may be `null`), to
    /// `session`'s document before the parameter `before`, or at the end for none, as an edit
    /// made against `revision`. The order is presentation only: a value may read a parameter
    /// after it. Refused, naming `parameter.name`, for a name no parameter can have or one
    /// already has; naming `before`, for a parameter the document hasn't; and with every error
    /// the reader or the gate finds in the rest, at `parameters.<name>`. Otherwise as
    /// [`set_field`](Self::set_field).
    pub fn add_parameter(
        &self,
        session: &SessionId,
        revision: Revision,
        parameter: Node,
        before: Option<String>,
    ) -> Running<ParameterPlaced> {
        let registry = Arc::downgrade(&self.registry);
        self.queued(
            session,
            SessionCommand::AddParameter,
            move |session, stop, model| {
                let id = session.id;
                let edited = session.edit(
                    stop,
                    revision,
                    |base| {
                        let document = base.checked()?.document();
                        parameter_edit::add(document, parameter, before.as_deref())
                    },
                    model,
                    &|resolved| reclaim(&registry, id, resolved),
                )?;
                Ok(ParameterPlaced {
                    parameter: edited.made.parameter,
                    index: edited.made.index,
                    changed: edited.changed,
                    commit: edited.commit,
                })
            },
        )
    }

    /// Sets `field` (`value` or `note`) of `session`'s parameter `parameter` to `value`, read
    /// as the document reads that field, as an edit made against `revision`: a number or an
    /// expression, exactly as given (decision 6), or a note, `null` removing it. Every place
    /// that reads it takes its new value; the ones that read it directly are listed. Setting a
    /// field to the value it has changes nothing: no new revision, nothing written. Refused,
    /// naming `parameter`, for one the document hasn't; naming `field`, for its name
    /// ([`rename_parameter`](Self::rename_parameter)'s), its kind, or a field it hasn't; and
    /// with every error the gate then finds, a reader's among them, where it is. Otherwise as
    /// [`set_field`](Self::set_field).
    pub fn set_parameter(
        &self,
        session: &SessionId,
        revision: Revision,
        parameter: String,
        field: String,
        value: Node,
    ) -> Running<ParameterSet> {
        let registry = Arc::downgrade(&self.registry);
        self.queued(
            session,
            SessionCommand::SetParameter,
            move |session, stop, model| {
                let id = session.id;
                let edited = session.edit(
                    stop,
                    revision,
                    |base| {
                        let document = base.checked()?.document();
                        parameter_edit::set(document, &parameter, &field, value)
                    },
                    model,
                    &|resolved| reclaim(&registry, id, resolved),
                )?;
                Ok(ParameterSet {
                    parameter,
                    field,
                    before: edited.made.before,
                    after: edited.made.after,
                    readers: edited.made.readers,
                    changed: edited.changed,
                    commit: edited.commit,
                })
            },
        )
    }

    /// Names `session`'s parameter `parameter` `to`, as an edit made against `revision`: every
    /// expression that reads it is rewritten with the new name, that word and no other, in
    /// the same edit (decision 7), each listed. Renaming it to the name it has changes
    /// nothing. Refused, naming `parameter`, for one the document hasn't; naming `to`, for a
    /// name no parameter can have or another has; and by the gate, at the reader, where a
    /// longer name takes an expression past the bytes one may be, none of it renamed.
    /// Otherwise as [`set_field`](Self::set_field).
    pub fn rename_parameter(
        &self,
        session: &SessionId,
        revision: Revision,
        parameter: String,
        to: String,
    ) -> Running<ParameterRenamed> {
        let registry = Arc::downgrade(&self.registry);
        self.queued(
            session,
            SessionCommand::RenameParameter,
            move |session, stop, model| {
                let id = session.id;
                let edited = session.edit(
                    stop,
                    revision,
                    |base| {
                        let document = base.checked()?.document();
                        parameter_edit::rename(document, &parameter, &to)
                    },
                    model,
                    &|resolved| reclaim(&registry, id, resolved),
                )?;
                Ok(ParameterRenamed {
                    parameter,
                    to,
                    rewritten: edited.made,
                    changed: edited.changed,
                    commit: edited.commit,
                })
            },
        )
    }

    /// Removes `session`'s parameter `parameter`, as an edit made against `revision`, giving it
    /// back as the document held it, with its place: `add_parameter` with `before` the
    /// parameter that followed it puts it back. Refused while anything reads it, every reader
    /// named where it reads it; and, naming `parameter`, for one the document hasn't.
    /// Otherwise as [`set_field`](Self::set_field).
    pub fn remove_parameter(
        &self,
        session: &SessionId,
        revision: Revision,
        parameter: String,
    ) -> Running<ParameterPlaced> {
        let registry = Arc::downgrade(&self.registry);
        self.queued(
            session,
            SessionCommand::RemoveParameter,
            move |session, stop, model| {
                let id = session.id;
                let edited = session.edit(
                    stop,
                    revision,
                    |base| parameter_edit::remove(base.checked()?.document(), &parameter),
                    model,
                    &|resolved| reclaim(&registry, id, resolved),
                )?;
                Ok(ParameterPlaced {
                    parameter: edited.made.parameter,
                    index: edited.made.index,
                    changed: edited.changed,
                    commit: edited.commit,
                })
            },
        )
    }
}
