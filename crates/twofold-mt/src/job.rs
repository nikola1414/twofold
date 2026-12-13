//! Pretranslate one bilingual document (architecture 4.7).
//!
//! Only `new` (or empty), unlocked segments are touched. Every result goes through the
//! core command layer as an agent transaction, so it is always `draft`. 100% and 101%
//! memory matches are never sent to MT. `on_estimate` runs before any request.

use twofold_core::{Origin, Project, RichText, Run, State, Write, from_tag_text, to_tag_text};
use twofold_xliff::{Edit, Xliff12};

use crate::{Error, Estimate, Provider, Request};

/// Memory, glossary and style notes for a job.
#[derive(Default)]
pub struct Context<'a> {
    pub tm: Option<&'a twofold_tm::Tm>,
    pub terms: twofold_term::Termbase,
    pub style: String,
    /// Called after each segment is planned for writing: (done, total).
    pub progress: Option<&'a dyn Fn(usize, usize)>,
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub estimate: Estimate,
    pub from_memory: usize,
    /// Ids of the segments written (all as draft).
    pub written: Vec<String>,
    /// Ids of segments left untranslated because the reply broke the inline tags.
    pub skipped: Vec<String>,
    /// QA blockers in the written segments.
    pub blockers: usize,
    /// The new file bytes; `None` for a dry run.
    pub output: Option<Vec<u8>>,
}

/// What to do with one segment.
enum Plan {
    /// A 100% or 101% memory match without tags: insert its target.
    Memory(String, RichText),
    Mt(String, Request),
}

fn has_tags(rt: &RichText) -> bool {
    rt.iter().any(|r| matches!(r, Run::Tag { .. }))
}

