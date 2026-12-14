//! Extractive **Summarize** for the current tab — browser surface for
//! `fread --summary`. Deterministic TF-IDF + position; **no LLM, no network**.
//!
//! Output format locked to fread:
//! ```text
//! SUMMARY
//! -------
//! Source-grounded extractive summary (representative passages; no new claims):
//!
//! <passages>
//!
//! Top terms:
//! term(count), ...
//! ```
//!
//! Site-level summarize and booknlp/structural decomposition are parked.

use crate::actions::{
    Command, Panel, register_action, register_action_with_id, register_command, register_panel,
};
use crate::features::asx_safety;
use crate::features::panels;
use crate::features::ui;
use crate::shell::{GtkShell, Shell};
use copper_core::settings::keys;
use copper_engine::{PageView, World};
use copper_shell_core::control::ShellEvent;
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

const PANEL_ID: &str = "summarize";
const MAX_INPUT: usize = 100_000;
const TOP_SENTENCES: usize = 8;
const TOP_TERMS: usize = 10;

const EXTRACT_JS: &str = r#"(function(){
  let el = document.querySelector('article');
  if (!el) {
    let best = null, bestScore = 0;
    document.querySelectorAll('div, section, main').forEach(d => {
      const text = d.innerText || '';
      const links = d.querySelectorAll('a').length;
      const score = text.length / Math.max(links, 1);
      if (text.length > 500 && score > bestScore) { bestScore = score; best = d; }
    });
    el = best || document.body;
  }
  if (!el) return '[]';
  const clone = el.cloneNode(true);
  clone.querySelectorAll('nav, aside, footer, header, form, iframe, script, style, noscript')
    .forEach(n => n.remove());
  const out = [];
  let afterHeading = false;
  function push(text, li) {
    const t = (text || '').replace(/\s+/g, ' ').trim();
    if (t.length < 20) return;
    out.push({ t, h: afterHeading, li: !!li });
    afterHeading = false;
  }
  function walk(node) {
    if (!node || node.nodeType !== 1) return;
    const tag = node.tagName;
    if (/^(SCRIPT|STYLE|NOSCRIPT|SVG|BUTTON)$/.test(tag)) return;
    if (/^H[1-6]$/.test(tag)) { afterHeading = true; return; }
    if (tag === 'LI') { push(node.innerText, true); return; }
    if (tag === 'P' || tag === 'BLOCKQUOTE' || tag === 'DD') {
      push(node.innerText, false);
      return;
    }
    if (tag === 'BR') return;
    for (const c of node.childNodes) walk(c);
  }
  walk(clone);
  if (out.length === 0) {
    const t = (clone.innerText || '').replace(/\s+/g, ' ').trim();
    if (t.length >= 100) out.push({ t, h: false, li: false });
  }
  return JSON.stringify(out);
})()"#;

thread_local! {
    static BODY: RefCell<Option<gtk::TextBuffer>> = const { RefCell::new(None) };
    static TITLE: RefCell<Option<gtk::Label>> = const { RefCell::new(None) };
    /// Our summary panel is the one currently revealed.
    static OURS_OPEN: Cell<bool> = const { Cell::new(false) };
}

// ── Pure core ───────────────────────────────────────────────────────────────

/// Hardcoded English stop words (~150). No crate.
pub const STOP_WORDS: &[&str] = &[
    "a", "about", "above", "after", "again", "against", "all", "also", "am", "an",
    "and", "any", "are", "aren't", "as", "at", "be", "because", "been", "before",
    "being", "below", "between", "both", "but", "by", "can", "can't", "cannot",
    "could", "couldn't", "did", "didn't", "do", "does", "doesn't", "doing", "don't",
    "down", "during", "each", "few", "for", "from", "further", "get", "got", "had",
    "hadn't", "has", "hasn't", "have", "haven't", "having", "he", "he'd", "he'll",
    "he's", "her", "here", "here's", "hers", "herself", "him", "himself", "his",
    "how", "how's", "i", "i'd", "i'll", "i'm", "i've", "if", "in", "into", "is",
    "isn't", "it", "it's", "its", "itself", "just", "let's", "like", "made", "make",
    "may", "me", "might", "more", "most", "mustn't", "my", "myself", "new", "no",
    "nor", "not", "of", "off", "on", "once", "one", "only", "or", "other", "ought",
    "our", "ours", "ourselves", "out", "over", "own", "said", "same", "shall",
    "shan't", "she", "she'd", "she'll", "she's", "should", "shouldn't", "so", "some",
    "such", "than", "that", "that's", "the", "their", "theirs", "them", "themselves",
    "then", "there", "there's", "these", "they", "they'd", "they'll", "they're",
    "they've", "this", "those", "through", "to", "too", "two", "under", "until", "up",
    "very", "was", "wasn't", "we", "we'd", "we'll", "we're", "we've", "were",
    "weren't", "what", "what's", "when", "when's", "where", "where's", "which",
    "while", "who", "who's", "whom", "why", "why's", "will", "with", "won't",
    "would", "wouldn't", "you", "you'd", "you'll", "you're", "you've", "your",
    "yours", "yourself", "yourselves",
];

