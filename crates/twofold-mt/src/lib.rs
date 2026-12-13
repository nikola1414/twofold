//! Machine translation providers (architecture 4.7): Ollama (local) and any
//! OpenAI-compatible endpoint, prompt building and the cost estimate.
//!
//! No API keys live in code or files: see [`key`] (environment override, else OS keychain).

use serde_json::{Value, json};

pub mod job;
pub mod key;

#[derive(Debug)]
pub struct Error(pub String);

impl<E: std::fmt::Display> From<E> for Error {
    fn from(e: E) -> Self {
        Error(e.to_string())
    }
}

/// What the model is asked to translate, with its context.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub src_lang: String,
    pub tgt_lang: String,
    /// Source text with inline tags as `{id}`, `{/id}`, `{id/}`.
    pub source: String,
    /// Memory matches: (source, target, score), best first.
    pub tm: Vec<(String, String, u8)>,
    /// Glossary: (source term, allowed target terms, forbidden target terms).
    pub terms: Vec<(String, Vec<String>, Vec<String>)>,
    pub prev: Option<String>,
    pub next: Option<String>,
    /// The translator's style notes.
    pub style: String,
}

/// System and user message for one request.
pub fn prompt(r: &Request) -> (String, String) {
    let system = format!(
        "You are a professional translator from {} to {}. Reply with the translation of \
         the SOURCE text only: no quotes, no notes. Keep every inline tag such as {{1}}, \
         {{/1}} or {{2/}} exactly as written, each once, moved to where it belongs in the \
         translation.",
        r.src_lang, r.tgt_lang
    );
    let mut user = String::new();
    if !r.style.trim().is_empty() {
        user += &format!("Style notes:\n{}\n\n", r.style.trim());
    }
    if !r.terms.is_empty() {
        user += "Glossary (use these terms):\n";
        for (s, allowed, forbidden) in &r.terms {
            user += &format!("- {s} -> {}", allowed.join(" / "));
            if !forbidden.is_empty() {
                user += &format!(" (never: {})", forbidden.join(", "));
            }
            user += "\n";
        }
        user += "\n";
    }
    if !r.tm.is_empty() {
        user += "Similar translations from the memory:\n";
        for (s, t, score) in &r.tm {
            user += &format!("- [{score}%] {s} => {t}\n");
        }
        user += "\n";
    }
    if let Some(p) = &r.prev {
        user += &format!("Previous segment: {p}\n");
    }
    if let Some(n) = &r.next {
        user += &format!("Next segment: {n}\n");
    }
    user += &format!("SOURCE: {}", r.source);
    (system, user)
}

/// Characters and an approximate token count for a batch, before anything is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Estimate {
    pub segments: usize,
    /// Characters sent (prompts) plus characters expected back (about the source length).
    pub chars: usize,
    /// About four characters per token, the usual rule of thumb for Latin scripts.
    pub tokens: usize,
}

pub fn estimate(reqs: &[Request]) -> Estimate {
    let chars: usize = reqs
        .iter()
        .map(|r| {
            let (s, u) = prompt(r);
            s.chars().count() + u.chars().count() + r.source.chars().count()
        })
        .sum();
    Estimate {
        segments: reqs.len(),
        chars,
        tokens: chars.div_ceil(4),
    }
}

pub trait Provider {
    /// For messages and provenance, e.g. `ollama:qwen2.5`.
    fn name(&self) -> String;
    /// Whether text leaves this machine (shown to the user).
    fn sends_text_out(&self) -> bool;
    fn translate(&self, system: &str, user: &str) -> Result<String, Error>;
    /// One segment; chat models get [`prompt`], other APIs override this.
    fn translate_request(&self, r: &Request) -> Result<String, Error> {
        let (system, user) = prompt(r);
        self.translate(&system, &user)
    }
    /// What a batch costs this provider; chat models are billed for the whole prompt.
    fn estimate(&self, reqs: &[Request]) -> Estimate {
        estimate(reqs)
    }
}

