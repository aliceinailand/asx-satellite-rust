//! `browser_groups`: tab groups as `groups.json` keeps them (Mac:
//! `Fork/Groups.swift`), membership on each tab (`Tab::group`, saved in the
//! session). The file and the membership round-trip with the Mac's; the
//! column draws them as folders ([`crate::folders`], [`crate::sidedrop`]).

use crate::Platform;
use crate::folders::{MARK, below};
use crate::shell::Shell;
use copper_core::TabId;
use copper_core::groups::{GroupsFile, TabGroup};
use copper_mcp::GroupInfo;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::SystemTime;

fn load<P: Platform>(shell: &Shell<P>) -> GroupsFile {
    shell
        .store()
        .load::<GroupsFile>()
        .map(|l| l.value)
        .unwrap_or_default()
}

/// Cached groups list (file mtime + groups). Module-level so assign/dissolve
/// can invalidate it when they write `groups.json`.
type AllCache = (Option<SystemTime>, Vec<TabGroup>);

thread_local! {
    static ALL: RefCell<Option<AllCache>> = const { RefCell::new(None) };
}

/// Every group in `groups.json`, read again only when the file changed.
pub fn all<P: Platform>(shell: &Shell<P>) -> Vec<TabGroup> {
    let path = shell.store().path(copper_core::DataFile::Groups);
    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if let Some(hit) = ALL.with(|a| {
        a.borrow()
            .as_ref()
            .filter(|(at, _)| at.is_some() && *at == stamp)
            .map(|(_, g)| g.clone())
    }) {
        return hit;
    }
    let groups = load(shell).groups;
    ALL.with(|a| *a.borrow_mut() = Some((stamp, groups.clone())));
    groups
}

/// Open a folder or shut it (each device's own; never synced).
pub fn toggle<P: Platform>(shell: &Shell<P>, id: &str) {
    let mut file = load(shell);
    let Some(g) = file
        .groups
        .iter_mut()
        .find(|g| g.id.eq_ignore_ascii_case(id))
    else {
        return;
    };
    g.collapsed = !g.collapsed;
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
}

/// `groups.json`'s names, and the file's modification time they are from.
type Names = (Option<SystemTime>, HashMap<String, String>);

thread_local! {
    /// Cached: the tab list asks several times per tool call.
    static NAMES: RefCell<Option<Names>> = const { RefCell::new(None) };
}

/// Group id → name.
pub fn names<P: Platform>(shell: &Shell<P>) -> HashMap<String, String> {
    let path = shell.store().path(copper_core::DataFile::Groups);
    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if let Some(names) = NAMES.with(|n| {
        n.borrow()
            .as_ref()
            .filter(|(at, _)| *at == stamp)
            .map(|(_, names)| names.clone())
    }) {
        return names;
    }
    let names: HashMap<String, String> = load(shell)
        .groups
        .into_iter()
        .map(|g| (g.id, g.name))
        .collect();
    NAMES.with(|n| *n.borrow_mut() = Some((stamp, names.clone())));
    names
}

/// Every group with the titles of its tabs, in the order the window has them.
pub fn list<P: Platform>(shell: &Shell<P>) -> Vec<GroupInfo> {
    let file = load(shell);
    let browser = shell.browser();
    let mut order: Vec<&copper_core::Tab> = browser.visible();
    let shown: Vec<TabId> = order.iter().map(|t| t.id.clone()).collect();
    order.extend(browser.all_tabs().filter(|t| !shown.contains(&t.id)));
    file.groups
        .iter()
        .map(|g| GroupInfo {
            name: g.name.clone(),
            members: order
                .iter()
                .filter(|t| t.group.as_deref() == Some(g.id.as_str()))
                .map(|t| t.label())
                .collect(),
        })
        .collect()
}

/// Universe-purple hue for new ASX groups (Style Guide v2 · Indigo ≈ `#7C3AED`).
const ASX_GROUP_HUE: f64 = 0.73;

/// Where a tab drop lands on another tab or the group label.
/// BrowserOS / Chrome: drop on the group title joins; drop before the
/// leader leaves the group; drop on a member joins; drop on an ungrouped
/// tab leaves the group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabDropHit {
    Before,
    After,
    IntoLabel,
}

/// Group membership after dropping onto `target` (None = ungrouped).
pub fn group_after_tab_drop(
    target_group: Option<&str>,
    target_is_leader: bool,
    hit: TabDropHit,
) -> Option<String> {
    match hit {
        TabDropHit::IntoLabel => target_group.map(str::to_string),
        TabDropHit::Before if target_is_leader => None,
        _ => target_group.map(str::to_string),
    }
}

