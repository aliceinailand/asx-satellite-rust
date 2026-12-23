//! Native Auto-Group by Domain (no extension). Hooks tab open, focus,
//! blur, and debounced URL/title changes. Planner lives in
//! [`copper_core::auto_group`].

use super::groups;
use crate::Platform;
use crate::main_loop::{self, MainLoop, Task};
use crate::shell::{Shell, WeakShell};
use copper_core::auto_group::{
    self, AutoGroupOp, GroupSnap, TabSnap, URL_CHANGE_DEBOUNCE_MS, tab_user_ungrouped,
    write_seen_domain, write_user_ungrouped,
};
use copper_core::browser::BrowserEvent;
use copper_core::settings::keys;
use copper_core::{Tab, TabId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

thread_local! {
    static LAST_SELECTED: RefCell<Option<TabId>> = const { RefCell::new(None) };
    static LAST_SIG: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static PENDING: RefCell<HashMap<String, Task>> = RefCell::new(HashMap::new());
}

fn feature_on<P: Platform>(shell: &Shell<P>, key: &str, default: bool) -> bool {
    if let Some(nested) = shell.settings().get("features")
        && let Some(obj) = nested.as_object()
    {
        let short = key.strip_prefix("features.").unwrap_or(key);
        if let Some(v) = obj.get(short) {
            return match v {
                serde_json::Value::Bool(b) => *b,
                serde_json::Value::String(s) => s == "true",
                _ => default,
            };
        }
    }
    shell.settings().bool_or(key, default)
}

fn enabled<P: Platform>(shell: &Shell<P>) -> bool {
    feature_on(shell, keys::FEATURE_TAB_GROUPS, true)
        && feature_on(shell, keys::FEATURE_AUTO_GROUP_BY_DOMAIN, true)
}

fn sig(t: &Tab) -> String {
    format!("{}\n{}", t.url, t.title)
}

/// Browser events: open / select (focus+blur) immediately; URL/title after
/// [`URL_CHANGE_DEBOUNCE_MS`].
pub fn on_browser_event<P: Platform>(shell: &Shell<P>, event: &BrowserEvent) {
    match event {
        BrowserEvent::TabOpened(id) => {
            if let Some(s) = shell.browser().tab(id).map(sig) {
                LAST_SIG.with(|m| {
                    m.borrow_mut().insert(id.0.clone(), s);
                });
            }
            if enabled(shell) {
                apply_for(shell, id);
            }
        }
        BrowserEvent::Selected(id) => {
            let prev = LAST_SELECTED.with(|c| c.replace(id.clone()));
            if !enabled(shell) {
                return;
            }
            if let Some(prev) = prev
                && Some(&prev) != id.as_ref()
            {
                apply_for(shell, &prev);
            }
            if let Some(id) = id {
                apply_for(shell, id);
            }
        }
        BrowserEvent::TabChanged(id) => {
            let Some(next) = shell.browser().tab(id).map(sig) else {
                return;
            };
            let changed = LAST_SIG.with(|m| {
                let mut m = m.borrow_mut();
                match m.get(&id.0) {
                    Some(old) if old == &next => false,
                    _ => {
                        m.insert(id.0.clone(), next);
                        true
                    }
                }
            });
            if changed && enabled(shell) {
                debounce(shell, id);
            }
        }
        BrowserEvent::TabClosed(id) => {
            LAST_SIG.with(|m| {
                m.borrow_mut().remove(&id.0);
            });
            PENDING.with(|p| {
                if let Some(task) = p.borrow_mut().remove(&id.0) {
                    task.abort();
                }
            });
            LAST_SELECTED.with(|c| {
                if c.borrow().as_ref() == Some(id) {
                    *c.borrow_mut() = None;
                }
            });
        }
        _ => {}
    }
}

fn debounce<P: Platform>(shell: &Shell<P>, id: &TabId) {
    let weak: WeakShell<P> = shell.downgrade();
    let tab = id.clone();
    let task = main_loop::spawn::<P::Loop>(async move {
        P::Loop::sleep(Duration::from_millis(URL_CHANGE_DEBOUNCE_MS)).await;
        let Some(s) = weak.upgrade() else { return };
        PENDING.with(|p| {
            p.borrow_mut().remove(&tab.0);
        });
        if enabled(&s) {
            apply_for(&s, &tab);
        }
    });
    PENDING.with(|p| {
        if let Some(old) = p.borrow_mut().insert(id.0.clone(), task) {
            old.abort();
        }
    });
}

fn apply_for<P: Platform>(shell: &Shell<P>, id: &TabId) {
    let (focus, peers) = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else { return };
        let focus = TabSnap::from_tab(tab);
        let peers: Vec<TabSnap> = b
            .row(&focus.space)
            .into_iter()
            .map(TabSnap::from_tab)
            .collect();
        (focus, peers)
    };
    let groups: Vec<GroupSnap> = groups::all(shell)
        .iter()
        .map(GroupSnap::from_group)
        .collect();
    let ignore = shell.settings().autogroup_ignore_domains();
    let ops = auto_group::plan(&focus, &peers, &groups, true, &ignore);
    apply_ops(shell, ops);
}