fn post(url: &str, key: Option<&str>, body: &Value) -> Result<Value, Error> {
    let mut req = ureq::post(url).header("Content-Type", "application/json");
    if let Some(k) = key {
        req = req.header("Authorization", &format!("Bearer {k}"));
    }
    let mut resp = req
        .send(body.to_string())
        .map_err(|e| Error(format!("{url}: {e}")))?;
    let text = resp.body_mut().read_to_string()?;
    serde_json::from_str(&text).map_err(|e| Error(format!("{url}: bad JSON reply: {e}")))
}

fn clean(s: &str) -> String {
    s.trim().to_string()
}

pub struct Ollama {
    pub base: String,
    pub model: String,
}

impl Provider for Ollama {
    fn name(&self) -> String {
        format!("ollama:{}", self.model)
    }
    fn sends_text_out(&self) -> bool {
        // ponytail: a remote OLLAMA_HOST also counts as local here; check the host if users point it elsewhere.
        false
    }
    fn translate(&self, system: &str, user: &str) -> Result<String, Error> {
        let body = json!({
            "model": self.model,
            "stream": false,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
        });
        let v = post(
            &format!("{}/api/chat", self.base.trim_end_matches('/')),
            None,
            &body,
        )?;
        v["message"]["content"]
            .as_str()
            .map(clean)
            .ok_or_else(|| Error(format!("ollama: no message in reply: {v}")))
    }
}

pub struct OpenAi {
    pub base: String,
    pub model: String,
    pub key: Option<String>,
}

impl Provider for OpenAi {
    fn name(&self) -> String {
        format!("openai:{}", self.model)
    }
    fn sends_text_out(&self) -> bool {
        true
    }
    fn translate(&self, system: &str, user: &str) -> Result<String, Error> {
        let body = json!({
            "model": self.model,
            "temperature": 0,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
        });
        let url = format!("{}/chat/completions", self.base.trim_end_matches('/'));
        let v = post(&url, self.key.as_deref(), &body)?;
        v["choices"][0]["message"]["content"]
            .as_str()
            .map(clean)
            .ok_or_else(|| Error(format!("{url}: no choices in reply")))
    }
}

/// DeepL API (architecture 4.7). Takes the source only: tags travel as XML
/// (`tag_handling=xml`), memory matches and style notes are not sent.
// ponytail: glossary terms are not sent (DeepL glossaries are server-side objects); QA still checks them.
pub struct DeepL {
    pub base: String,
    pub pro: bool,
    pub key: Option<String>,
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// `{1}a{/1}{2/}` -> `<t i="1">a</t><s i="2"/>`, text escaped.
pub fn tags_to_xml(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        let tag = rest[i..].find('}').map(|j| &rest[i + 1..i + j]);
        match tag.filter(|t| !t.is_empty() && !t.contains(char::is_whitespace)) {
            Some(t) => {
                out += &xml_escape(&rest[..i]);
                out += &if t.starts_with('/') {
                    "</t>".to_string()
                } else if let Some(id) = t.strip_suffix('/') {
                    format!("<s i=\"{}\"/>", xml_escape(id))
                } else {
                    format!("<t i=\"{}\">", xml_escape(t))
                };
                rest = &rest[i + t.len() + 2..];
            }
            None => {
                out += &xml_escape(&rest[..=i]);
                rest = &rest[i + 1..];
            }
        }
    }
    out + &xml_escape(rest)
}

/// The reverse of [`tags_to_xml`]: DeepL's XML reply back to `{id}` tag text.
pub fn xml_to_tags(xml: &str) -> Result<String, Error> {
    let bad = || Error(format!("deepl: bad tags in reply: {xml}"));
    let id_of = |t: &str| {
        let v = t.split_once("i=\"")?.1.split_once('"')?.0;
        Some(xml_unescape(v))
    };
    let (mut out, mut open, mut rest) = (String::new(), Vec::new(), xml);
    while let Some(i) = rest.find('<') {
        out += &xml_unescape(&rest[..i]);
        let j = rest[i..].find('>').ok_or_else(bad)?;
        let t = &rest[i + 1..i + j];
        if t.starts_with('/') {
            out += &format!("{{/{}}}", open.pop().ok_or_else(bad)?);
        } else if t.ends_with('/') {
            out += &format!("{{{}/}}", id_of(t).ok_or_else(bad)?);
        } else {
            let id = id_of(t).ok_or_else(bad)?;
            out += &format!("{{{id}}}");
            open.push(id);
        }
        rest = &rest[i + j + 1..];
    }
    Ok(out + &xml_unescape(rest))
}