/// Unique display name among existing groups (case-insensitive).
/// Empty / whitespace becomes `"Group"`.
pub fn unique_group_name(existing: &[TabGroup], wanted: &str) -> String {
    let base = wanted.trim();
    let base = if base.is_empty() { "Group" } else { base };
    let mut name = base.to_string();
    let mut n = 2u32;
    while existing
        .iter()
        .any(|g| g.name.eq_ignore_ascii_case(&name))
    {
        name = format!("{base} ({n})");
        n += 1;
    }
    name
}

/// BrowserOS `createTabGroup` takes explicit tab ids (the selection).
/// Satellite has no multi-select; Establish Group uses every **groupable**
/// tab in the leader's container. Groupable = not pinned, not private.
/// The establishing tab is first (group parent).
pub fn members_for_establish(leader: &TabId, row: &[(TabId, bool)]) -> Vec<TabId> {
    let mut others = Vec::new();
    let mut leader_ok = false;
    for (id, groupable) in row {
        if !*groupable {
            continue;
        }
        if id == leader {
            leader_ok = true;
        } else {
            others.push(id.clone());
        }
    }
    if !leader_ok {
        return Vec::new();
    }
    let mut members = vec![leader.clone()];
    members.extend(others);
    members
}

/// Groupable tab ids in the leader's container, leader first.
pub fn groupable_ids_for_leader<P: Platform>(shell: &Shell<P>, leader: &TabId) -> Vec<TabId> {
    let b = shell.browser();
    let Some(tab) = b.tab(leader) else {
        return Vec::new();
    };
    if tab.private || tab.is_pinned() {
        return Vec::new();
    }
    let row: Vec<(TabId, bool)> = b
        .row(&tab.space)
        .iter()
        .map(|t| (t.id.clone(), !t.private && !t.is_pinned()))
        .collect();
    members_for_establish(leader, &row)
}

/// Suggested name for the Establish Group field (active tab title, else `"Group"`).
pub fn default_establish_name<P: Platform>(shell: &Shell<P>, id: &TabId) -> String {
    shell
        .browser()
        .tab(id)
        .map(|t| {
            let l = t.label();
            if l.trim().is_empty() {
                "Group".into()
            } else {
                l
            }
        })
        .unwrap_or_else(|| "Group".into())
}

/// Create a new group (fresh UUID) named `name` and file `members` under it.
/// Returns the group id. Empty member list is a no-op.
pub fn create_named_group<P: Platform>(
    shell: &Shell<P>,
    name: &str,
    members: &[TabId],
) -> Option<String> {
    if members.is_empty() {
        return None;
    }
    let mut file = load(shell);
    let name = unique_group_name(&file.groups, name);
    let mut g = TabGroup::new(name, Some(ASX_GROUP_HUE));
    copper_core::auto_group::write_user_named(&mut g.extra, true);
    if let Some(first) = members.first()
        && let Some(space) = shell.browser().tab(first).map(|t| t.space.clone())
    {
        g.space = Some(space);
    }
    let gid = g.id.clone();
    file.groups.push(g);
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return None;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
    shell.with_browser(|b| {
        for id in members {
            b.set_group(id, Some(&gid));
        }
    });
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
    Some(gid)
}

/// Put the tab in the group called `name` (any case), made if new with
/// ASX purple (Style Guide), as the Mac does with rotating hues.
pub fn assign<P: Platform>(shell: &Shell<P>, id: &TabId, name: &str) {
    let clean = name.trim();
    if clean.is_empty() {
        return;
    }
    let mut file = load(shell);
    let wanted = clean.to_lowercase();
    let gid = match file
        .groups
        .iter_mut()
        .find(|g| g.name.to_lowercase() == wanted)
    {
        Some(g) => {
            g.collapsed = false;
            g.id.clone()
        }
        None => {
            let mut g = TabGroup::new(clean, Some(ASX_GROUP_HUE));
            copper_core::auto_group::write_user_named(&mut g.extra, true);
            let gid = g.id.clone();
            file.groups.push(g);
            gid
        }
    };
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
    shell.with_browser(|b| b.set_group(id, Some(&gid)));
    // Belt: group chrome needs a full tab rebuild (also covered by RowChanged
    // from set_group → flush). Keep explicit refresh for assign paths that
    // change groups.json without a browser event (none today).
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
}

/// Establish a group from this tab without a UI prompt: unique name from the
/// tab title; **all groupable tabs in the container** sit under the label.
/// GTK callers should prompt with [`default_establish_name`] then
/// [`establish_named`].
pub fn establish<P: Platform>(shell: &Shell<P>, id: &TabId) {
    let name = default_establish_name(shell, id);
    let _ = establish_named(shell, id, &name);
}