pub fn pretranslate(
    doc: &Xliff12,
    cx: &Context,
    provider: &dyn Provider,
    dry_run: bool,
    on_estimate: impl FnOnce(&Estimate, usize),
) -> Result<Outcome, Error> {
    let src_lang = doc.src_lang.clone().unwrap_or_default();
    let tgt_lang = doc.tgt_lang.clone().unwrap_or_default();

    let mut plans = Vec::new();
    for (i, s) in doc.segments.iter().enumerate() {
        let empty = s
            .target
            .as_ref()
            .is_none_or(|t| twofold_qa::text(t).trim().is_empty());
        if s.locked || s.state == State::Confirmed || !(s.state == State::New || empty) {
            continue;
        }
        if twofold_qa::text(&s.source).trim().is_empty() {
            continue;
        }
        let near = |j: Option<usize>| {
            j.and_then(|j| doc.segments.get(j))
                .map(|s| twofold_qa::text(&s.source))
        };
        let (prev, next) = (near(i.checked_sub(1)), near(Some(i + 1)));
        let mut matches = Vec::new();
        if let Some(tm) = cx.tm {
            for c in tm
                .candidates(&s.source, &src_lang, &tgt_lang, twofold_tm::CANDIDATES)
                .map_err(|e| Error(e.0))?
            {
                let src = c.entry.source_runs().map_err(|e| Error(e.0))?;
                let ctx = c.entry.same_context(prev.as_deref(), next.as_deref());
                let m = twofold_tm::score(&s.source, &src, ctx);
                if m.score >= twofold_tm::MIN_SCORE {
                    matches.push((m.score, src, c.entry.target_runs().map_err(|e| Error(e.0))?));
                }
            }
        }
        matches.sort_by_key(|m| std::cmp::Reverse(m.0));
        if let Some((score, _, target)) = matches.first()
            && *score >= 100
            && !has_tags(target)
            && !has_tags(&s.source)
        {
            plans.push(Plan::Memory(s.id.clone(), target.clone()));
            continue;
        }
        let hits = cx
            .terms
            .lookup(&twofold_qa::text(&s.source), &src_lang, &tgt_lang);
        plans.push(Plan::Mt(
            s.id.clone(),
            Request {
                src_lang: src_lang.clone(),
                tgt_lang: tgt_lang.clone(),
                source: to_tag_text(&s.source),
                tm: matches
                    .iter()
                    .take(3)
                    .map(|(sc, s, t)| (to_tag_text(s), to_tag_text(t), *sc))
                    .collect(),
                terms: hits
                    .iter()
                    .map(|h| {
                        let (bad, ok): (Vec<_>, Vec<_>) =
                            h.targets.iter().partition(|t| t.forbidden);
                        (
                            h.source.clone(),
                            ok.iter().map(|t| t.text.clone()).collect(),
                            bad.iter().map(|t| t.text.clone()).collect(),
                        )
                    })
                    .collect(),
                prev,
                next,
                style: cx.style.clone(),
            },
        ));
    }

    // Cost guard: reported before any request.
    let reqs: Vec<Request> = plans
        .iter()
        .filter_map(|p| match p {
            Plan::Mt(_, r) => Some(r.clone()),
            Plan::Memory(..) => None,
        })
        .collect();
    let estimate = provider.estimate(&reqs);
    let from_memory = plans.len() - reqs.len();
    on_estimate(&estimate, from_memory);
    if dry_run {
        return Ok(Outcome {
            estimate,
            from_memory,
            ..Outcome::default()
        });
    }

    let mut writes = Vec::new();
    let mut skipped = Vec::new();
    let total = plans.len();
    for (done, p) in plans.into_iter().enumerate() {
        if let Some(f) = cx.progress {
            f(done, total);
        }
        let (id, target) = match p {
            Plan::Memory(id, t) => (id, t),
            Plan::Mt(id, r) => {
                let reply = provider
                    .translate_request(&r)
                    .map_err(|e| Error(format!("segment {id}: {}", e.0)))?;
                let source = &doc
                    .segments
                    .iter()
                    .find(|s| s.id == id)
                    .expect("planned segment")
                    .source;
                let target = from_tag_text(&reply, source);
                if !twofold_xliff::well_formed(&target) {
                    skipped.push(id);
                    continue;
                }
                (id, target)
            }
        };
        writes.push(Write {
            segment_id: id,
            target,
            state: State::Draft,
        });
    }

    if let Some(f) = cx.progress {
        f(total, total);
    }

    // Through the core layer as an agent transaction: always Draft.
    let mut project = Project::default();
    project.files = vec![twofold_core::File {
        path: String::new(),
        format: doc.format,
        units: doc
            .segments
            .iter()
            .map(|s| twofold_core::Unit {
                id: s.id.clone(),
                segments: vec![twofold_core::Segment {
                    id: s.id.clone(),
                    source: s.source.clone(),
                    target: s.target.clone().unwrap_or_default(),
                    state: s.state,
                    provenance: vec![],
                    locked: s.locked,
                }],
                notes: vec![],
                context: Default::default(),
            })
            .collect(),
    }];
    project
        .apply(Origin::Agent, writes)
        .map_err(|e| Error(format!("nothing written: {e:?}")))?;
    let qa = twofold_qa::Ctx {
        src_lang,
        tgt_lang,
        terms: cx.terms.clone(),
    };
    let (mut edits, mut written, mut blockers) = (Vec::new(), Vec::new(), 0);
    for orig in &doc.segments {
        let s = project.segment(&orig.id).expect("same segments");
        if s.provenance.is_empty() {
            continue;
        }
        blockers += twofold_qa::check(&s.source, &s.target, &qa)
            .iter()
            .filter(|i| i.severity == twofold_qa::Severity::Blocker)
            .count();
        written.push(s.id.clone());
        edits.push(Edit {
            id: s.id.clone(),
            target: s.target.clone(),
            state: s.state,
        });
    }
    let output = doc.save(&edits).map_err(|e| Error(e.0))?;
    Ok(Outcome {
        estimate,
        from_memory,
        written,
        blockers,
        skipped,
        output: Some(output),
    })
}
