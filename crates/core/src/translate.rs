//! Text from the screen in another language: putting the lines together, cutting it up for the service, reading its answers.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// Free, without an account.
    #[default]
    MyMemory,
    /// Claude Code, with the plan of the user.
    Claude,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Translate {
    /// A language of the interface; empty for the one it is in.
    pub to: String,
    pub by: By,
    /// Win+Shift+T.
    pub key: bool,
    /// Text that is marked already is taken without asking where.
    pub marked: bool,
    pub original: bool,
    /// A place to answer in the language of the other one.
    pub reply: bool,
}
impl Default for Translate {
    fn default() -> Self {
        Self { to: String::new(), by: By::MyMemory, key: false, marked: true, original: true, reply: true }
    }
}
impl Translate {
    pub fn target(&self) -> &'static crate::i18n::Locale {
        crate::i18n::find(&self.to).or_else(|| crate::i18n::find(crate::i18n::language_code())).unwrap_or(&crate::i18n::locales()[0])
    }
}

/// A line that was read, with its top and its height.
pub struct Line {
    pub text: String,
    pub top: f32,
    pub height: f32,
}
/// Lines of a paragraph become one, so that sentences stay whole.
pub fn join(lines: &[Line]) -> String {
    let mut out = String::new();
    let mut last: Option<&Line> = None;
    for l in lines {
        let text = l.text.trim();
        if text.is_empty() {
            continue;
        }
        if let Some(p) = last {
            let gap = l.top - (p.top + p.height);
            if gap > 0.9 * p.height.min(l.height) {
                out.push('\n');
            } else if out.ends_with('-') && text.starts_with(char::is_lowercase) {
                out.pop();
            } else if !out.ends_with(solid) || !text.starts_with(solid) {
                out.push(' ');
            }
        }
        out += text;
        last = Some(l);
    }
    out
}
/// Written without spaces between the words.
fn solid(c: char) -> bool {
    matches!(c as u32, 0x3000..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef)
}
/// The recognizer puts spaces between these letters that nobody wrote.
pub fn tidy(line: &str) -> String {
    let all: Vec<char> = line.chars().collect();
    let between = |i: usize| i > 0 && i + 1 < all.len() && solid(all[i - 1]) && solid(all[i + 1]);
    all.iter().enumerate().filter(|(i, c)| **c != ' ' || !between(*i)).map(|x| x.1).collect()
}

/// The service takes 500 bytes at a time.
const PART: usize = 480;
/// More than this is not a sentence on the screen any more.
pub const MOST: usize = 5000;
/// Pieces that end where a sentence does, or at least a word. Each with what comes after it.
pub fn parts(text: &str) -> Vec<(String, &'static str)> {
    let mut out = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut rest = line;
        while rest.len() > PART {
            let mut end = PART;
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            let head = &rest[..end];
            let after = |c: char| head.rfind(c).map(|i| i + c.len_utf8());
            let sentence = ['.', '!', '?', '。', '！', '？', '…'].into_iter().filter_map(after).max();
            let cut = sentence.filter(|i| *i > PART / 4).or_else(|| after(' ')).unwrap_or(end);
            out.push((rest[..cut].trim().to_string(), " "));
            rest = rest[cut..].trim_start();
        }
        out.push((rest.to_string(), "\n"));
    }
    out
}