#[derive(Debug, Clone, PartialEq)]
pub struct TextBlock {
    pub text: String,
    pub under_heading: bool,
    pub is_list_item: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub passages: String,
    pub top_terms: Vec<(String, u32)>,
    pub truncated: bool,
    pub sentence_count: usize,
}

/// Format like `fread --summary`.
pub fn format_summary(s: &Summary) -> String {
    let mut out = String::from(
        "SUMMARY\n-------\nSource-grounded extractive summary (representative passages; no new claims):\n\n",
    );
    if s.truncated {
        out.push_str("(truncated)\n\n");
    }
    if s.passages.is_empty() {
        out.push_str("(no representative passages)\n");
    } else {
        out.push_str(&s.passages);
        out.push('\n');
    }
    out.push_str("\nTop terms:\n");
    if s.top_terms.is_empty() {
        out.push_str("(none)\n");
    } else {
        let line: Vec<String> = s
            .top_terms
            .iter()
            .map(|(t, c)| format!("{t}({c})"))
            .collect();
        out.push_str(&line.join(", "));
        out.push('\n');
    }
    out
}

/// Summarize plain text (no structural cues).
pub fn summarize_text(text: &str) -> Summary {
    let (text, truncated) = truncate(text);
    let blocks = vec![TextBlock {
        text: text.to_string(),
        under_heading: false,
        is_list_item: false,
    }];
    summarize_blocks(&blocks, truncated)
}

