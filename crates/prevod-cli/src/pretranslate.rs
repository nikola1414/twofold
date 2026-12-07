//! `prevod pretranslate`: memory and MT drafts for untranslated segments (architecture 4.7).
//!
//! Only `new` (or empty), unlocked segments are touched. Every result is written through
//! the core command layer as an agent transaction, so it is always `draft`. 100% and 101%
//! memory matches are never sent to MT. The estimate is printed before any request.

use prevod_core::{Origin, Project, Run, State, Write, from_tag_text, to_tag_text};
use prevod_mt::Request;
use prevod_xliff::{Edit, Xliff12};

pub const USAGE: &str = "       prevod pretranslate <file> --provider <ollama:model|openai:model> --out <file> [--endpoint <url>] [--tm <tm>] [--term <glossary>] [--styleguide <notes.md>] [--dry-run]";

pub struct Args<'a> {
    pub file: &'a str,
    pub provider: &'a str,
    pub out: Option<&'a str>,
    pub endpoint: Option<&'a str>,
    pub tm: Option<&'a str>,
    pub term: Option<&'a str>,
    pub style: Option<&'a str>,
    pub dry_run: bool,
}

/// What to do with one segment.
enum Plan {
    /// A 100% or 101% memory match without tags: insert its target.
    Memory(String, prevod_core::RichText),
    Mt(String, Request),
}

pub fn run(a: Args) -> Result<String, String> {
    let provider = prevod_mt::from_spec(a.provider, a.endpoint).map_err(|e| e.0)?;
    let doc = Xliff12::parse(std::fs::read(a.file).map_err(|e| format!("{}: {e}", a.file))?)
        .map_err(|e| format!("{}: {}", a.file, e.0))?;
    let tm = a.tm.map(crate::tm::open_existing).transpose()?;
    let terms = a
        .term
        .map(crate::load_terms)
        .transpose()?
        .unwrap_or_default();
    let style = a
        .style
        .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}")))
        .transpose()?
        .unwrap_or_default();
    let src_lang = doc.src_lang.clone().unwrap_or_default();
    let tgt_lang = doc.tgt_lang.clone().unwrap_or_default();

    let mut plans = Vec::new();
    for (i, s) in doc.segments.iter().enumerate() {
        let empty = s
            .target
            .as_ref()
            .is_none_or(|t| prevod_qa::text(t).trim().is_empty());
        if s.locked || s.state == State::Confirmed || !(s.state == State::New || empty) {
            continue;
        }
        if prevod_qa::text(&s.source).trim().is_empty() {
            continue;
        }
        let near = |j: Option<usize>| {
            j.and_then(|j| doc.segments.get(j))
                .map(|s| prevod_qa::text(&s.source))
        };
        let (prev, next) = (near(i.checked_sub(1)), near(Some(i + 1)));
        let mut matches = Vec::new();
        if let Some(tm) = &tm {
            for c in tm
                .candidates(&s.source, &src_lang, &tgt_lang, prevod_tm::CANDIDATES)
                .map_err(|e| e.0)?
            {
                let src = c.entry.source_runs().map_err(|e| e.0)?;
                let m = prevod_tm::score(
                    &s.source,
                    &src,
                    c.entry.same_context(prev.as_deref(), next.as_deref()),
                );
                if m.score >= prevod_tm::MIN_SCORE {
                    matches.push((m.score, src, c.entry.target_runs().map_err(|e| e.0)?));
                }
            }
        }
        matches.sort_by_key(|m| std::cmp::Reverse(m.0));
        if let Some((score, _, target)) = matches.first()
            && *score >= 100
            && !target.iter().any(|r| matches!(r, Run::Tag { .. }))
            && !s.source.iter().any(|r| matches!(r, Run::Tag { .. }))
        {
            plans.push(Plan::Memory(s.id.clone(), target.clone()));
            continue;
        }
        let hits = terms.lookup(&prevod_qa::text(&s.source), &src_lang, &tgt_lang);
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
                style: style.clone(),
            },
        ));
    }

    // Cost guard: shown before any request.
    let reqs: Vec<Request> = plans
        .iter()
        .filter_map(|p| match p {
            Plan::Mt(_, r) => Some(r.clone()),
            Plan::Memory(..) => None,
        })
        .collect();
    let est = prevod_mt::estimate(&reqs);
    let from_memory = plans.len() - reqs.len();
    eprintln!(
        "estimate: {} segment(s) to {} ({}), about {} characters / {} tokens; {} from memory (100%)",
        est.segments,
        provider.name(),
        if provider.sends_text_out() {
            "sends text out of this machine"
        } else {
            "local only"
        },
        est.chars,
        est.tokens,
        from_memory
    );
    if a.dry_run {
        return Ok("dry run: nothing sent, nothing written".into());
    }
    let out = a
        .out
        .ok_or("--out <file> is required (the source file is never overwritten)")?;

    let mut writes = Vec::new();
    for p in plans {
        let (id, target) = match p {
            Plan::Memory(id, t) => (id, t),
            Plan::Mt(id, r) => {
                let (system, user) = prevod_mt::prompt(&r);
                let reply = provider
                    .translate(&system, &user)
                    .map_err(|e| format!("segment {id}: {}", e.0))?;
                let source = &doc.segments.iter().find(|s| s.id == id).unwrap().source;
                (id, from_tag_text(&reply, source))
            }
        };
        writes.push(Write {
            segment_id: id,
            target,
            state: State::Draft,
        });
    }

    // Through the core layer as an agent transaction: always Draft.
    let mut project = Project::default();
    project.files = vec![prevod_core::File {
        path: a.file.to_string(),
        format: doc.format,
        units: doc
            .segments
            .iter()
            .map(|s| prevod_core::Unit {
                id: s.id.clone(),
                segments: vec![prevod_core::Segment {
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
    let written = writes.len();
    project
        .apply(Origin::Agent, writes)
        .map_err(|e| format!("nothing written: {e:?}"))?;
    let ctx = prevod_qa::Ctx {
        src_lang,
        tgt_lang,
        terms,
    };
    let mut edits = Vec::new();
    let mut blockers = 0;
    for orig in &doc.segments {
        let s = project.segment(&orig.id).unwrap();
        if s.provenance.is_empty() {
            continue;
        }
        blockers += prevod_qa::check(&s.source, &s.target, &ctx)
            .iter()
            .filter(|i| i.severity == prevod_qa::Severity::Blocker)
            .count();
        edits.push(Edit {
            id: s.id.clone(),
            target: s.target.clone(),
            state: s.state,
        });
    }
    let bytes = doc.save(&edits).map_err(|e| e.0)?;
    let dest = std::path::Path::new(out);
    if dest.exists() {
        prevod_pkg::backup(dest).map_err(|e| e.to_string())?;
    }
    std::fs::write(dest, bytes).map_err(|e| format!("{out}: {e}"))?;
    Ok(format!(
        "{out}: {written} draft(s) written ({from_memory} from memory, {} by {}); {blockers} QA blocker(s), run prevod qa",
        written - from_memory,
        provider.name()
    ))
}