/// What the services call a language of the interface.
pub fn tag(code: &str) -> &str {
    match code {
        "pt" => "pt-BR",
        "zh-cn" => "zh-CN",
        "zh-tw" => "zh-TW",
        c => c,
    }
}
fn base(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or(tag).to_lowercase()
}
/// The language of the interface that a service means.
pub fn known(t: &str) -> Option<&'static crate::i18n::Locale> {
    let all = crate::i18n::locales();
    all.iter().find(|l| tag(l.code).eq_ignore_ascii_case(t)).or_else(|| all.iter().find(|l| base(l.code) == base(t)))
}
/// The language to answer in: that of the text, unless it is our own already.
pub fn answer_in(from: &str, own: &str) -> String {
    if !from.is_empty() && base(from) != base(own) {
        return from.into();
    }
    if base(own) == "en" { "es" } else { "en" }.into()
}
/// Claude writes the language on a line of its own above the translation.
pub fn named(answer: &str) -> (String, String) {
    let is_tag = |s: &str| (2..=12).contains(&s.len()) && s.is_ascii() && (2..=3).contains(&base(s).len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    match answer.trim().split_once('\n') {
        Some((first, rest)) if is_tag(first.trim()) && !rest.trim().is_empty() => (first.trim().into(), rest.trim().into()),
        _ => (String::new(), answer.trim().into()),
    }
}

/// `from` is empty if the service is to find out.
pub fn address(part: &str, from: &str, to: &str) -> String {
    let from = if from.is_empty() { "Autodetect" } else { from };
    format!("https://api.mymemory.translated.net/get?q={}&langpair={}%7C{}", crate::search::encode(part), crate::search::encode(from), crate::search::encode(to))
}
/// The answer, or that there will be none today.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// With the language it was in, if that was asked.
    Text(String, String),
    /// The free amount of a day is used up.
    Enough,
    Failed,
}
pub fn answer(json: &str) -> Answer {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Answer::Failed };
    // It is a number, or a number in quotes.
    let status = v["responseStatus"].as_i64().or_else(|| v["responseStatus"].as_str()?.parse().ok());
    let text = v["responseData"]["translatedText"].as_str().unwrap_or("");
    if v["quotaFinished"] == true || status == Some(429) || text.starts_with("MYMEMORY WARNING") {
        return Answer::Enough;
    }
    if status != Some(200) || text.is_empty() {
        return Answer::Failed;
    }
    Answer::Text(plain(text), v["responseData"]["detectedLanguage"].as_str().unwrap_or("").into())
}
/// Some of its sentences come from web pages.
fn plain(s: &str) -> String {
    [("&quot;", "\""), ("&#39;", "'"), ("&#10;", "\n"), ("&lt;", "<"), ("&gt;", ">"), ("&nbsp;", " "), ("&amp;", "&")].iter().fold(s.to_string(), |s, (a, b)| s.replace(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(text: &str, top: f32) -> Line {
        Line { text: text.into(), top, height: 20.0 }
    }
    #[test]
    fn lines_of_a_paragraph_become_one() {
        assert_eq!(join(&[line("The weather is", 0.0), line("nice to-", 26.0), line("day.", 52.0), line("Next one", 110.0)]), "The weather is nice today.\nNext one");
        assert_eq!(join(&[line("今日は", 0.0), line("いい天気", 26.0)]), "今日はいい天気");
        assert_eq!(join(&[]), "");
    }
    #[test]
    fn spaces_nobody_wrote_go() {
        assert_eq!(tidy("今 日 は OK です"), "今日は OK です");
        assert_eq!(tidy("just a line"), "just a line");
    }
    #[test]
    fn long_text_is_cut_between_sentences() {
        let text = "One sentence that is here. ".repeat(40);
        let p = parts(&text);
        assert!(p.len() > 2 && p.iter().all(|(t, _)| t.len() <= PART && t.ends_with('.')));
        assert_eq!(p.iter().map(|(t, s)| t.clone() + s).collect::<String>().trim(), text.trim());
        // No end in sight, and letters of several bytes.
        assert!(parts(&"é".repeat(900)).iter().all(|(t, _)| t.len() <= PART));
        assert_eq!(parts("a\n\nb"), [("a".into(), "\n"), ("b".into(), "\n")]);
    }
    #[test]
    fn answers_are_understood() {
        assert_eq!(
            answer(r#"{"responseData":{"translatedText":"O tempo &quot;bom&quot;","detectedLanguage":"en"},"quotaFinished":false,"responseStatus":200}"#),
            Answer::Text("O tempo \"bom\"".into(), "en".into())
        );
        assert_eq!(answer(r#"{"responseData":{"translatedText":"MYMEMORY WARNING: YOU USED ALL"},"responseStatus":"429"}"#), Answer::Enough);
        assert_eq!(answer(r#"{"responseData":{"translatedText":""},"responseStatus":"403"}"#), Answer::Failed);
        assert_eq!(answer("<html>"), Answer::Failed);
        assert_eq!(address("a b&c", "", "pt-BR"), "https://api.mymemory.translated.net/get?q=a%20b%26c&langpair=Autodetect%7Cpt-BR");
    }
    #[test]
    fn an_answer_goes_back_in_the_language_of_the_other_one() {
        assert_eq!(answer_in("de", "pt-BR"), "de");
        assert_eq!(answer_in("pt", "pt-BR"), "en");
        assert_eq!(answer_in("", "en"), "es");
        assert_eq!(known("zh-CN").unwrap().code, "zh-cn");
        assert_eq!(known("en-GB").unwrap().code, "en");
        assert!(known("ar-SA").is_none());
        assert_eq!(named("en\nSee you\ntomorrow"), ("en".into(), "See you\ntomorrow".into()));
        assert_eq!(named("Bom dia\nAna"), (String::new(), "Bom dia\nAna".into()));
        assert_eq!(named("Oi"), (String::new(), "Oi".into()));
    }
}
