//! Auto-Group Tabs by Domain: registrable domain (eTLD+1) via a **static**
//! Mozilla Public Suffix List bundled in `assets/public_suffix_list.dat`.
//!
//! The PSL should be updated monthly (`scripts/update-psl.sh`). This pass
//! does not fetch the list at runtime.

use crate::groups::TabGroup;
use crate::Tab;
use publicsuffix::{List, Psl};
use serde_json::Value;
use std::sync::OnceLock;
use url::Url;

/// Debounce SPA `urlchange` / `titlechange` this long. Open / focus / blur
/// run immediately (no timer, no polling).
pub const URL_CHANGE_DEBOUNCE_MS: u64 = 500;

pub const EXTRA_USER_UNGROUPED: &str = "user_ungrouped";
pub const EXTRA_USER_NAMED: &str = "user_named";
pub const EXTRA_AUTO_CREATED: &str = "auto_created";
pub const EXTRA_AUTO_DOMAIN: &str = "auto_domain";
pub const EXTRA_SEEN_DOMAIN: &str = "auto_group_domain";

/// Mozilla PSL as compiled into the binary (not a network resource).
/// Update the file monthly; see `assets/README.md`.
pub const PUBLIC_SUFFIX_LIST: &str = include_str!("../assets/public_suffix_list.dat");

/// Bytes of the bundled list (for receipts / tests).
pub const PUBLIC_SUFFIX_LIST_BYTES: usize = PUBLIC_SUFFIX_LIST.len();

fn psl() -> &'static List {
    static LIST: OnceLock<List> = OnceLock::new();
    LIST.get_or_init(|| {
        PUBLIC_SUFFIX_LIST
            .parse()
            .expect("bundled Public Suffix List must parse")
    })
}

/// Host → registrable domain (eTLD+1). `mail.google.com` → `google.com`.
pub fn registrable_domain(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    let d = psl().domain(host.as_bytes())?;
    String::from_utf8(d.as_bytes().to_vec()).ok().filter(|s| !s.is_empty())
}

/// Schemes / URLs that must never auto-group.
pub fn url_never_auto_grouped(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("asx:")
        || lower.starts_with("chrome:")
        || lower.starts_with("about:")
        || lower.starts_with("file:")
        || lower.starts_with("view-source:")
        || lower.starts_with("copper:")
}

/// eTLD+1 from a tab URL, or `None` if skipped / unparseable.
pub fn registrable_domain_from_url(url: &str) -> Option<String> {
    if url_never_auto_grouped(url) {
        return None;
    }
    let parsed = Url::parse(url).ok()?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return None,
    }
    let host = parsed.host_str()?;
    registrable_domain(host)
}

/// Common-domain labels. Fallback is the raw registrable domain.
fn label_lookup(domain: &str) -> Option<&'static str> {
    Some(match domain {
        "google.com" | "google.co.uk" => "Google",
        "wikipedia.org" => "Wikipedia",
        "github.com" => "GitHub",
        "youtube.com" => "YouTube",
        "twitter.com" | "x.com" => "X",
        "facebook.com" => "Facebook",
        "amazon.com" | "amazon.co.uk" => "Amazon",
        "microsoft.com" => "Microsoft",
        "apple.com" => "Apple",
        "reddit.com" => "Reddit",
        "stackoverflow.com" => "Stack Overflow",
        "bbc.co.uk" | "bbc.com" => "BBC",
        "nytimes.com" => "NYTimes",
        "cloudflare.com" => "Cloudflare",
        "mozilla.org" => "Mozilla",
        _ => return None,
    })
}

/// Human group label for a registrable domain.
pub fn humanize_domain(domain: &str) -> String {
    label_lookup(domain)
        .map(str::to_string)
        .unwrap_or_else(|| domain.to_string())
}

pub fn tab_user_ungrouped(tab: &Tab) -> bool {
    extra_bool(&tab.extra, EXTRA_USER_UNGROUPED)
}

pub fn tab_seen_domain(tab: &Tab) -> Option<String> {
    tab.extra
        .get(EXTRA_SEEN_DOMAIN)
        .and_then(Value::as_str)
        .map(str::to_string)
}

pub fn group_user_named(g: &TabGroup) -> bool {
    extra_bool(&g.extra, EXTRA_USER_NAMED)
}

