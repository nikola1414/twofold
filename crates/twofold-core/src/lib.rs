//! twofold-core: data model, command layer, transactions, undo log.
//!
//! Rule enforced here: agent-origin writes only ever produce `State::Draft`,
//! and agents cannot touch locked or confirmed segments. Only a human command
//! sets `State::Confirmed`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Xliff12,
    Xliff2,
    SdlXliff,
    MqXliff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TagKind {
    Open,
    Close,
    Standalone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    Text(String),
    /// Opaque inline tag; `original_xml` is written back untouched.
    Tag {
        id: String,
        kind: TagKind,
        original_xml: Vec<u8>,
    },
}

pub type RichText = Vec<Run>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    New,
    Draft,
    Translated,
    Confirmed,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Human,
    Agent,
}

pub type TxId = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub origin: Origin,
    pub tx: TxId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub id: String,
    pub source: RichText,
    pub target: RichText,
    pub state: State,
    pub provenance: Vec<Provenance>,
    pub locked: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitContext {
    pub prev_id: Option<String>,
    pub next_id: Option<String>,
    pub structure_info: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub id: String,
    pub segments: Vec<Segment>,
    pub notes: Vec<String>,
    pub context: UnitContext,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub format: Format,
    pub units: Vec<Unit>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub src_lang: String,
    pub tgt_lang: String,
    pub files: Vec<File>,
    pub tms: Vec<String>,
    pub termbases: Vec<String>,
    /// Applied transactions, oldest first.
    pub undo_log: Vec<TxRecord>,
    next_tx: TxId,
}

/// One write inside a transaction. `state` is ignored for agents (always Draft).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub segment_id: String,
    pub target: RichText,
    pub state: State,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxRecord {
    pub id: TxId,
    pub origin: Origin,
    /// (before, after) for each changed segment.
    pub changes: Vec<(Segment, Segment)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NoSuchSegment(String),
    Locked(String),
    /// Agents cannot overwrite a confirmed segment.
    Confirmed(String),
    NoSuchTx(TxId),
    /// A segment changed after this transaction; undo would clobber it.
    Conflict(String),
}

impl Project {
    // ponytail: linear scan per lookup; add an id index if large projects get slow.
    pub fn segment(&self, id: &str) -> Option<&Segment> {
        self.files
            .iter()
            .flat_map(|f| &f.units)
            .flat_map(|u| &u.segments)
            .find(|s| s.id == id)
    }

    fn segment_mut(&mut self, id: &str) -> Result<&mut Segment, Error> {
        self.files
            .iter_mut()
            .flat_map(|f| f.units.iter_mut())
            .flat_map(|u| u.segments.iter_mut())
            .find(|s| s.id == id)
            .ok_or_else(|| Error::NoSuchSegment(id.to_string()))
    }

    /// Apply all writes as one transaction: on any error nothing changes.
    pub fn apply(&mut self, origin: Origin, writes: Vec<Write>) -> Result<TxId, Error> {
        let tx = self.next_tx;
        let mut changes: Vec<(Segment, Segment)> = Vec::new();
        for w in writes {
            let checked = self.segment_mut(&w.segment_id).and_then(|seg| {
                if seg.locked {
                    Err(Error::Locked(w.segment_id.clone()))
                } else if origin == Origin::Agent && seg.state == State::Confirmed {
                    Err(Error::Confirmed(w.segment_id.clone()))
                } else {
                    Ok(seg)
                }
            });
            let seg = match checked {
                Ok(seg) => seg,
                Err(e) => {
                    for (before, _) in changes.into_iter().rev() {
                        let id = before.id.clone();
                        *self.segment_mut(&id).expect("segment existed") = before;
                    }
                    return Err(e);
                }
            };
            let before = seg.clone();
            seg.target = w.target;
            seg.state = match origin {
                Origin::Agent => State::Draft,
                Origin::Human => w.state,
            };
            seg.provenance.push(Provenance { origin, tx });
            changes.push((before, seg.clone()));
        }
        self.next_tx += 1;
        self.undo_log.push(TxRecord {
            id: tx,
            origin,
            changes,
        });
        Ok(tx)
    }

    /// Human-only: mark a segment confirmed, keeping its target.
    pub fn confirm(&mut self, segment_id: &str) -> Result<TxId, Error> {
        let target = self.segment_mut(segment_id)?.target.clone();
        self.apply(
            Origin::Human,
            vec![Write {
                segment_id: segment_id.to_string(),
                target,
                state: State::Confirmed,
            }],
        )
    }

