//! Reading-level metrics (Flesch-Kincaid, Gunning Fog, SMOG, ARI).
//! Pure text — no ML. Used by Reading Mode badge / Aa panel.

use std::cmp::max;

/// Snapshot of readability scores for a text blob (article body).
#[derive(Debug, Clone, PartialEq)]
pub struct ReadingLevel {
    pub flesch_reading_ease: f64,
    pub flesch_kincaid_grade: f64,
    pub gunning_fog: f64,
    pub smog: f64,
    pub ari: f64,
    pub avg_sentence_words: f64,
    pub complex_word_pct: f64,
    pub total_words: usize,
    pub total_sentences: usize,
    pub complex_words: usize,
}

impl ReadingLevel {
    /// Human band for the strip / modal badge.
    pub fn band(&self) -> &'static str {
        let g = self.flesch_kincaid_grade;
        if g < 6.0 {
            "elementary"
        } else if g < 9.0 {
            "middle school"
        } else if g < 13.0 {
            "high school"
        } else if g < 16.0 {
            "college"
        } else {
            "graduate"
        }
    }

    pub fn badge_label(&self) -> String {
        format!(
            "{} · FK {:.0}",
            title_case(self.band()),
            self.flesch_kincaid_grade.round()
        )
    }

    pub fn summary_lines(&self) -> String {
        format!(
            "This article reads at a {} level.\n\
             Flesch-Kincaid: Grade {:.1}\n\
             Gunning Fog: {:.1}\n\
             SMOG: {:.1}\n\
             Avg sentence: {:.1} words\n\
             Complex words: {:.0}%\n\
             Words: {} · Sentences: {}",
            self.band().to_uppercase(),
            self.flesch_kincaid_grade,
            self.gunning_fog,
            self.smog,
            self.avg_sentence_words,
            self.complex_word_pct,
            self.total_words,
            self.total_sentences
        )
    }
}

fn title_case(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in s.split_whitespace().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(c) = chars.next() {
            out.extend(c.to_uppercase());
            out.extend(chars);
        }
    }
    out
}

/// Heuristic syllable count (English). Good enough for grade formulas.
pub fn syllables(word: &str) -> usize {
    let w: String = word
        .chars()
        .filter(|c| c.is_alphabetic())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if w.is_empty() {
        return 0;
    }
    if w.len() <= 3 {
        return 1;
    }
    let mut count = 0usize;
    let mut prev_vowel = false;
    for c in w.chars() {
        let is_vowel = matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
        if is_vowel && !prev_vowel {
            count += 1;
        }
        prev_vowel = is_vowel;
    }
    if w.ends_with('e') && count > 1 {
        count -= 1;
    }
    max(1, count)
}

fn is_complex(word: &str) -> bool {
    syllables(word) >= 3
}

fn tokenize(text: &str) -> (Vec<String>, usize) {
    let mut words = Vec::new();
    let mut sentences = 0usize;
    let mut buf = String::new();
    for c in text.chars() {
        if c.is_alphabetic() || c == '\'' {
            buf.push(c);
        } else {
            if !buf.is_empty() {
                words.push(std::mem::take(&mut buf));
            }
            if matches!(c, '.' | '!' | '?') {
                sentences += 1;
            }
        }
    }
    if !buf.is_empty() {
        words.push(buf);
    }
    if sentences == 0 && !words.is_empty() {
        sentences = 1;
    }
    (words, sentences)
}

/// Strip tags roughly so we can score Reading Mode HTML or plain text.
pub fn plain_from_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    html_entity_lite(&out)
}

fn html_entity_lite(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
}

/// Compute reading-level metrics from plain text (or HTML via [`plain_from_html`]).
pub fn analyze(text: &str) -> Option<ReadingLevel> {
    let (words, sentences) = tokenize(text);
    if words.len() < 10 || sentences == 0 {
        return None;
    }
    let total_words = words.len();
    let total_sentences = sentences;
    let mut total_syllables = 0usize;
    let mut total_chars = 0usize;
    let mut complex_words = 0usize;
    for w in &words {
        total_syllables += syllables(w);
        total_chars += w.chars().filter(|c| c.is_alphabetic()).count();
        if is_complex(w) {
            complex_words += 1;
        }
    }
    let wps = total_words as f64 / total_sentences as f64;
    let spw = total_syllables as f64 / total_words as f64;
    let cpw = total_chars as f64 / total_words as f64;
    let complex_frac = complex_words as f64 / total_words as f64;

    let flesch_reading_ease = 206.835 - 1.015 * wps - 84.6 * spw;
    let flesch_kincaid_grade = 0.39 * wps + 11.83 * spw - 15.59;
    let gunning_fog = 0.4 * (wps + 100.0 * complex_frac);
    let smog = 1.043 * (complex_words as f64 * 30.0 / total_words as f64).sqrt() + 3.1291;
    let ari = 4.71 * cpw + 0.5 * wps - 21.43;

    Some(ReadingLevel {
        flesch_reading_ease,
        flesch_kincaid_grade,
        gunning_fog,
        smog,
        ari,
        avg_sentence_words: wps,
        complex_word_pct: complex_frac * 100.0,
        total_words,
        total_sentences,
        complex_words,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syllables_basic() {
        assert_eq!(syllables("cat"), 1);
        assert_eq!(syllables("reading"), 2);
        assert!(syllables("education") >= 3);
    }

    #[test]
    fn analyze_sample_collegeish() {
        let text = "The implementation of sophisticated computational methodologies \
            necessitates comprehensive evaluation of algorithmic complexity. \
            Researchers continually investigate interdisciplinary frameworks \
            that facilitate quantitative assessment of textual difficulty. \
            Consequently, readability formulas remain valuable diagnostic instruments.";
        let lvl = analyze(text).expect("scores");
        assert!(lvl.total_words >= 20);
        assert!(lvl.flesch_kincaid_grade > 8.0);
        assert!(!lvl.badge_label().is_empty());
    }

    #[test]
    fn plain_strips_tags() {
        let t = plain_from_html("<p>Hello <b>world</b>!</p>");
        assert!(t.contains("Hello"));
        assert!(t.contains("world"));
        assert!(!t.contains("<"));
    }
}