/// DeepL language codes: source is the primary language; target keeps the region
/// only where DeepL has variants (EN-GB/EN-US, PT-PT/PT-BR).
fn deepl_lang(lang: &str, target: bool) -> String {
    let l = lang.replace('_', "-").to_ascii_uppercase();
    let primary = l.split('-').next().unwrap_or(&l).to_string();
    if target && matches!(primary.as_str(), "EN" | "PT") && l.contains('-') {
        l
    } else {
        primary
    }
}

impl Provider for DeepL {
    fn name(&self) -> String {
        format!("deepl:{}", if self.pro { "pro" } else { "free" })
    }
    fn sends_text_out(&self) -> bool {
        true
    }
    fn translate(&self, _: &str, _: &str) -> Result<String, Error> {
        Err(Error("deepl translates requests, not prompts".into()))
    }
    fn translate_request(&self, r: &Request) -> Result<String, Error> {
        let key = self.key.as_deref().ok_or_else(|| {
            Error(format!(
                "deepl: no API key; set {} or store one in the keychain",
                key::ENV
            ))
        })?;
        let url = format!("{}/v2/translate", self.base.trim_end_matches('/'));
        let body = json!({
            "text": [tags_to_xml(&r.source)],
            "source_lang": deepl_lang(&r.src_lang, false),
            "target_lang": deepl_lang(&r.tgt_lang, true),
            "tag_handling": "xml",
        });
        let mut resp = ureq::post(&url)
            .config()
            .http_status_as_error(false)
            .build()
            .header("Content-Type", "application/json")
            .header("Authorization", &format!("DeepL-Auth-Key {key}"))
            .send(body.to_string())
            .map_err(|e| Error(format!("{url}: {e}")))?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string()?;
        match status {
            200 => {}
            401 | 403 => {
                return Err(Error(format!(
                    "deepl: the API key was refused ({status}); check {} or the keychain, and free vs pro",
                    key::ENV
                )));
            }
            456 => return Err(Error("deepl: character quota exceeded (456)".into())),
            _ => return Err(Error(format!("deepl: HTTP {status}: {text}"))),
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| Error(format!("{url}: bad JSON reply: {e}")))?;
        let t = v["translations"][0]["text"]
            .as_str()
            .ok_or_else(|| Error(format!("{url}: no translations in reply")))?;
        xml_to_tags(t.trim())
    }
    /// Billed per source character; nothing else is sent.
    fn estimate(&self, reqs: &[Request]) -> Estimate {
        let chars = reqs
            .iter()
            .map(|r| tags_to_xml(&r.source).chars().count())
            .sum();
        Estimate {
            segments: reqs.len(),
            chars,
            tokens: 0,
        }
    }
}

/// `ollama:<model>` (endpoint default `OLLAMA_HOST` or http://localhost:11434) or
/// `openai:<model>` (endpoint default https://api.openai.com/v1, key from `TWOFOLD_API_KEY`).
/// `deepl:free|pro` (endpoint default api-free.deepl.com or api.deepl.com, same key lookup).
/// `endpoint` overrides the default, e.g. for OpenRouter, vLLM or a test server.
pub fn from_spec(spec: &str, endpoint: Option<&str>) -> Result<Box<dyn Provider>, Error> {
    from_spec_with(spec, endpoint, &key::OsKeyStore)
}