/// Re-run the planner for every tab (ignore-list edits).
pub fn replan_all<P: Platform>(shell: &Shell<P>) {
    if !enabled(shell) {
        return;
    }
    let ids: Vec<TabId> = shell
        .browser()
        .all_tabs()
        .map(|t| t.id.clone())
        .collect();
    for id in ids {
        apply_for(shell, &id);
    }
}

fn apply_ops<P: Platform>(shell: &Shell<P>, ops: Vec<AutoGroupOp>) {
    for op in ops {
        match op {
            AutoGroupOp::Leave { tab } => {
                // Planner leave (SPA / skipped URL) — not a user drag-out.
                shell.with_browser(|b| {
                    b.set_group(&TabId(tab), None);
                });
            }
            AutoGroupOp::Join { tab, group } => {
                groups::assign_id(shell, &TabId(tab), &group);
            }
            AutoGroupOp::Create {
                name,
                domain,
                space,
                members,
            } => {
                let ids: Vec<TabId> = members.into_iter().map(TabId).collect();
                let _ = groups::create_auto_domain_group(shell, &name, &domain, &space, &ids);
            }
            AutoGroupOp::ClearUserUngrouped { tab } => {
                shell.with_browser(|b| {
                    b.update_tab(&TabId(tab), |t| write_user_ungrouped(&mut t.extra, false));
                });
            }
            AutoGroupOp::SetSeenDomain { tab, domain } => {
                shell.with_browser(|b| {
                    b.update_tab(&TabId(tab), |t| {
                        write_seen_domain(&mut t.extra, domain.as_deref());
                    });
                });
            }
        }
    }
}

/// Drag out of an auto-created group: sticky ungrouped until a new domain
/// or a manual re-group. Drag into a group: treat as manual membership.
pub fn on_manual_membership<P: Platform>(
    shell: &Shell<P>,
    id: &TabId,
    old_group: Option<&str>,
    new_group: Option<&str>,
) {
    if old_group == new_group {
        return;
    }
    if new_group.is_some() {
        shell.with_browser(|b| {
            b.update_tab(id, |t| write_user_ungrouped(&mut t.extra, false));
        });
        return;
    }
    let Some(old) = old_group else { return };
    let auto = groups::all(shell).iter().any(|g| {
        g.id.eq_ignore_ascii_case(old)
            && auto_group::group_auto_created(g)
            && !auto_group::group_user_named(g)
    });
    if auto {
        shell.with_browser(|b| {
            b.update_tab(id, |t| write_user_ungrouped(&mut t.extra, true));
        });
    }
}

/// Whether this tab is marked sticky-ungrouped (tests / chrome).
pub fn is_user_ungrouped<P: Platform>(shell: &Shell<P>, id: &TabId) -> bool {
    shell
        .browser()
        .tab(id)
        .is_some_and(tab_user_ungrouped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounce_is_five_hundred_ms_not_a_poll() {
        assert_eq!(URL_CHANGE_DEBOUNCE_MS, 500);
    }
}