    /// Roll back a transaction. Refused if any of its segments changed since.
    pub fn undo(&mut self, tx: TxId) -> Result<(), Error> {
        let pos = self
            .undo_log
            .iter()
            .position(|r| r.id == tx)
            .ok_or(Error::NoSuchTx(tx))?;
        for (_, after) in &self.undo_log[pos].changes {
            if self.segment(&after.id) != Some(after) {
                return Err(Error::Conflict(after.id.clone()));
            }
        }
        let rec = self.undo_log.remove(pos);
        for (before, _) in rec.changes.into_iter().rev() {
            let id = before.id.clone();
            *self.segment_mut(&id)? = before;
        }
        Ok(())
    }
}

// Inline tags as text for agents and MT: `{id}` open, `{/id}` close, `{id/}` standalone.

fn tag_label(kind: TagKind, id: &str) -> String {
    match kind {
        TagKind::Open => format!("{{{id}}}"),
        TagKind::Close => format!("{{/{id}}}"),
        TagKind::Standalone => format!("{{{id}/}}"),
    }
}

/// Runs as agent/MT text: tags become `{id}`, `{/id}`, `{id/}`.
pub fn to_tag_text(rt: &RichText) -> String {
    rt.iter()
        .map(|r| match r {
            Run::Text(t) => t.clone(),
            Run::Tag { id, kind, .. } => tag_label(*kind, id),
        })
        .collect()
}

/// Agent text back to runs. A `{...}` that names one of the source's tags becomes that tag
/// (its original XML is reused); any other brace text stays literal.
pub fn from_tag_text(text: &str, source: &RichText) -> RichText {
    let tags: Vec<(String, &Run)> = source
        .iter()
        .filter_map(|r| match r {
            Run::Tag { id, kind, .. } => Some((tag_label(*kind, id), r)),
            Run::Text(_) => None,
        })
        .collect();
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some((label, run)) = tags.iter().find(|(l, _)| rest.starts_with(l.as_str())) {
            if !buf.is_empty() {
                out.push(Run::Text(std::mem::take(&mut buf)));
            }
            out.push((*run).clone());
            rest = &rest[label.len()..];
        } else {
            let c = rest.chars().next().unwrap();
            buf.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !buf.is_empty() {
        out.push(Run::Text(buf));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(id: &str, locked: bool) -> Segment {
        Segment {
            id: id.into(),
            source: vec![Run::Text("Hello".into())],
            target: vec![],
            state: State::New,
            provenance: vec![],
            locked,
        }
    }

    fn project() -> Project {
        Project {
            files: vec![File {
                path: "a.xlf".into(),
                format: Format::Xliff12,
                units: vec![Unit {
                    id: "u1".into(),
                    segments: vec![seg("s1", false), seg("s2", false), seg("s3", true)],
                    notes: vec![],
                    context: UnitContext::default(),
                }],
            }],
            ..Default::default()
        }
    }

    fn w(id: &str, text: &str, state: State) -> Write {
        Write {
            segment_id: id.into(),
            target: vec![Run::Text(text.into())],
            state,
        }
    }

    #[test]
    fn agent_cannot_confirm() {
        let mut p = project();
        p.apply(Origin::Agent, vec![w("s1", "Zdravo", State::Confirmed)])
            .unwrap();
        let s = p.segment("s1").unwrap();
        assert_eq!(s.state, State::Draft);
        assert_eq!(s.provenance[0].origin, Origin::Agent);
    }

    #[test]
    fn human_confirms_and_agent_cannot_overwrite() {
        let mut p = project();
        p.apply(Origin::Agent, vec![w("s1", "Zdravo", State::Draft)])
            .unwrap();
        p.confirm("s1").unwrap();
        assert_eq!(p.segment("s1").unwrap().state, State::Confirmed);
        let err = p.apply(Origin::Agent, vec![w("s1", "X", State::Draft)]);
        assert_eq!(err, Err(Error::Confirmed("s1".into())));
    }

    #[test]
    fn failed_tx_is_atomic() {
        let mut p = project();
        let before = p.clone();
        let err = p.apply(
            Origin::Human,
            vec![
                w("s1", "a", State::Translated),
                w("s3", "b", State::Translated),
            ],
        );
        assert_eq!(err, Err(Error::Locked("s3".into())));
        assert_eq!(p, before);
    }

    #[test]
    fn undo_transaction() {
        let mut p = project();
        let before = p.files.clone();
        let tx = p
            .apply(
                Origin::Agent,
                vec![w("s1", "a", State::Draft), w("s2", "b", State::Draft)],
            )
            .unwrap();
        p.undo(tx).unwrap();
        assert_eq!(p.files, before);
        assert_eq!(p.undo(tx), Err(Error::NoSuchTx(tx)));
    }

    #[test]
    fn undo_refuses_when_segment_changed_later() {
        let mut p = project();
        let tx = p
            .apply(Origin::Agent, vec![w("s1", "a", State::Draft)])
            .unwrap();
        p.apply(Origin::Human, vec![w("s1", "b", State::Translated)])
            .unwrap();
        assert_eq!(p.undo(tx), Err(Error::Conflict("s1".into())));
    }
}
