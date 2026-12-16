//! What the field turns typed text into (Mac: `Address.swift`, `Google.swift`).

use url::Url;

/// Schemes a tab can show itself. Anything else typed with a scheme is
/// refused rather than opening a blank tab.
const OURS: [&str; 8] = [
    "http",
    "https",
    "file",
    "about",
    "data",
    "copper",
    "copper-easel",
    "asx",
];

/// A place if the text can be one (`Address.url(from:)`): explicit schemes we
/// handle, `about:`/`data:`, or something that looks like a host (`a.b`,
/// `localhost`, an IPv4 address), with `http://` for local hosts and
/// `https://` otherwise. `None` means "search for it".
pub fn url_from_typed(typed: &str) -> Option<Url> {
    let text = typed.trim();
    if text.is_empty() || text.contains(' ') {
        return None;
    }
    if let Some(split) = text.find("://") {
        let scheme = text[..split].to_lowercase();
        if !OURS.contains(&scheme.as_str()) {
            return None;
        }
        return Url::parse(text).ok();
    }
    let lower = text.to_lowercase();
    if lower.starts_with("about:") || lower.starts_with("data:") {
        return Url::parse(text).ok();
    }
    // `asx:fixes` → `asx://fixes` (chrome-style bare host).
    if let Some(rest) = lower.strip_prefix("asx:") {
        if !rest.starts_with("//") {
            let path = rest.trim_start_matches('/');
            let host = if path.is_empty() { "overview" } else { path };
            return Url::parse(&format!("asx://{host}")).ok();
        }
    }
    let head: &str = text.split(['/', '?', '#']).next().unwrap_or(text);
    if head.contains('@') {
        return None; // an email address
    }
    let host = head.split(':').next().unwrap_or(head);
    if !looks_like_host(host) {
        return None;
    }
    let local = host == "localhost"
        || host.ends_with(".localhost")
        || host == "127.0.0.1"
        || host == "0.0.0.0"
        || host.starts_with("192.168.")
        || host.starts_with("10.");
    Url::parse(&format!(
        "{}{}",
        if local { "http://" } else { "https://" },
        text
    ))
    .ok()
}

fn looks_like_host(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() == 4 && labels.iter().all(|l| l.parse::<u8>().is_ok()) {
        return true;
    }
    if labels.len() < 2 {
        return false;
    }
    let ok = labels.iter().all(|l| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars().all(|c| c.is_alphanumeric() || c == '-')
    });
    if !ok {
        return false;
    }
    let tld = labels[labels.len() - 1];
    tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic)
}

/// What the tab says before the page has a title, and the history key
/// (lowercased): host without `www.`, plus the path unless it is `/`
/// (`Address.pretty`).
///
/// **`asx://` keeps its scheme** in the address bar (chrome:// / brave://
/// style) — intentional ASX brand signal, not host-only shorthand.
pub fn pretty(url: &Url) -> String {
    if url.scheme().eq_ignore_ascii_case("asx") {
        return pretty_asx(url);
    }
    let Some(host) = url.host_str() else {
        return url.as_str().to_string();
    };
    let bare = host.strip_prefix("www.").unwrap_or(host);
    let path = url.path();
    if path.is_empty() || path == "/" {
        bare.to_string()
    } else {
        format!("{bare}{path}")
    }
}

/// Always `asx://host` (+ path/query when present). Empty host → `asx://overview`.
fn pretty_asx(url: &Url) -> String {
    let host = url
        .host_str()
        .map(str::to_ascii_lowercase)
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "overview".into());
    let path = url.path();
    let path = if path.is_empty() || path == "/" {
        ""
    } else {
        path
    };
    let query = match url.query() {
        Some(q) if !q.is_empty() => format!("?{q}"),
        _ => String::new(),
    };
    format!("asx://{host}{path}{query}")
}

/// [`pretty`] of a string, or the string itself if it does not parse.
pub fn pretty_str(url: &str) -> String {
    Url::parse(url)
        .map(|u| pretty(&u))
        .unwrap_or_else(|_| url.to_string())
}

/// The history key for a URL: [`pretty`], lowercased.
pub fn history_key(url: &Url) -> String {
    pretty(url).to_lowercase()
}

/// Lowercase, trim, drop `http(s)://` and `www.` — how typed text is compared
/// to keys.
pub fn strip_typed(typed: &str) -> String {
    let mut text = typed.trim().to_lowercase();
    for scheme in ["https://", "http://"] {
        if let Some(rest) = text.strip_prefix(scheme) {
            text = rest.to_string();
        }
    }
    if let Some(rest) = text.strip_prefix("www.") {
        text = rest.to_string();
    }
    text
}