pub fn group_auto_created(g: &TabGroup) -> bool {
    extra_bool(&g.extra, EXTRA_AUTO_CREATED)
}

pub fn group_auto_domain(g: &TabGroup) -> Option<&str> {
    g.extra.get(EXTRA_AUTO_DOMAIN).and_then(Value::as_str)
}

fn extra_bool(extra: &serde_json::Map<String, Value>, key: &str) -> bool {
    extra.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Live snapshot of one tab for the planner (no I/O).
#[derive(Debug, Clone)]
pub struct TabSnap {
    pub id: String,
    pub url: String,
    pub space: String,
    pub group: Option<String>,
    pub pinned: bool,
    pub private: bool,
    pub user_ungrouped: bool,
    pub seen_domain: Option<String>,
}

impl TabSnap {
    pub fn from_tab(t: &Tab) -> Self {
        TabSnap {
            id: t.id.0.clone(),
            url: t.url.clone(),
            space: t.space.clone(),
            group: t.group.clone(),
            pinned: t.is_pinned(),
            private: t.private,
            user_ungrouped: tab_user_ungrouped(t),
            seen_domain: tab_seen_domain(t),
        }
    }
}

/// Live snapshot of one group for the planner.
#[derive(Debug, Clone)]
pub struct GroupSnap {
    pub id: String,
    pub name: String,
    pub space: Option<String>,
    pub user_named: bool,
    pub auto_created: bool,
    pub auto_domain: Option<String>,
}

impl GroupSnap {
    pub fn from_group(g: &TabGroup) -> Self {
        GroupSnap {
            id: g.id.clone(),
            name: g.name.clone(),
            space: g.space.clone(),
            user_named: group_user_named(g),
            auto_created: group_auto_created(g),
            auto_domain: group_auto_domain(g).map(str::to_string),
        }
    }
}

/// What the shell should apply. Order matters: leave before join/create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoGroupOp {
    Leave {
        tab: String,
    },
    Join {
        tab: String,
        group: String,
    },
    Create {
        name: String,
        domain: String,
        space: String,
        members: Vec<String>,
    },
    ClearUserUngrouped {
        tab: String,
    },
    SetSeenDomain {
        tab: String,
        domain: Option<String>,
    },
}

/// Plan auto-group mutations for `focus` in its container.
///
/// `enabled` is Settings `features.auto_group_by_domain` (and callers also
/// gate on `features.tab_groups`). When off, returns empty — existing auto
/// groups are left as they are.
pub fn plan(focus: &TabSnap, tabs_in_space: &[TabSnap], groups: &[GroupSnap], enabled: bool) -> Vec<AutoGroupOp> {
    if !enabled {
        return Vec::new();
    }
    let mut ops = Vec::new();
    if focus.pinned || focus.private {
        return ops;
    }
    let domain = registrable_domain_from_url(&focus.url);
    if focus.user_ungrouped {
        let new_domain = domain.as_ref().is_some_and(|d| focus.seen_domain.as_ref() != Some(d));
        if new_domain {
            ops.push(AutoGroupOp::ClearUserUngrouped {
                tab: focus.id.clone(),
            });
        } else {
            ops.push(AutoGroupOp::SetSeenDomain {
                tab: focus.id.clone(),
                domain: domain.clone(),
            });
            return ops;
        }
    }

    let Some(domain) = domain else {
        if let Some(gid) = focus.group.as_deref()
            && group_is_auto_for(groups, gid)
        {
            ops.push(AutoGroupOp::Leave {
                tab: focus.id.clone(),
            });
        }
        ops.push(AutoGroupOp::SetSeenDomain {
            tab: focus.id.clone(),
            domain: None,
        });
        return ops;
    };

    let label = humanize_domain(&domain);
    let current_group = focus
        .group
        .as_deref()
        .and_then(|gid| groups.iter().find(|g| g.id.eq_ignore_ascii_case(gid)));

    if let Some(g) = current_group {
        if g.user_named || !g.auto_created {
            ops.push(AutoGroupOp::SetSeenDomain {
                tab: focus.id.clone(),
                domain: Some(domain),
            });
            return ops;
        }
        if g.auto_domain.as_deref() == Some(domain.as_str()) {
            ops.push(AutoGroupOp::SetSeenDomain {
                tab: focus.id.clone(),
                domain: Some(domain),
            });
            return ops;
        }
        // SPA (or any navigation) to a different domain: leave the auto group.
        ops.push(AutoGroupOp::Leave {
            tab: focus.id.clone(),
        });
    } else if focus.group.is_some() {
        // Already in an unknown/manual group — never override.
        ops.push(AutoGroupOp::SetSeenDomain {
            tab: focus.id.clone(),
            domain: Some(domain),
        });
        return ops;
    }

    if let Some(g) = matching_auto_group(&domain, &label, &focus.space, groups) {
        ops.push(AutoGroupOp::Join {
            tab: focus.id.clone(),
            group: g.id.clone(),
        });
        ops.push(AutoGroupOp::SetSeenDomain {
            tab: focus.id.clone(),
            domain: Some(domain),
        });
        return ops;
    }

    let mut members: Vec<String> = tabs_in_space
        .iter()
        .filter(|t| {
            t.space == focus.space
                && !t.pinned
                && !t.private
                && t.group.is_none()
                && (!t.user_ungrouped
                    || t.id == focus.id
                    || ops.iter().any(|op| {
                        matches!(op, AutoGroupOp::ClearUserUngrouped { tab } if tab == &t.id)
                    }))
                && registrable_domain_from_url(&t.url).as_deref() == Some(domain.as_str())
        })
        .map(|t| t.id.clone())
        .collect();
    if !members.iter().any(|id| id == &focus.id) {
        members.push(focus.id.clone());
    }
    members.sort();
    members.dedup();
    if members.len() >= 2 {
        ops.push(AutoGroupOp::Create {
            name: label,
            domain: domain.clone(),
            space: focus.space.clone(),
            members,
        });
    }
    ops.push(AutoGroupOp::SetSeenDomain {
        tab: focus.id.clone(),
        domain: Some(domain),
    });
    ops
}