pub fn summarize_blocks(blocks: &[TextBlock], already_truncated: bool) -> Summary {
    let mut sentences: Vec<ScoredSent> = Vec::new();
    for b in blocks {
        for sent in split_sentences(&b.text) {
            let t = sent.trim();
            if t.chars().count() < 20 {
                continue;
            }
            sentences.push(ScoredSent {
                text: t.to_string(),
                under_heading: b.under_heading,
                is_list_item: b.is_list_item || looks_like_bullet(t),
                score: 0.0,
                index: sentences.len(),
            });
        }
    }
    let n = sentences.len();
    if n == 0 {
        return Summary {
            passages: String::new(),
            top_terms: Vec::new(),
            truncated: already_truncated,
            sentence_count: 0,
        };
    }

    let docs: Vec<Vec<String>> = sentences.iter().map(|s| tokenize(&s.text)).collect();
    let df = doc_freq(&docs);
    let n_docs = docs.len() as f64;

    for (i, sent) in sentences.iter_mut().enumerate() {
        let mut score = 0.0;
        if i < 2 || i + 3 >= n {
            score += 3.0;
        }
        if sent.under_heading {
            score += 1.5;
        }
        let wc = sent.text.split_whitespace().count();
        if (15..=40).contains(&wc) {
            score += 1.0;
        }
        let tfidf = sentence_tfidf(&docs[i], &df, n_docs);
        score += 0.5 * tfidf;
        if sent.is_list_item {
            score -= 1.0;
        }
        sent.score = score;
    }

    let mut ranked: Vec<usize> = (0..n).collect();
    ranked.sort_by(|&a, &b| {
        sentences[b]
            .score
            .partial_cmp(&sentences[a].score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let take = TOP_SENTENCES.min(n);
    let mut chosen: Vec<usize> = ranked.into_iter().take(take).collect();
    chosen.sort_unstable(); // original document order

    let passages = chosen
        .iter()
        .map(|&i| sentences[i].text.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let top_terms = top_terms_from_tokens(&docs, TOP_TERMS);

    Summary {
        passages,
        top_terms,
        truncated: already_truncated,
        sentence_count: n,
    }
}

fn truncate(text: &str) -> (&str, bool) {
    if text.len() <= MAX_INPUT {
        return (text, false);
    }
    // Char-boundary safe cut.
    let mut end = MAX_INPUT;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

#[derive(Clone)]
struct ScoredSent {
    text: String,
    under_heading: bool,
    is_list_item: bool,
    score: f64,
    #[allow(dead_code)]
    index: usize,
}

fn looks_like_bullet(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with('•')
        || t.starts_with('·')
        || t.starts_with("- ")
        || t.starts_with("* ")
        || t.chars().next().is_some_and(|c| c.is_ascii_digit())
            && t.chars().nth(1) == Some('.')
}

/// Split on `.!?` + space/end, keeping common abbreviations intact.
pub fn split_sentences(text: &str) -> Vec<String> {
    const ABBREVS: &[&str] = &[
        "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "vs.", "etc.", "e.g.", "i.e.",
        "u.s.", "u.k.", "inc.", "ltd.", "corp.", "dept.", "no.", "vol.", "pp.", "fig.",
    ];
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        cur.push(c);
        let is_end = matches!(c, '.' | '!' | '?');
        if is_end {
            let lower = cur.to_ascii_lowercase();
            let abbrev = ABBREVS.iter().any(|a| lower.trim_end().ends_with(a));
            let section = c == '.' && cur.trim_end().ends_with('§');
            let next_is_space_or_end = i + 1 >= chars.len()
                || chars[i + 1].is_whitespace()
                || chars[i + 1] == '\n';
            let next_upper = chars
                .get(i + 1..)
                .and_then(|rest| rest.iter().find(|ch| !ch.is_whitespace()))
                .is_some_and(|ch| ch.is_uppercase() || ch.is_ascii_digit());
            if !abbrev && !section && next_is_space_or_end && (next_upper || i + 1 >= chars.len())
            {
                let s = cur.trim().to_string();
                if !s.is_empty() {
                    out.push(s);
                }
                cur.clear();
            }
        }
        i += 1;
    }
    let s = cur.trim().to_string();
    if !s.is_empty() {
        out.push(s);
    }
    out
}

fn is_stop(w: &str) -> bool {
    STOP_WORDS.binary_search(&w).is_ok()
}

fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|t| t.trim_matches('\'').to_ascii_lowercase())
        .filter(|t| t.len() > 1 && !is_stop(t) && !t.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

fn doc_freq(docs: &[Vec<String>]) -> HashMap<String, u32> {
    let mut df = HashMap::new();
    for doc in docs {
        let mut seen = std::collections::HashSet::new();
        for t in doc {
            if seen.insert(t.clone()) {
                *df.entry(t.clone()).or_insert(0) += 1;
            }
        }
    }
    df
}

fn sentence_tfidf(tokens: &[String], df: &HashMap<String, u32>, n_docs: f64) -> f64 {
    if tokens.is_empty() {
        return 0.0;
    }
    let mut tf = HashMap::new();
    for t in tokens {
        *tf.entry(t.as_str()).or_insert(0u32) += 1;
    }
    let len = tokens.len() as f64;
    let mut sum = 0.0;
    for (term, count) in tf {
        let tf_v = count as f64 / len;
        let d = *df.get(term).unwrap_or(&1) as f64;
        let idf = (n_docs / d).ln().max(0.0);
        sum += tf_v * idf;
    }
    sum
}

fn top_terms_from_tokens(docs: &[Vec<String>], k: usize) -> Vec<(String, u32)> {
    let mut freq: HashMap<String, u32> = HashMap::new();
    for doc in docs {
        for t in doc {
            *freq.entry(t.clone()).or_insert(0) += 1;
        }
    }
    let mut items: Vec<(String, u32)> = freq.into_iter().collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(k);
    items
}

/// Parse EXTRACT_JS JSON into blocks.
pub fn blocks_from_json(raw: &str) -> Vec<TextBlock> {
    #[derive(serde::Deserialize)]
    struct Row {
        t: String,
        #[serde(default)]
        h: bool,
        #[serde(default)]
        li: bool,
    }
    let rows: Vec<Row> = serde_json::from_str(raw).unwrap_or_default();
    let mut blocks = Vec::new();
    let mut total = 0usize;
    let mut truncated = false;
    for r in rows {
        if total >= MAX_INPUT {
            truncated = true;
            break;
        }
        let mut text = r.t;
        if total + text.len() > MAX_INPUT {
            let keep = MAX_INPUT - total;
            let mut end = keep.min(text.len());
            while end > 0 && !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            truncated = true;
        }
        total += text.len();
        blocks.push(TextBlock {
            text,
            under_heading: r.h,
            is_list_item: r.li,
        });
        if truncated {
            break;
        }
    }
    let _ = truncated; // carried by caller via length check
    blocks
}

// ── Shell wiring ────────────────────────────────────────────────────────────

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_SUMMARIZE) {
        // Still register disabled site stub so menus can reference it when flag flips.
        let site = gio::SimpleAction::new("summarize-site", None);
        site.set_enabled(false);
        shell.window().add_action(&site);
        return;
    }

    register_panel(
        shell,
        Panel {
            id: PANEL_ID.into(),
            title: "Summary".into(),
            icon: "view-list-symbolic".into(),
            build: Rc::new(build_panel),
        },
    );

    register_action(shell, "summarize-page", &["<Control><Alt>m"], |s| {
        summarize_active(s);
    });
    register_action_with_id(shell, "tab-summarize", |s, _id| {
        summarize_active(s);
    });
    register_command(
        shell,
        Command::new(
            "summarize-page",
            "Summarize",
            "view-list-symbolic",
            |s| summarize_active(s),
        )
        .shortcut("Ctrl+Alt+M")
        .when(|s| s.active_id().is_some()),
    );
    register_menu_item_summarize(shell);

    // Parked: site-level (sitemap fetch). Greyed action.
    let site = gio::SimpleAction::new("summarize-site", None);
    site.set_enabled(false);
    shell.window().add_action(&site);

    // Auto-dismiss when the user switches tab/container.
    let weak = shell.downgrade();
    let mut rx = shell.hub().subscribe();
    glib::spawn_future_local(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            if matches!(ev, ShellEvent::Selected(_) | ShellEvent::SpaceSwitched(_))
                && OURS_OPEN.get()
                && let Some(s) = weak.upgrade()
            {
                OURS_OPEN.set(false);
                panels::close(&s);
            }
        }
    });
}