/// Create a named group (UUID) and file groupable tabs in the leader's
/// container under that label. Leader becomes group parent.
pub fn establish_named<P: Platform>(shell: &Shell<P>, id: &TabId, name: &str) -> Option<String> {
    let members = groupable_ids_for_leader(shell, id);
    let gid = create_named_group(shell, name, &members)?;
    let _ = make_parent(shell, id);
    Some(gid)
}

/// Put the tab in an existing group by id (expands the folder).
pub fn assign_id<P: Platform>(shell: &Shell<P>, id: &TabId, gid: &str) {
    let mut file = load(shell);
    let Some(g) = file
        .groups
        .iter_mut()
        .find(|g| g.id.eq_ignore_ascii_case(gid))
    else {
        return;
    };
    g.collapsed = false;
    let gid = g.id.clone();
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
    shell.with_browser(|b| b.set_group(id, Some(&gid)));
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
}

/// Mark a group as user-named so auto-grouping never mutates it again.
pub fn mark_user_named<P: Platform>(shell: &Shell<P>, gid: &str) {
    let mut file = load(shell);
    let Some(g) = file
        .groups
        .iter_mut()
        .find(|g| g.id.eq_ignore_ascii_case(gid))
    else {
        return;
    };
    copper_core::auto_group::write_user_named(&mut g.extra, true);
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
}

/// Rename a group (manual). Auto-grouping stops touching it.
pub fn rename<P: Platform>(shell: &Shell<P>, gid: &str, name: &str) {
    let clean = name.trim();
    if clean.is_empty() {
        return;
    }
    let mut file = load(shell);
    if !file.groups.iter().any(|g| g.id.eq_ignore_ascii_case(gid)) {
        return;
    }
    let others: Vec<TabGroup> = file
        .groups
        .iter()
        .filter(|x| !x.id.eq_ignore_ascii_case(gid))
        .cloned()
        .collect();
    let name = unique_group_name(&others, clean);
    let Some(g) = file
        .groups
        .iter_mut()
        .find(|g| g.id.eq_ignore_ascii_case(gid))
    else {
        return;
    };
    g.name = name;
    copper_core::auto_group::write_user_named(&mut g.extra, true);
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
}

/// Create an auto-domain group (not user-named) and file `members` under it.
pub fn create_auto_domain_group<P: Platform>(
    shell: &Shell<P>,
    name: &str,
    domain: &str,
    space: &str,
    members: &[TabId],
) -> Option<String> {
    if members.is_empty() {
        return None;
    }
    let mut file = load(shell);
    let name = unique_group_name(&file.groups, name);
    let mut g = TabGroup::new(name, Some(ASX_GROUP_HUE));
    g.space = Some(space.to_string());
    copper_core::auto_group::write_auto_group_extra(&mut g.extra, domain, false);
    let gid = g.id.clone();
    file.groups.push(g);
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return None;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
    shell.with_browser(|b| {
        for id in members {
            b.set_group(id, Some(&gid));
        }
    });
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
    Some(gid)
}

/// Dissolve a group: every member becomes a standalone tab; folder removed.
/// Tabs are not closed.
pub fn dissolve<P: Platform>(shell: &Shell<P>, gid: &str) {
    let gid_owned = {
        let file = load(shell);
        file.groups
            .iter()
            .find(|g| g.id.eq_ignore_ascii_case(gid))
            .map(|g| g.id.clone())
    };
    let Some(gid) = gid_owned else { return };
    shell.with_browser(|b| {
        let members: Vec<TabId> = b
            .all_tabs()
            .filter(|t| t.group.as_deref() == Some(gid.as_str()))
            .map(|t| t.id.clone())
            .collect();
        for id in members {
            b.set_group(&id, None);
        }
    });
    let mut file = load(shell);
    file.groups
        .retain(|g| !g.id.eq_ignore_ascii_case(&gid));
    if let Err(e) = shell.store().save(&file) {
        tracing::warn!(error = %e, "could not write groups.json");
        return;
    }
    NAMES.with(|n| n.borrow_mut().take());
    ALL.with(|a| a.borrow_mut().take());
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
}

/// Take the tab out of its group.
pub fn remove<P: Platform>(shell: &Shell<P>, id: &TabId) {
    let old = shell.browser().tab(id).and_then(|t| t.group.clone());
    crate::agents::auto_group::on_manual_membership(shell, id, old.as_deref(), None);
    shell.with_browser(|b| b.set_group(id, None));
    // with_browser already flushes RowChanged from set_group; explicit refresh
    // keeps column/topbar group chrome in sync if flush was coalesced.
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
}