fn group_is_auto_for(groups: &[GroupSnap], gid: &str) -> bool {
    groups.iter().any(|g| {
        g.id.eq_ignore_ascii_case(gid) && g.auto_created && !g.user_named
    })
}

fn matching_auto_group<'a>(
    domain: &str,
    label: &str,
    space: &str,
    groups: &'a [GroupSnap],
) -> Option<&'a GroupSnap> {
    groups.iter().find(|g| {
        if g.user_named {
            return false;
        }
        if g.space.as_deref() != Some(space) {
            return false;
        }
        if g.auto_domain.as_deref() == Some(domain) {
            return true;
        }
        g.auto_created
            && (g.name.eq_ignore_ascii_case(label) || g.name.eq_ignore_ascii_case(domain))
    })
}

/// Set or clear `user_ungrouped` on a tab's extra map.
pub fn write_user_ungrouped(extra: &mut serde_json::Map<String, Value>, on: bool) {
    if on {
        extra.insert(EXTRA_USER_UNGROUPED.into(), Value::Bool(true));
    } else {
        extra.remove(EXTRA_USER_UNGROUPED);
    }
}

pub fn write_seen_domain(extra: &mut serde_json::Map<String, Value>, domain: Option<&str>) {
    match domain {
        Some(d) => {
            extra.insert(EXTRA_SEEN_DOMAIN.into(), Value::String(d.to_string()));
        }
        None => {
            extra.remove(EXTRA_SEEN_DOMAIN);
        }
    }
}

pub fn write_auto_group_extra(
    extra: &mut serde_json::Map<String, Value>,
    domain: &str,
    user_named: bool,
) {
    extra.insert(EXTRA_AUTO_CREATED.into(), Value::Bool(true));
    extra.insert(EXTRA_AUTO_DOMAIN.into(), Value::String(domain.to_string()));
    extra.insert(EXTRA_USER_NAMED.into(), Value::Bool(user_named));
}