/// Percent-encode everything but `A-Za-z0-9-._~` (Swift's alphanumerics plus
/// `-._~`; non-ASCII letters are encoded as UTF-8 bytes, which is what a
/// query string needs anyway).
pub fn query_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A search engine: a name and a URL template with `{q}` (or `%s`) for the
/// escaped query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchEngine {
    /// Stable id stored in settings (`brave`, `google`, `custom`, …).
    pub id: &'static str,
    pub name: &'static str,
    pub template: &'static str,
}

/// Built-in engines. Default / fallback is Brave (ASX Satellite).
/// `custom` uses `search.custom_url` from settings when set.
/// Order: privacy-first generals, then majors, then useful verticals, Custom last.
pub const ENGINES: [SearchEngine; 24] = [
    // —— General / privacy-leaning ——
    SearchEngine {
        id: "brave",
        name: "Brave",
        template: "https://search.brave.com/search?q={q}",
    },
    SearchEngine {
        id: "duckduckgo",
        name: "DuckDuckGo",
        template: "https://duckduckgo.com/?q={q}",
    },
    SearchEngine {
        id: "startpage",
        name: "Startpage",
        template: "https://www.startpage.com/sp/search?query={q}",
    },
    SearchEngine {
        id: "ecosia",
        name: "Ecosia",
        template: "https://www.ecosia.org/search?q={q}",
    },
    SearchEngine {
        id: "qwant",
        name: "Qwant",
        template: "https://www.qwant.com/?q={q}",
    },
    SearchEngine {
        id: "mojeek",
        name: "Mojeek",
        template: "https://www.mojeek.com/search?q={q}",
    },
    SearchEngine {
        id: "swisscows",
        name: "Swisscows",
        template: "https://swisscows.com/web?query={q}",
    },
    SearchEngine {
        id: "mullvad-leta",
        name: "Mullvad Leta",
        template: "https://leta.mullvad.net/?q={q}",
    },
    SearchEngine {
        id: "kagi",
        name: "Kagi",
        template: "https://kagi.com/search?q={q}",
    },
    SearchEngine {
        id: "you",
        name: "You.com",
        template: "https://you.com/search?q={q}",
    },
    SearchEngine {
        id: "perplexity",
        name: "Perplexity",
        template: "https://www.perplexity.ai/search?q={q}",
    },
    // —— Majors ——
    SearchEngine {
        id: "google",
        name: "Google",
        template: "https://www.google.com/search?q={q}",
    },
    SearchEngine {
        id: "bing",
        name: "Bing",
        template: "https://www.bing.com/search?q={q}",
    },
    SearchEngine {
        id: "yahoo",
        name: "Yahoo",
        template: "https://search.yahoo.com/search?p={q}",
    },
    SearchEngine {
        id: "yandex",
        name: "Yandex",
        template: "https://yandex.com/search/?text={q}",
    },
    // —— Vertical / handy ——
    SearchEngine {
        id: "wikipedia",
        name: "Wikipedia",
        template: "https://en.wikipedia.org/wiki/Special:Search?search={q}",
    },
    SearchEngine {
        id: "wikidata",
        name: "Wikidata",
        template: "https://www.wikidata.org/w/index.php?search={q}",
    },
    SearchEngine {
        id: "scholar",
        name: "Google Scholar",
        template: "https://scholar.google.com/scholar?q={q}",
    },
    SearchEngine {
        id: "youtube",
        name: "YouTube",
        template: "https://www.youtube.com/results?search_query={q}",
    },
    SearchEngine {
        id: "github",
        name: "GitHub",
        template: "https://github.com/search?q={q}&type=repositories",
    },
    SearchEngine {
        id: "stackoverflow",
        name: "Stack Overflow",
        template: "https://stackoverflow.com/search?q={q}",
    },
    SearchEngine {
        id: "reddit",
        name: "Reddit",
        template: "https://www.reddit.com/search/?q={q}",
    },
    SearchEngine {
        id: "osm",
        name: "OpenStreetMap",
        template: "https://www.openstreetmap.org/search?query={q}",
    },
    SearchEngine {
        id: "custom",
        name: "Custom",
        // Fallback only — prefer `search.custom_url` when id is `custom`.
        template: "https://search.brave.com/search?q={q}",
    },
];

/// Default search engine id for new profiles.
pub const DEFAULT_ENGINE_ID: &str = "brave";

impl SearchEngine {
    /// The engine with this id, or Brave.
    pub fn by_id(id: &str) -> &'static SearchEngine {
        ENGINES
            .iter()
            .find(|e| e.id == id)
            .unwrap_or(&ENGINES[0])
    }
    /// The results page for `text`, or `None` for blank text.
    pub fn url_for(&self, text: &str) -> Option<Url> {
        url_for_template(self.template, text)
    }
}