/// Make `id` the group parent: first member in row order for its group.
/// Prior parent is demoted to a child but **stays in the group**.
/// No-op if the tab is not grouped or already first.
pub fn make_parent<P: Platform>(shell: &Shell<P>, id: &TabId) -> bool {
    let (gid, target_index) = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else {
            return false;
        };
        let Some(gid) = tab.group.clone() else {
            return false;
        };
        let row = b.row(&tab.space);
        let Some(first_pos) = row.iter().position(|t| {
            t.group
                .as_deref()
                .is_some_and(|g| g.eq_ignore_ascii_case(&gid))
        }) else {
            return false;
        };
        if row.get(first_pos).is_some_and(|t| t.id == *id) {
            return false;
        }
        (gid, first_pos)
    };
    let _ = gid;
    shell.with_browser(|b| {
        b.move_tab(id, target_index);
    });
    crate::view::ShellView::refresh(
        shell.view(),
        shell,
        &crate::view::Refresh {
            tabs: true,
            ..Default::default()
        },
    );
    true
}

/// Remove from Folder (`Groups.takeOut`): out of every folder, onto the
/// line just under the outermost one it was in, in its own block. Left
/// where it stood, it would split that folder in two around it.
pub fn take_out<P: Platform>(shell: &Shell<P>, id: &TabId) {
    let groups = all(shell);
    let name = |g: Option<&str>| {
        g.and_then(|g| groups.iter().find(|x| x.id.eq_ignore_ascii_case(g)))
            .map(|x| x.name.as_str())
    };
    let to = {
        let b = shell.browser();
        let Some(tab) = b.tab(id) else { return };
        let row = b.row(&tab.space);
        let filed: Vec<(bool, Option<&str>)> = row
            .iter()
            .map(|t| (t.saved, name(t.group.as_deref())))
            .collect();
        row.iter()
            .position(|t| t.id == *id)
            .and_then(|here| under_folder(&filed, here))
    };
    shell.with_browser(|b| {
        b.set_group(id, None);
        if let Some(to) = to {
            b.move_tab(id, to);
        }
    });
}

/// Where Remove from Folder moves row `here` of `row` (each tab's block
/// and folder name): onto the last place of the outermost folder it is in,
/// in its block, when that is further down.
fn under_folder(row: &[(bool, Option<&str>)], here: usize) -> Option<usize> {
    let (saved, Some(name)) = row[here] else {
        return None;
    };
    let root = name.split(MARK).next().unwrap_or(name);
    row.iter()
        .rposition(|(s, n)| *s == saved && n.is_some_and(|n| n == root || below(n, root)))
        .filter(|last| *last > here)
}

/// Is a tab filed in `group` in `folder`, or in a folder inside it?
pub fn in_folder(groups: &[TabGroup], group: Option<&str>, folder: &str) -> bool {
    let name = |id: &str| {
        groups
            .iter()
            .find(|g| g.id.eq_ignore_ascii_case(id))
            .map(|g| g.name.as_str())
    };
    let Some(mine) = group else { return false };
    mine.eq_ignore_ascii_case(folder)
        || matches!((name(mine), name(folder)), (Some(a), Some(b)) if below(a, b))
}

/// The folders as Copper Cloud carries them (`CloudDocs.Folder`): every
/// group but whether it is open.
pub fn folders<P: Platform>(shell: &Shell<P>) -> Vec<copper_core::cloud::CloudFolder> {
    load(shell)
        .groups
        .into_iter()
        .map(|g| copper_core::cloud::CloudFolder {
            id: g.id,
            name: g.name,
            hue: g.hue,
            space: g.space,
            slot: g.slot,
            extra: Default::default(),
        })
        .collect()
}

