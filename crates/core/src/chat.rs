//! Conversations with Claude: what is kept of them, and what Claude Code says while it answers.
use crate::date::{Date, DAY};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Message {
    pub mine: bool,
    pub text: String,
    /// What went wrong instead of an answer.
    pub failed: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub id: u64,
    pub title: String,
    /// The conversation on the side of Claude Code, once it has one.
    pub session: String,
    /// Local time of the last message, in seconds.
    pub at: i64,
    pub messages: Vec<Message>,
}

/// A name for a conversation: how it begins, cut between words.
pub fn title(text: &str) -> String {
    const LONGEST: usize = 38;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= LONGEST {
        return line;
    }
    let cut: String = line.chars().take(LONGEST).collect();
    let end = cut.rfind(' ').filter(|i| *i > LONGEST / 2).unwrap_or(cut.len());
    cut[..end].trim_end_matches([',', '.', ';', ':', ' ']).to_string() + "…"
}

/// Which heading a conversation goes under: 0 today, 1 yesterday, 2 the last seven days, 3 before that.
pub fn group(at: i64, today: Date) -> usize {
    match today.days() - at.div_euclid(DAY) {
        ..=0 => 0,
        1 => 1,
        2..=7 => 2,
        _ => 3,
    }
}
/// The conversations to list, the last one first. `search` looks at names and at what was said.
pub fn listed<'a>(chats: &'a [Chat], search: &str) -> Vec<&'a Chat> {
    let q = search.trim().to_lowercase();
    let has = |t: &str| t.to_lowercase().contains(&q);
    let mut v: Vec<_> = chats.iter().filter(|c| q.is_empty() || has(&c.title) || c.messages.iter().any(|m| has(&m.text))).collect();
    v.sort_by_key(|c| std::cmp::Reverse((c.at, c.id)));
    v
}

/// A conversation that was held in Claude Code itself, in its app or in a terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    pub session: String,
    pub title: String,
    /// The folder it works in.
    pub folder: String,
    /// Local time of the last change, in seconds.
    pub at: i64,
}
/// Name and folder of one, from the beginning and the end of its file: files can be huge, and the last name counts.
/// None for what programs asked, and for what never got a name.
pub fn code(head: &str, tail: &str) -> Option<(String, String)> {
    let lines = |t: &'static str, part: &str| -> Vec<Value> { part.lines().filter(|l| l.contains(t)).filter_map(|l| serde_json::from_str(l).ok()).collect() };
    let text = |v: &Value, p: &str| v.pointer(p).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    let start = lines("\"cwd\"", head);
    let by = start.iter().find_map(|v| text(v, "/entrypoint")).unwrap_or_default();
    if by.starts_with("sdk") {
        return None;
    }
    let folder = start.iter().find_map(|v| text(v, "/cwd")).unwrap_or_default();
    let named = |key: &'static str, p: &str| [tail, head].iter().find_map(|part| lines(key, part).iter().rev().find_map(|v| text(v, p)));
    // Those of a terminal may have no name yet; how they begin will do.
    let begins = || {
        let mine = start.iter().filter(|v| by == "cli" && text(v, "/type").as_deref() == Some("user") && v.get("isMeta").and_then(Value::as_bool) != Some(true));
        mine.filter_map(|v| text(v, "/message/content").or_else(|| text(v, "/message/content/0/text"))).find(|t| !t.starts_with('<')).map(|t| title(&t))
    };
    // A name the user gave comes before one that was made up.
    let name = named("\"customTitle\"", "/customTitle").or_else(|| named("\"aiTitle\"", "/aiTitle")).or_else(begins)?;
    Some((name, folder))
}
/// Those to list, the last one first.
pub fn listed_code<'a>(all: &'a [Code], search: &str) -> Vec<&'a Code> {
    let q = search.trim().to_lowercase();
    let mut v: Vec<_> = all.iter().filter(|c| c.title.to_lowercase().contains(&q)).collect();
    v.sort_by_key(|c| std::cmp::Reverse(c.at));
    v
}