fn register_menu_item_summarize(shell: &Shell) {
    crate::actions::register_menu_item(shell, "Summarize", "win.summarize-page");
}

fn build_panel(shell: &Shell) -> gtk::Widget {
    let weak = shell.downgrade();
    let frame = ui::frame("Summary", move || {
        OURS_OPEN.set(false);
        if let Some(s) = weak.upgrade() {
            panels::close(&s);
        }
    });
    frame
        .subtitle
        .set_text("Source-grounded · no LLM · local");
    frame.subtitle.set_visible(true);

    let title = gtk::Label::new(Some("SUMMARY"));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    TITLE.with(|t| *t.borrow_mut() = Some(title.clone()));

    let buf = gtk::TextBuffer::new(None::<&gtk::TextTagTable>);
    buf.set_text("Click Summarize on a page (Ctrl+Alt+M).");
    BODY.with(|b| *b.borrow_mut() = Some(buf.clone()));

    let view = gtk::TextView::with_buffer(&buf);
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_left_margin(12);
    view.set_right_margin(12);
    view.set_top_margin(8);
    view.set_bottom_margin(12);
    view.add_css_class("asx-summary-view");

    let scroller = ui::scroller(&view);
    let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
    col.set_margin_start(8);
    col.set_margin_end(8);
    col.set_margin_top(4);
    col.append(&title);
    col.append(&scroller);
    frame.body.append(&col);

    let copy = ui::pill("Copy", true);
    let weak = shell.downgrade();
    copy.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        let text = BODY.with(|b| {
            b.borrow()
                .as_ref()
                .map(|buf| {
                    let start = buf.start_iter();
                    let end = buf.end_iter();
                    buf.text(&start, &end, false).to_string()
                })
                .unwrap_or_default()
        });
        if text.is_empty() {
            s.toast("Nothing to copy");
            return;
        }
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&text);
            s.toast("Summary copied");
        }
    });
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    frame.foot.append(&spacer);
    frame.foot.append(&copy);
    panels::escape_closes(shell, &frame.root);

    frame.root.upcast()
}