/// Another device's folders (`Groups.cloudAdopt`): each added or edited by
/// id, those `removed` taken away (their tabs stay, unfiled), folders only
/// this device has kept after. A folder new here arrives shut, as the Mac's
/// imported ones are; open or shut otherwise stays as it was here.
pub fn adopt<P: Platform>(
    shell: &Shell<P>,
    folders: &[copper_core::cloud::CloudFolder],
    removed: &[String],
) {
    let mut file = load(shell);
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let gone = |id: &str| removed.iter().any(|r| same(r, id));
    let mut next: Vec<TabGroup> = folders
        .iter()
        .map(|f| {
            let mut g = file
                .groups
                .iter()
                .find(|g| same(&g.id, &f.id))
                .cloned()
                .unwrap_or_else(|| TabGroup {
                    id: f.id.clone(),
                    collapsed: true,
                    ..Default::default()
                });
            g.name = f.name.clone();
            g.hue = f.hue;
            g.space = f.space.clone();
            g.slot = f.slot;
            g
        })
        .collect();
    next.extend(
        file.groups
            .iter()
            .filter(|g| !gone(&g.id) && !folders.iter().any(|f| same(&f.id, &g.id)))
            .cloned(),
    );
    if next != file.groups {
        file.groups = next;
        if let Err(e) = shell.store().save(&file) {
            tracing::warn!(error = %e, "could not write groups.json");
            return;
        }
        NAMES.with(|n| n.borrow_mut().take());
        ALL.with(|a| a.borrow_mut().take());
    }
    if !removed.is_empty() {
        let filed: Vec<TabId> = shell
            .browser()
            .all_tabs()
            .filter(|t| t.group.as_deref().is_some_and(gone))
            .map(|t| t.id.clone())
            .collect();
        shell.with_browser(|b| {
            for id in &filed {
                b.set_group(id, None);
            }
        });
    }
    crate::view::ShellView::refresh(shell.view(), shell, &crate::view::Refresh::spaces());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taken_out_it_goes_under_the_outermost_folder_in_its_block() {
        let w = Some("Work");
        let docs = Some("Work › Docs");
        // a, then Work: b, Work › Docs: c, Work: d; Today: e in Work.
        let row = [(true, None), (true, w), (true, docs), (true, w), (false, w)];
        // c, in the inner folder, goes under d: out of both.
        assert_eq!(under_folder(&row, 2), Some(3));
        // d is already the folder's last: it stays.
        assert_eq!(under_folder(&row, 3), None);
        // e's Work in Today is its own run.
        assert_eq!(under_folder(&row, 4), None);
        // A loose tab has no folder to leave.
        assert_eq!(under_folder(&row, 0), None);
    }

    #[test]
    fn group_after_tab_drop_join_and_leave() {
        assert_eq!(
            group_after_tab_drop(Some("G"), true, TabDropHit::IntoLabel).as_deref(),
            Some("G")
        );
        assert_eq!(
            group_after_tab_drop(Some("G"), true, TabDropHit::Before),
            None,
            "pull off before the group label"
        );
        assert_eq!(
            group_after_tab_drop(Some("G"), true, TabDropHit::After).as_deref(),
            Some("G")
        );
        assert_eq!(
            group_after_tab_drop(Some("G"), false, TabDropHit::Before).as_deref(),
            Some("G"),
            "drop on a child still joins"
        );
        assert_eq!(group_after_tab_drop(None, false, TabDropHit::After), None);
        assert_eq!(group_after_tab_drop(None, false, TabDropHit::IntoLabel), None);
    }

    #[test]
    fn unique_group_name_empty_and_collision() {
        let existing = [
            TabGroup {
                id: "A".into(),
                name: "Research".into(),
                ..Default::default()
            },
            TabGroup {
                id: "B".into(),
                name: "Research (2)".into(),
                ..Default::default()
            },
        ];
        assert_eq!(unique_group_name(&[], "  "), "Group");
        assert_eq!(unique_group_name(&existing, "research"), "research (3)");
        assert_eq!(unique_group_name(&existing, "Case"), "Case");
    }

    #[test]
    fn establish_members_leader_first_skips_ungroupable() {
        let leader = TabId("L".into());
        let a = TabId("A".into());
        let pin = TabId("P".into());
        let b = TabId("B".into());
        let row = [
            (a.clone(), true),
            (leader.clone(), true),
            (pin, false),
            (b.clone(), true),
        ];
        assert_eq!(
            members_for_establish(&leader, &row),
            vec![leader.clone(), a, b]
        );
        assert!(members_for_establish(&TabId("missing".into()), &row).is_empty());
        let only_pin = [(leader.clone(), false)];
        assert!(members_for_establish(&leader, &only_pin).is_empty());
    }

    #[test]
    fn in_a_folder_or_one_inside_it() {
        let groups = [
            TabGroup {
                id: "W".into(),
                name: "Work".into(),
                ..Default::default()
            },
            TabGroup {
                id: "D".into(),
                name: "Work › Docs".into(),
                ..Default::default()
            },
        ];
        assert!(in_folder(&groups, Some("d"), "W"));
        assert!(in_folder(&groups, Some("W"), "w"));
        assert!(!in_folder(&groups, Some("W"), "D"));
        assert!(!in_folder(&groups, None, "W"));
    }
}