/// What to say to Claude Code. If it does not remember the conversation, it is told what was said before.
pub fn prompt(c: &Chat, remembered: bool) -> String {
    let last = c.messages.iter().rposition(|m| m.mine).unwrap_or(0);
    let Some(question) = c.messages.get(last) else { return String::new() };
    let before: Vec<_> = c.messages[..last].iter().filter(|m| !m.failed && !m.text.is_empty()).collect();
    if remembered || before.is_empty() {
        return question.text.clone();
    }
    // The newest part is worth most.
    const MOST: usize = 40_000;
    let mut parts = vec![];
    let mut size = 0;
    for m in before.iter().rev() {
        size += m.text.len();
        if size > MOST {
            break;
        }
        parts.push(format!("{}: {}", if m.mine { "User" } else { "You" }, m.text));
    }
    parts.reverse();
    format!("<earlier>\n{}\n</earlier>\n\n{}", parts.join("\n\n"), question.text)
}

/// One line of what Claude Code writes while it works.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Session(String),
    /// More of the answer.
    More(String),
    /// All of it so far, for versions that do not send it in parts.
    Whole(String),
    Done,
    SignedOut,
    /// It does not know the conversation any more.
    Forgotten,
    Failed(String),
}
pub fn event(line: &str) -> Option<Event> {
    let v: Value = serde_json::from_str(line).ok()?;
    let text = |p: &str| v.pointer(p).and_then(Value::as_str);
    match text("/type")? {
        "system" if text("/subtype") == Some("init") => Some(Event::Session(text("/session_id")?.into())),
        "stream_event" if text("/event/delta/type") == Some("text_delta") => Some(Event::More(text("/event/delta/text")?.into())),
        // What it says when something went wrong looks like an answer, but the result tells it better.
        "assistant" if v.get("error").is_none_or(Value::is_null) => {
            let parts = v.pointer("/message/content")?.as_array()?;
            let t: String = parts.iter().filter_map(|p| p.get("text")?.as_str()).collect();
            (!t.is_empty()).then_some(Event::Whole(t))
        }
        "result" => {
            let said = text("/result").unwrap_or_default();
            let errors: String = v.get("errors").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
            Some(if v.get("is_error").and_then(Value::as_bool) != Some(true) {
                Event::Done
            } else if text("/api_error") == Some("no_credential") || said.contains("Not logged in") {
                Event::SignedOut
            } else if format!("{said} {errors}").contains("No conversation found") {
                Event::Forgotten
            } else {
                Event::Failed(if said.is_empty() { errors } else { said.into() })
            })
        }
        _ => None,
    }
}