fn show_text(shell: &Shell, heading: &str, body: &str) {
    // Same Summarize action again (same heading) closes.
    if !panels::present_keyed(shell, PANEL_ID, heading) {
        OURS_OPEN.set(false);
        return;
    }
    OURS_OPEN.set(true);
    TITLE.with(|t| {
        if let Some(lab) = t.borrow().as_ref() {
            lab.set_text(heading);
        }
    });
    BODY.with(|b| {
        if let Some(buf) = b.borrow().as_ref() {
            buf.set_text(body);
        }
    });
}

fn summarize_active(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_SUMMARIZE) {
        shell.toast("Summarize is off — enable it in Settings › Features");
        return;
    }
    // Second click while Summary is open closes it.
    if OURS_OPEN.get() && panels::showing(PANEL_ID) {
        OURS_OPEN.set(false);
        panels::close(shell);
        return;
    }
    let Some(id) = shell.active_id() else {
        shell.toast("No active tab");
        return;
    };
    let (url, title) = {
        let b = shell.browser();
        let Some(tab) = b.tab(&id) else {
            shell.toast("Tab gone");
            return;
        };
        (tab.url.clone(), tab.title.clone())
    };
    if url.is_empty() || url.starts_with("about:") {
        shell.toast("Nothing to summarize on this page");
        return;
    }
    let Some(page) = shell.ensure_page(&id) else {
        return;
    };
    let host = url::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
        .unwrap_or_else(|| title.clone());
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let raw = match page.eval(EXTRACT_JS, &World::Page).await {
            Ok(v) => v.as_str().unwrap_or("[]").to_string(),
            Err(e) => {
                tracing::warn!(error = %e, "summarize extract failed");
                String::from("[]")
            }
        };
        let Some(shell) = weak.upgrade() else { return };
        let blocks = blocks_from_json(&raw);
        let joined_len: usize = blocks.iter().map(|b| b.text.len()).sum();
        if joined_len < 100 {
            shell.toast("Could not extract article text from this page.");
            return;
        }
        let truncated = joined_len >= MAX_INPUT;
        let summary = summarize_blocks(&blocks, truncated);
        let body = format_summary(&summary);
        let heading = format!("SUMMARY — {host}");
        show_text(&shell, &heading, &body);
    });
}

/// Tab-menu entries when the feature is on.
pub fn append_tab_menu(shell: &Shell, menu: &gio::Menu, tab_id: &str) {
    if !asx_safety::feature_on(shell, keys::FEATURE_SUMMARIZE) {
        return;
    }
    menu.append(
        Some("Summarize"),
        Some(&format!("win.tab-summarize::{tab_id}")),
    );
    menu.append(Some("Summarize Site"), Some("win.summarize-site"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_words_sorted() {
        let mut sorted = STOP_WORDS.to_vec();
        sorted.sort_unstable();
        assert_eq!(STOP_WORDS, sorted.as_slice());
    }

    #[test]
    fn abbrev_not_sentence_break() {
        let s = split_sentences("Dr. Smith went home. Then she rested.");
        assert_eq!(s.len(), 2);
        assert!(s[0].contains("Dr. Smith"));
    }

    #[test]
    fn section_sign_not_break() {
        let s = split_sentences("See § 36-2-27. The order was vacated.");
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn summarize_picks_lead_and_formats() {
        let text = "\
The court found that the property was seized without adequate notice under the statute. \
This filler sentence repeats common words and adds little new content for the reader today. \
Another filler sentence about the weather and lunch and nothing of legal substance at all. \
The government's reliance on the anonymous call was insufficient to establish probable cause. \
More filler about nothing in particular for padding out the middle of this sample document. \
Yet more padding text that should score lower than the operative legal findings nearby. \
The condemnation order was vacated on appeal after the notice defect was confirmed.";
        let sum = summarize_text(text);
        let out = format_summary(&sum);
        assert!(out.contains("Source-grounded extractive summary"));
        assert!(out.contains("Top terms:"));
        assert!(!sum.passages.is_empty());
        assert!(sum.sentence_count >= 3);
    }

    #[test]
    fn truncate_flag() {
        let big = "Word. ".repeat(30_000);
        let sum = summarize_text(&big);
        assert!(sum.truncated);
        let out = format_summary(&sum);
        assert!(out.contains("(truncated)"));
    }
}