/// Build a results URL from a `{q}` or `%s` template.
pub fn url_for_template(template: &str, text: &str) -> Option<Url> {
    let words = text.trim();
    if words.is_empty() {
        return None;
    }
    let tmpl = template.trim();
    if tmpl.is_empty() {
        return None;
    }
    let q = query_escape(words);
    let built = if tmpl.contains("{q}") {
        tmpl.replace("{q}", &q)
    } else if tmpl.contains("%s") {
        tmpl.replace("%s", &q)
    } else if tmpl.contains('?') {
        format!("{tmpl}&q={q}")
    } else {
        format!("{tmpl}?q={q}")
    };
    Url::parse(&built).ok()
}

/// Omnibox placeholder for the active engine name.
pub fn search_placeholder(engine_name: &str) -> String {
    format!("Search with {engine_name} or enter address")
}

/// A place if it can be one, else a search with the engine's template.
pub fn destination(typed: &str, engine: &SearchEngine) -> Option<Url> {
    destination_with_template(typed, engine.template)
}

/// A place if it can be one, else a search with an explicit template
/// (used for Custom / `{q}` / `%s` URLs from settings).
pub fn destination_with_template(typed: &str, template: &str) -> Option<Url> {
    url_from_typed(typed).or_else(|| url_for_template(template, typed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text() {
        assert_eq!(
            url_from_typed("github.com").unwrap().as_str(),
            "https://github.com/"
        );
        assert_eq!(
            url_from_typed("localhost:3000/x").unwrap().as_str(),
            "http://localhost:3000/x"
        );
        assert_eq!(
            url_from_typed("192.168.1.2").unwrap().as_str(),
            "http://192.168.1.2/"
        );
        assert!(url_from_typed("hello world").is_none());
        assert!(url_from_typed("todo").is_none());
        assert!(url_from_typed("v1.2").is_none());
        assert!(url_from_typed("me@example.com").is_none());
        assert!(url_from_typed("mailto://x").is_none());
        assert_eq!(
            url_from_typed("about:blank").unwrap().as_str(),
            "about:blank"
        );
        assert_eq!(
            url_from_typed("asx:fixes").unwrap().as_str(),
            "asx://fixes"
        );
        assert_eq!(
            url_from_typed("asx://flags").unwrap().as_str(),
            "asx://flags"
        );
        let g = SearchEngine::by_id("google");
        assert_eq!(
            destination("a+b c", g).unwrap().as_str(),
            "https://www.google.com/search?q=a%2Bb%20c"
        );
        let b = SearchEngine::by_id("brave");
        assert_eq!(b.id, "brave");
        assert_eq!(
            destination("hello world", b).unwrap().as_str(),
            "https://search.brave.com/search?q=hello%20world"
        );
        assert_eq!(
            url_for_template("https://example.com/s?q=%s", "a b")
                .unwrap()
                .as_str(),
            "https://example.com/s?q=a%20b"
        );
        assert_eq!(
            search_placeholder("Brave"),
            "Search with Brave or enter address"
        );
        assert_eq!(SearchEngine::by_id("ecosia").name, "Ecosia");
        assert_eq!(
            destination("trees", SearchEngine::by_id("ecosia"))
                .unwrap()
                .as_str(),
            "https://www.ecosia.org/search?q=trees"
        );
        assert_eq!(ENGINES.len(), 24);
        let mut ids: Vec<_> = ENGINES.iter().map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ENGINES.len(), "engine ids must be unique");
    }

    #[test]
    fn pretty_keys() {
        let u = Url::parse("https://www.GitHub.com/").unwrap();
        assert_eq!(pretty(&u), "github.com");
        let u = Url::parse("https://github.com/Foo/bar?x=1").unwrap();
        assert_eq!(history_key(&u), "github.com/foo/bar");
        assert_eq!(strip_typed("  HTTPS://www.Git"), "git");
    }

    #[test]
    fn asx_chrome_keeps_scheme_in_address_bar() {
        assert_eq!(
            pretty(&Url::parse("asx://features").unwrap()),
            "asx://features"
        );
        assert_eq!(pretty(&Url::parse("asx://stats").unwrap()), "asx://stats");
        assert_eq!(pretty(&Url::parse("asx://about").unwrap()), "asx://about");
        assert_eq!(
            pretty(&Url::parse("asx://flags").unwrap()),
            "asx://flags"
        );
        assert_eq!(
            pretty_str("asx://version"),
            "asx://version"
        );
        // Still host-only for https (no scheme clutter on the open web).
        assert_eq!(
            pretty(&Url::parse("https://example.com/path").unwrap()),
            "example.com/path"
        );
    }
}