/// Without the signs of Markdown, which would only be in the way here.
pub fn plain(text: &str) -> String {
    let mut code = false;
    let mut out: Vec<String> = vec![];
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            out.push(line.into());
            continue;
        }
        let indent = &line[..line.len() - t.len()];
        let heading = t.trim_start_matches('#');
        let t = if heading.len() < t.len() && heading.starts_with(' ') { heading.trim_start() } else { t };
        let t = match t.strip_prefix("- ").or(t.strip_prefix("* ")) {
            Some(rest) => format!("•  {rest}"),
            None => t.into(),
        };
        out.push(format!("{indent}{}", t.replace("**", "").replace('`', "")));
    }
    out.join("\n").trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn said(mine: bool, text: &str) -> Message {
        Message { mine, text: text.into(), failed: false }
    }
    #[test]
    fn names_are_short_and_end_with_a_word() {
        assert_eq!(title("  Oi,\n tudo bem? "), "Oi, tudo bem?");
        assert_eq!(title("Preciso de ideias para a legenda do vídeo novo, por favor"), "Preciso de ideias para a legenda do…");
        assert_eq!(title(&"é".repeat(60)).chars().count(), 39);
    }
    #[test]
    fn the_list_goes_by_day() {
        let today = Date::new(2026, 12, 27);
        let at = |d: i64| (today.days() - d) * DAY + 3600;
        assert_eq!([0, 1, 2, 7, 8].map(|d| group(at(d), today)), [0, 1, 2, 2, 3]);
        let c = |id, at, title: &str, text: &str| Chat { id, at, title: title.into(), messages: vec![said(true, text)], ..Default::default() };
        let all = [c(1, 5, "Bolo", "receita"), c(2, 9, "Viagem", "praia")];
        assert_eq!(listed(&all, "").iter().map(|c| c.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(listed(&all, " RECEITA").iter().map(|c| c.id).collect::<Vec<_>>(), [1]);
    }
    #[test]
    fn conversations_of_claude_code_have_a_name_and_a_folder() {
        let line = |by: &str, text: &str| format!(r#"{{"type":"user","cwd":"C:\\a","entrypoint":"{by}","message":{{"content":"{text}"}}}}"#);
        let name = |n: &str| format!(r#"{{"type":"custom-title","customTitle":"{n}"}}"#);
        let made = r#"{"type":"ai-title","aiTitle":"Made up"}"#;
        let app = line("claude-desktop", "hi");
        let is = |n: &str| Some((n.to_string(), "C:\\a".to_string()));
        assert_eq!(code(&app, &format!("half a line\"customTitle\"\n{}\n{}\n{made}", name("Old"), name("New"))), is("New"));
        assert_eq!(code(&app, made), is("Made up"));
        assert_eq!(code(&format!("{app}\n{}", name("Early")), ""), is("Early"));
        assert_eq!(code(&app, ""), None, "nothing to call it by");
        assert_eq!(code(&line("cli", "Fix the door"), ""), is("Fix the door"));
        assert_eq!(code(&line("sdk-cli", "hi"), &name("x")), None, "a program asked");
        let c = |title: &str, at| Code { title: title.into(), at, ..Default::default() };
        let all = [c("Bolo", 1), c("Viagem", 2)];
        assert_eq!(listed_code(&all, "").iter().map(|c| c.at).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(listed_code(&all, "BOL").len(), 1);
    }
    #[test]
    fn what_was_said_is_told_again_only_when_needed() {
        let c = Chat { messages: vec![said(true, "a"), said(false, "b"), said(true, "c"), said(false, "")], ..Default::default() };
        assert_eq!(prompt(&c, true), "c");
        assert_eq!(prompt(&c, false), "<earlier>\nUser: a\n\nYou: b\n</earlier>\n\nc");
        assert_eq!(prompt(&Chat::default(), false), "");
    }
    #[test]
    fn claude_code_answers_line_by_line() {
        let all = [
            r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Oi"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Oi!"}]}}"#,
            r#"{"type":"result","is_error":false,"result":"Oi!"}"#,
            r#"{"type":"result","is_error":true,"api_error":"no_credential","result":"Not logged in"}"#,
            r#"{"type":"result","is_error":true,"errors":["No conversation found with session ID: x"]}"#,
            r#"{"type":"result","is_error":true,"result":"Busy"}"#,
            r#"{"type":"assistant","error":"rate_limit","message":{"content":[{"type":"text","text":"x"}]}}"#,
            "not json",
        ]
        .map(event);
        use Event::*;
        assert_eq!(all, [Some(Session("s1".into())), Some(More("Oi".into())), Some(Whole("Oi!".into())), Some(Done), Some(SignedOut), Some(Forgotten), Some(Failed("Busy".into())), None, None]);
    }
    #[test]
    fn signs_of_markdown_go() {
        assert_eq!(plain("## Título\n\n- **um** `x`\n#tag\n```rust\n- a\n```\nfim"), "Título\n\n•  um x\n#tag\n- a\nfim");
    }
}