/// As [`from_spec`], with the key store given (tests use an in-memory one).
pub fn from_spec_with(
    spec: &str,
    endpoint: Option<&str>,
    keys: &dyn key::KeyStore,
) -> Result<Box<dyn Provider>, Error> {
    let (kind, model) = spec
        .split_once(':')
        .filter(|(_, m)| !m.is_empty())
        .ok_or_else(|| {
            Error(format!(
                "provider {spec:?}: use ollama:<model>, openai:<model> or deepl:<free|pro>"
            ))
        })?;
    let model = model.to_string();
    match kind {
        "ollama" => Ok(Box::new(Ollama {
            base: endpoint
                .map(String::from)
                .or_else(|| std::env::var("OLLAMA_HOST").ok())
                .unwrap_or_else(|| "http://localhost:11434".into()),
            model,
        })),
        "openai" => Ok(Box::new(OpenAi {
            base: endpoint.unwrap_or("https://api.openai.com/v1").into(),
            model,
            key: key::resolve(keys)?,
        })),
        "deepl" if matches!(model.as_str(), "free" | "pro") => Ok(Box::new(DeepL {
            pro: model == "pro",
            base: endpoint
                .unwrap_or(if model == "pro" {
                    "https://api.deepl.com"
                } else {
                    "https://api-free.deepl.com"
                })
                .into(),
            key: key::resolve(keys)?,
        })),
        "deepl" => Err(Error(format!(
            "provider {spec:?}: use deepl:free or deepl:pro"
        ))),
        _ => Err(Error(format!(
            "unknown provider {kind:?}: use ollama, openai or deepl"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// One-request HTTP server: returns `reply` and hands back (request line + headers, body).
    fn mock(reply: Value) -> (String, std::thread::JoinHandle<(String, String)>) {
        mock_status("200 OK", reply)
    }

    fn mock_status(
        status: &'static str,
        reply: Value,
    ) -> (String, std::thread::JoinHandle<(String, String)>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut line, mut path, mut len) = (String::new(), String::new(), 0);
            r.read_line(&mut path).unwrap();
            loop {
                line.clear();
                r.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                path.push_str(&line);
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let out = reply.to_string();
            write!(
                &s,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                out.len()
            )
            .unwrap();
            (path, String::from_utf8(body).unwrap())
        });
        (addr, h)
    }

    #[test]
    fn ollama_chat() {
        let (addr, h) = mock(json!({"message": {"content": " Hallo {1}Welt{/1}. "}}));
        let p = from_spec("ollama:qwen", Some(&addr)).unwrap();
        assert_eq!(p.translate("sys", "user").unwrap(), "Hallo {1}Welt{/1}.");
        let (path, body) = h.join().unwrap();
        assert!(path.starts_with("POST /api/chat "));
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["model"], "qwen");
        assert_eq!(v["stream"], false);
        assert!(!p.sends_text_out());
    }

    #[test]
    fn openai_compatible() {
        let (addr, h) = mock(json!({"choices": [{"message": {"content": "Bonjour."}}]}));
        let p = from_spec("openai:gpt-x", Some(&format!("{addr}/v1"))).unwrap();
        assert_eq!(p.translate("s", "u").unwrap(), "Bonjour.");
        let (path, body) = h.join().unwrap();
        assert!(path.starts_with("POST /v1/chat/completions "));
        assert!(body.contains("\"model\":\"gpt-x\""));
        assert!(p.sends_text_out());
    }

    #[test]
    fn key_comes_from_the_store_and_is_sent_as_bearer() {
        // Env override is covered by resolve(); keep the variable out of this test.
        // SAFETY: tests in this module do not read TWOFOLD_API_KEY concurrently.
        unsafe { std::env::remove_var(key::ENV) };
        let store = key::MemoryStore(Default::default());
        assert_eq!(key::resolve(&store).unwrap(), None);
        key::KeyStore::set(&store, "sk-test-123").unwrap();
        assert_eq!(
            key::resolve(&store).unwrap().as_deref(),
            Some("sk-test-123")
        );

        let (addr, h) = mock(json!({"choices": [{"message": {"content": "ok"}}]}));
        let p = from_spec_with("openai:m", Some(&addr), &store).unwrap();
        p.translate("s", "u").unwrap();
        let (head, _) = h.join().unwrap();
        assert!(
            head.to_lowercase()
                .contains("authorization: bearer sk-test-123"),
            "{head}"
        );
        assert!(!p.name().contains("sk-"));
    }

    #[test]
    fn specs_and_estimate() {
        assert!(from_spec("ollama:", None).is_err());
        assert!(from_spec("deepl:x", None).is_err());
        assert!(from_spec("nope:x", None).is_err());
        let r = Request {
            src_lang: "en".into(),
            tgt_lang: "de".into(),
            source: "Open {1}the file{/1}.".into(),
            terms: vec![("file".into(), vec!["Datei".into()], vec!["File".into()])],
            ..Request::default()
        };
        let (_, user) = prompt(&r);
        assert!(user.ends_with("SOURCE: Open {1}the file{/1}."));
        assert!(user.contains("file -> Datei (never: File)"));
        let e = estimate(&[r.clone(), r]);
        assert_eq!(e.segments, 2);
        assert_eq!(e.tokens, e.chars.div_ceil(4));
        assert!(e.chars > 100);
    }

    fn deepl(addr: &str, key: Option<&str>) -> DeepL {
        DeepL {
            base: addr.into(),
            pro: false,
            key: key.map(String::from),
        }
    }

    #[test]
    fn deepl_sends_tags_as_xml_and_restores_them() {
        assert_eq!(
            tags_to_xml("A & {1}b{/1}{2/} <c>"),
            "A &amp; <t i=\"1\">b</t><s i=\"2\"/> &lt;c&gt;"
        );
        let (addr, h) = mock(json!({"translations": [{"text":
            "<s i=\"2\"/> X &amp; <t i=\"1\">y</t> &lt;z&gt;"}]}));
        let r = Request {
            src_lang: "en-US".into(),
            tgt_lang: "pt-BR".into(),
            source: "A & {1}b{/1}{2/} <c>".into(),
            style: "never sent".into(),
            ..Request::default()
        };
        let p = deepl(&addr, Some("k-1:fx"));
        assert_eq!(p.translate_request(&r).unwrap(), "{2/} X & {1}y{/1} <z>");
        let (head, body) = h.join().unwrap();
        assert!(head.starts_with("POST /v2/translate "));
        assert!(
            head.to_lowercase()
                .contains("authorization: deepl-auth-key k-1:fx")
        );
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["tag_handling"], "xml");
        assert_eq!(
            (v["source_lang"].as_str(), v["target_lang"].as_str()),
            (Some("EN"), Some("PT-BR"))
        );
        assert!(!body.contains("never sent"));
        // Billed per source character only.
        let e = p.estimate(std::slice::from_ref(&r));
        assert_eq!(
            (e.segments, e.chars),
            (1, tags_to_xml(&r.source).chars().count())
        );
        assert!(e.chars < estimate(&[r]).chars);
        assert!(p.sends_text_out());
        assert_eq!(p.name(), "deepl:free");
    }

    #[test]
    fn deepl_key_errors_are_clear() {
        let r = Request {
            source: "Hi".into(),
            ..Request::default()
        };
        let e = deepl("http://127.0.0.1:9", None)
            .translate_request(&r)
            .unwrap_err();
        assert!(
            e.0.contains("no API key") && e.0.contains(key::ENV),
            "{}",
            e.0
        );
        let (addr, h) = mock_status("403 Forbidden", json!({"message": "Wrong key"}));
        let e = deepl(&addr, Some("bad")).translate_request(&r).unwrap_err();
        h.join().unwrap();
        assert!(e.0.contains("API key was refused (403)"), "{}", e.0);
        assert!(!e.0.contains("bad"), "the key is never echoed");
    }

    #[test]
    fn deepl_job_writes_drafts_after_the_estimate() {
        let doc = twofold_xliff::Xliff12::parse(
            br#"<?xml version="1.0"?><xliff version="1.2"><file source-language="en" target-language="de"><body>
<trans-unit id="1"><source>Open <g id="1">this</g>.</source></trans-unit></body></file></xliff>"#
                .to_vec(),
        )
        .unwrap();
        let (addr, h) = mock(json!({"translations": [{"text": "<t i=\"1\">Das</t> öffnen."}]}));
        let p = deepl(&addr, Some("k"));
        let mut seen = None;
        let out = job::pretranslate(&doc, &job::Context::default(), &p, false, |e, _| {
            seen = Some(*e)
        })
        .unwrap();
        h.join().unwrap();
        assert_eq!(seen.unwrap().segments, 1);
        assert_eq!(out.written, ["1"]);
        let back = twofold_xliff::Xliff12::parse(out.output.unwrap()).unwrap();
        let s = &back.segments[0];
        assert_eq!(s.state, twofold_core::State::Draft);
        assert_eq!(
            twofold_core::to_tag_text(s.target.as_ref().unwrap()),
            "{1}Das{/1} öffnen."
        );
    }
}