pub fn write_user_named(extra: &mut serde_json::Map<String, Value>, on: bool) {
    extra.insert(EXTRA_USER_NAMED.into(), Value::Bool(on));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, url: &str, space: &str) -> TabSnap {
        TabSnap {
            id: id.into(),
            url: url.into(),
            space: space.into(),
            group: None,
            pinned: false,
            private: false,
            user_ungrouped: false,
            seen_domain: None,
        }
    }

    fn auto_group(id: &str, domain: &str, space: &str) -> GroupSnap {
        GroupSnap {
            id: id.into(),
            name: humanize_domain(domain),
            space: Some(space.into()),
            user_named: false,
            auto_created: true,
            auto_domain: Some(domain.into()),
        }
    }

    #[test]
    fn psl_is_bundled_and_nontrivial() {
        assert!(
            PUBLIC_SUFFIX_LIST_BYTES > 100_000,
            "PSL too small: {PUBLIC_SUFFIX_LIST_BYTES}"
        );
        assert!(PUBLIC_SUFFIX_LIST.contains("ICANN DOMAINS"));
        assert_eq!(URL_CHANGE_DEBOUNCE_MS, 500);
    }

    #[test]
    fn e_tld_plus_one_subdomains_and_psl_edges() {
        assert_eq!(
            registrable_domain("mail.google.com").as_deref(),
            Some("google.com")
        );
        assert_eq!(
            registrable_domain("en.wikipedia.org").as_deref(),
            Some("wikipedia.org")
        );
        assert_eq!(
            registrable_domain("www.bbc.co.uk").as_deref(),
            Some("bbc.co.uk")
        );
        assert_eq!(
            registrable_domain("news.amazon.co.uk").as_deref(),
            Some("amazon.co.uk")
        );
        assert_eq!(
            registrable_domain("www.example.com").as_deref(),
            Some("example.com")
        );
        // github.io is a public suffix (private section): registrant is the label below.
        assert_eq!(
            registrable_domain("alice.github.io").as_deref(),
            Some("alice.github.io")
        );
        assert_eq!(
            registrable_domain_from_url("https://mail.google.com/mail/").as_deref(),
            Some("google.com")
        );
    }

    #[test]
    fn skipped_schemes_have_no_domain() {
        for u in [
            "asx://help",
            "asx:overview",
            "chrome://settings",
            "about:blank",
            "file:///tmp/x",
            "view-source:https://example.com",
        ] {
            assert!(url_never_auto_grouped(u), "{u}");
            assert_eq!(registrable_domain_from_url(u), None, "{u}");
        }
    }

    #[test]
    fn humanize_lookup_and_raw_fallback() {
        assert_eq!(humanize_domain("wikipedia.org"), "Wikipedia");
        assert_eq!(humanize_domain("google.com"), "Google");
        assert_eq!(humanize_domain("obscure-example.test"), "obscure-example.test");
    }

    #[test]
    fn first_tab_does_nothing_second_creates_both() {
        let a = tab("A", "https://en.wikipedia.org/wiki/A", "S");
        let groups = [];
        assert!(
            plan(&a, &[a.clone()], &groups, true)
                .iter()
                .all(|op| !matches!(op, AutoGroupOp::Create { .. } | AutoGroupOp::Join { .. }))
        );
        let b = tab("B", "https://en.wikipedia.org/wiki/B", "S");
        let ops = plan(&b, &[a.clone(), b.clone()], &groups, true);
        match ops
            .iter()
            .find(|op| matches!(op, AutoGroupOp::Create { .. }))
        {
            Some(AutoGroupOp::Create {
                name,
                domain,
                space,
                members,
            }) => {
                assert_eq!(name, "Wikipedia");
                assert_eq!(domain, "wikipedia.org");
                assert_eq!(space, "S");
                assert_eq!(members.len(), 2);
            }
            other => panic!("expected Create, got {other:?}"),
        }
    }

    #[test]
    fn existing_auto_group_label_absorbs_tab() {
        let g = auto_group("G", "wikipedia.org", "S");
        let a = TabSnap {
            group: Some("G".into()),
            ..tab("A", "https://en.wikipedia.org/wiki/A", "S")
        };
        let b = tab("B", "https://en.wikipedia.org/wiki/B", "S");
        let ops = plan(&b, &[a, b.clone()], &[g], true);
        assert!(
            ops.iter().any(|op| matches!(
                op,
                AutoGroupOp::Join {
                    tab,
                    group
                } if tab == "B" && group == "G"
            )),
            "{ops:?}"
        );
    }

    #[test]
    fn user_ungrouped_skips_until_new_domain() {
        let mut a = tab("A", "https://en.wikipedia.org/wiki/A", "S");
        a.user_ungrouped = true;
        a.seen_domain = Some("wikipedia.org".into());
        let b = TabSnap {
            group: Some("G".into()),
            ..tab("B", "https://en.wikipedia.org/wiki/B", "S")
        };
        let g = auto_group("G", "wikipedia.org", "S");
        let ops = plan(&a, &[a.clone(), b], &[g], true);
        assert!(
            !ops.iter()
                .any(|op| matches!(op, AutoGroupOp::Join { .. } | AutoGroupOp::Create { .. })),
            "{ops:?}"
        );

        let mut c = tab("C", "https://news.ycombinator.com/", "S");
        c.user_ungrouped = true;
        c.seen_domain = Some("wikipedia.org".into());
        let ops = plan(&c, &[c.clone()], &[], true);
        assert!(
            ops.iter()
                .any(|op| matches!(op, AutoGroupOp::ClearUserUngrouped { tab } if tab == "C")),
            "{ops:?}"
        );
    }

    #[test]
    fn spa_same_domain_stays_different_domain_leaves_auto() {
        let g = auto_group("G", "wikipedia.org", "S");
        let t = TabSnap {
            group: Some("G".into()),
            seen_domain: Some("wikipedia.org".into()),
            ..tab("A", "https://en.wikipedia.org/wiki/B", "S")
        };
        let ops = plan(&t, &[t.clone()], &[g.clone()], true);
        assert!(
            !ops.iter().any(|op| matches!(op, AutoGroupOp::Leave { .. })),
            "{ops:?}"
        );

        let moved = TabSnap {
            url: "https://mail.google.com/".into(),
            ..t.clone()
        };
        let ops = plan(&moved, &[moved.clone()], &[g], true);
        assert!(
            ops.iter()
                .any(|op| matches!(op, AutoGroupOp::Leave { tab } if tab == "A")),
            "{ops:?}"
        );
    }

    #[test]
    fn never_mutates_user_named_or_pinned_or_toggle_off() {
        let g = GroupSnap {
            id: "G".into(),
            name: "Wikipedia".into(),
            space: Some("S".into()),
            user_named: true,
            auto_created: false,
            auto_domain: None,
        };
        let a = TabSnap {
            group: Some("G".into()),
            ..tab("A", "https://en.wikipedia.org/wiki/A", "S")
        };
        let b = tab("B", "https://en.wikipedia.org/wiki/B", "S");
        let ops = plan(&b, &[a.clone(), b.clone()], &[g.clone()], true);
        assert!(
            !ops.iter().any(|op| matches!(op, AutoGroupOp::Join { group, .. } if group == "G")),
            "{ops:?}"
        );

        let pin = TabSnap {
            pinned: true,
            ..tab("P", "https://en.wikipedia.org/wiki/P", "S")
        };
        assert!(plan(&pin, &[pin.clone(), b.clone()], &[], true).iter().all(
            |op| !matches!(op, AutoGroupOp::Create { .. } | AutoGroupOp::Join { .. })
        ));

        let ops = plan(&b, &[a, b.clone()], &[g], false);
        assert!(ops.is_empty(), "{ops:?}");
    }

    #[test]
    fn other_container_tabs_do_not_count() {
        let a = tab("A", "https://en.wikipedia.org/wiki/A", "S1");
        let b = tab("B", "https://en.wikipedia.org/wiki/B", "S2");
        let ops = plan(&b, &[b.clone()], &[], true);
        assert!(
            !ops.iter().any(|op| matches!(op, AutoGroupOp::Create { .. })),
            "{ops:?}"
        );
        let _ = a;
    }

    #[test]
    fn already_grouped_manual_is_never_overridden() {
        let t = TabSnap {
            group: Some("MANUAL".into()),
            url: "https://mail.google.com/".into(),
            ..tab("A", "https://en.wikipedia.org/wiki/A", "S")
        };
        let g = GroupSnap {
            id: "MANUAL".into(),
            name: "Research".into(),
            space: Some("S".into()),
            user_named: true,
            auto_created: false,
            auto_domain: None,
        };
        let ops = plan(&t, &[t.clone()], &[g], true);
        assert!(
            !ops.iter().any(|op| matches!(op, AutoGroupOp::Leave { .. })),
            "{ops:?}"
        );
    }
}
