//! Multi-agent LLM registry → `~/.config/copper/agents.json`.
//!
//! Source of truth for Ctrl+E / Alison chat endpoint + model. Changes sync
//! into `intelligence.json` so copper-shell-core chat and MCP intelligence
//! keep using the same router without rewriting the wire path.
//!
//! API keys are never stored here — only optional env var *names*.

use crate::shell::Shell;
use copper_core::intelligence::IntelligenceKeys;
use libadwaita as adw;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const FILE_NAME: &str = "agents.json";
/// Alison Scorpion primary. Cannot be removed.
const DEFAULT_ID: &str = "asx";
const DEFAULT_NAME: &str = "Alison Scorpion";
const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:11434";
const DEFAULT_MODEL: &str = "qwen3:8b";
const DEFAULT_CONTEXT: u32 = 32768;
const REACH_TIMEOUT: Duration = Duration::from_millis(400);

thread_local! {
    static LIVE: RefCell<Option<Rc<RefCell<AgentRegistry>>>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentType {
    Ollama,
    #[serde(rename = "openai-compat")]
    OpenAICompat,
}

impl AgentType {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentType::Ollama => "Ollama",
            AgentType::OpenAICompat => "OpenAI",
        }
    }

    pub fn wire(self) -> &'static str {
        match self {
            AgentType::Ollama => "ollama",
            AgentType::OpenAICompat => "openai-compat",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentEntry {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub agent_type: AgentType,
    pub endpoint: String,
    pub model: String,
    #[serde(default = "default_context")]
    pub context: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    /// Primary Alison Scorpion entry. Removal is refused.
    #[serde(default)]
    pub locked: bool,
}

fn default_context() -> u32 {
    DEFAULT_CONTEXT
}
fn default_true() -> bool {
    true
}

fn primary_entry() -> AgentEntry {
    AgentEntry {
        id: DEFAULT_ID.into(),
        name: DEFAULT_NAME.into(),
        agent_type: AgentType::Ollama,
        endpoint: crate::features::asx_ai_routing::chat_endpoint(),
        model: crate::features::asx_ai_routing::chat_model(),
        context: DEFAULT_CONTEXT,
        enabled: true,
        api_key_env: None,
        locked: true,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentRegistry {
    pub default: String,
    pub agents: Vec<AgentEntry>,
}

impl AgentRegistry {
    pub fn default_qwen() -> Self {
        Self::default_primary()
    }

    pub fn default_primary() -> Self {
        Self {
            default: DEFAULT_ID.into(),
            agents: vec![primary_entry()],
        }
    }

    /// Keep Alison Scorpion present and locked. If the saved default is the
    /// smol classifier, chat moves to the primary voice model.
    pub fn ensure_primary(&mut self) -> bool {
        let mut changed = false;
        if let Some(primary) = self.get_mut(DEFAULT_ID) {
            if !primary.locked {
                primary.locked = true;
                changed = true;
            }
            if primary.name != DEFAULT_NAME {
                primary.name = DEFAULT_NAME.into();
                changed = true;
            }
            let endpoint = crate::features::asx_ai_routing::chat_endpoint();
            if primary.endpoint != endpoint {
                primary.endpoint = endpoint;
                changed = true;
            }
            if !primary.enabled {
                primary.enabled = true;
                changed = true;
            }
        } else {
            self.agents.insert(0, primary_entry());
            changed = true;
        }
        let default_is_classifier = self
            .get(&self.default)
            .map(|a| crate::features::asx_ai_routing::model_is_classifier(&a.model))
            .unwrap_or(true);
        if default_is_classifier || self.get(&self.default).is_none() {
            self.default = DEFAULT_ID.into();
            changed = true;
        }
        changed
    }

    pub fn get_default(&self) -> &AgentEntry {
        self.get(&self.default)
            .or_else(|| self.agents.first())
            .expect("AgentRegistry always has at least one agent")
    }

    pub fn get(&self, id: &str) -> Option<&AgentEntry> {
        self.agents.iter().find(|a| a.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut AgentEntry> {
        self.agents.iter_mut().find(|a| a.id == id)
    }

    pub fn set_default(&mut self, id: &str) -> Result<(), String> {
        let Some(entry) = self.get(id) else {
            return Err(format!("unknown agent “{id}”"));
        };
        if !entry.enabled {
            return Err(format!("cannot set disabled agent “{id}” as default"));
        }
        self.default = id.to_string();
        Ok(())
    }

    pub fn toggle(&mut self, id: &str) -> Result<(), String> {
        let Some(entry) = self.get_mut(id) else {
            return Err(format!("unknown agent “{id}”"));
        };
        if entry.locked || entry.id == DEFAULT_ID {
            return Err("Alison Scorpion cannot be disabled".into());
        }
        if entry.enabled && self.default == id {
            let others = self
                .agents
                .iter()
                .filter(|a| a.id != id && a.enabled)
                .count();
            if others == 0 {
                return Err("cannot disable the only enabled default agent".into());
            }
        }
        let entry = self.get_mut(id).expect("checked");
        entry.enabled = !entry.enabled;
        if !entry.enabled && self.default == id {
            if let Some(next) = self.agents.iter().find(|a| a.enabled) {
                self.default = next.id.clone();
            }
        }
        Ok(())
    }

    pub fn add(&mut self, entry: AgentEntry) -> Result<(), String> {
        let id = entry.id.trim().to_string();
        if id.is_empty() {
            return Err("agent id is required".into());
        }
        if self.get(&id).is_some() {
            return Err(format!("agent “{id}” already exists"));
        }
        if entry.endpoint.trim().is_empty() {
            return Err("endpoint is required".into());
        }
        if entry.model.trim().is_empty() {
            return Err("model is required".into());
        }
        let mut entry = entry;
        entry.id = id;
        if entry.name.trim().is_empty() {
            entry.name = entry.model.clone();
        }
        if self.agents.is_empty() {
            self.default = entry.id.clone();
        }
        self.agents.push(entry);
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if self.get(id).map(|a| a.locked).unwrap_or(false) || id == DEFAULT_ID {
            return Err("Alison Scorpion cannot be removed".into());
        }
        if self.default == id {
            return Err("cannot remove the default agent — set another default first".into());
        }
        if self.agents.len() <= 1 {
            return Err("cannot remove the last agent".into());
        }
        let before = self.agents.len();
        self.agents.retain(|a| a.id != id);
        if self.agents.len() == before {
            return Err(format!("unknown agent “{id}”"));
        }
        Ok(())
    }

    pub fn resolve_api_key(&self, entry: &AgentEntry) -> Option<String> {
        let name = entry.api_key_env.as_deref()?.trim();
        if name.is_empty() {
            return None;
        }
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }

    /// Default if enabled; else next enabled. Does not probe the network.
    pub fn pick_enabled(&self) -> Option<&AgentEntry> {
        if let Some(d) = self.get(&self.default)
            && d.enabled
        {
            return Some(d);
        }
        self.agents.iter().find(|a| a.enabled)
    }

    /// Prefer default when enabled + reachable; else next enabled reachable;
    /// else first enabled (even if unreachable — chat will surface the error).
    pub fn pick_active(&self) -> Option<&AgentEntry> {
        let mut candidates: Vec<&AgentEntry> = Vec::new();
        if let Some(d) = self.get(&self.default)
            && d.enabled
        {
            candidates.push(d);
        }
        for a in &self.agents {
            if a.enabled && !candidates.iter().any(|c| c.id == a.id) {
                candidates.push(a);
            }
        }
        if candidates.is_empty() {
            return None;
        }
        for a in &candidates {
            if endpoint_reachable(&a.endpoint) {
                if a.id != self.default {
                    tracing::warn!(
                        target: "asx::agents",
                        default = %self.default,
                        fallback = %a.id,
                        "default agent unreachable; using next enabled agent"
                    );
                }
                return Some(a);
            }
            tracing::warn!(
                target: "asx::agents",
                id = %a.id,
                endpoint = %a.endpoint,
                "agent endpoint unreachable"
            );
        }
        // All probed failed — still return first enabled so the chat error is clear.
        Some(candidates[0])
    }
}

/// `~/.config/copper/agents.json` (XDG).
pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            copper_core::platform::home_dir().map(|h| h.join(".config"))
        })
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("copper").join(FILE_NAME)
}

fn endpoint_reachable(endpoint: &str) -> bool {
    let Ok(url) = url::Url::parse(endpoint.trim()) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let port = url.port_or_known_default().unwrap_or(80);
    let addr = format!("{host}:{port}");
    let Ok(mut addrs) = std::net::ToSocketAddrs::to_socket_addrs(&addr) else {
        return false;
    };
    let Some(sock) = addrs.next() else {
        return false;
    };
    std::net::TcpStream::connect_timeout(&sock, REACH_TIMEOUT).is_ok()
}

fn atomic_write(path: &Path, reg: &AgentRegistry) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(reg).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e)
    })?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Load from `path`. Missing → create default on disk. Malformed → in-memory
/// default, **do not** overwrite the file.
pub fn load_from(path: &Path) -> AgentRegistry {
    if !path.is_file() {
        let reg = AgentRegistry::default_qwen();
        if let Err(e) = atomic_write(path, &reg) {
            tracing::warn!(target: "asx::agents", error = %e, "could not create agents.json");
        }
        eprintln!(
            "Agents: loaded {}, default={}",
            reg.agents.len(),
            reg.default
        );
        return reg;
    }
    match std::fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<AgentRegistry>(&raw) {
            Ok(mut reg) => {
                if reg.agents.is_empty() {
                    tracing::warn!(
                        target: "asx::agents",
                        "agents.json has no agents; using in-memory default (file left alone)"
                    );
                    return AgentRegistry::default_qwen();
                }
                if reg.ensure_primary() {
                    let _ = atomic_write(path, &reg);
                }
                if reg.get(&reg.default).is_none() {
                    reg.default = reg.agents[0].id.clone();
                }
                eprintln!(
                    "Agents: loaded {}, default={}",
                    reg.agents.len(),
                    reg.default
                );
                reg
            }
            Err(e) => {
                tracing::error!(
                    target: "asx::agents",
                    error = %e,
                    path = %path.display(),
                    "agents.json malformed; using in-memory default (file NOT overwritten)"
                );
                eprintln!("Agents: malformed agents.json — in-memory default (file left alone)");
                AgentRegistry::default_qwen()
            }
        },
        Err(e) => {
            tracing::warn!(target: "asx::agents", error = %e, "agents.json unreadable");
            AgentRegistry::default_qwen()
        }
    }
}

pub fn save_to(path: &Path, reg: &AgentRegistry) -> Result<(), String> {
    atomic_write(path, reg).map_err(|e| e.to_string())
}

/// Process-wide live registry (main thread).
pub fn live() -> Rc<RefCell<AgentRegistry>> {
    LIVE.with(|c| {
        if c.borrow().is_none() {
            let reg = load_from(&config_path());
            *c.borrow_mut() = Some(Rc::new(RefCell::new(reg)));
        }
        c.borrow().as_ref().expect("just set").clone()
    })
}

/// Force-reload from disk into LIVE (e.g. after external edit).
pub fn reload() -> Rc<RefCell<AgentRegistry>> {
    let reg = load_from(&config_path());
    LIVE.with(|c| {
        *c.borrow_mut() = Some(Rc::new(RefCell::new(reg)));
        c.borrow().as_ref().expect("just set").clone()
    })
}

fn persist(reg: &AgentRegistry) -> Result<(), String> {
    save_to(&config_path(), reg)
}

/// Mutate LIVE, persist, then sync into intelligence.json.
pub fn with_mut<R>(shell: Option<&Shell>, f: impl FnOnce(&mut AgentRegistry) -> R) -> R {
    let cell = live();
    let out = {
        let mut reg = cell.borrow_mut();
        let out = f(&mut reg);
        if let Err(e) = persist(&reg) {
            tracing::warn!(target: "asx::agents", error = %e, "agents.json write failed");
        }
        out
    };
    if let Some(s) = shell {
        sync_to_intelligence(s);
    }
    out
}

/// Write the active agent's endpoint/model/key into `intelligence.json`.
pub fn sync_to_intelligence(shell: &Shell) {
    let cell = live();
    let reg = cell.borrow();
    let Some(agent) = reg.pick_active() else {
        drop(reg);
        shell.toast("No agents available.");
        return;
    };
    let endpoint = agent.endpoint.clone();
    let model = agent.model.clone();
    let key = reg.resolve_api_key(agent);
    let id = agent.id.clone();
    drop(reg);

    let mut keys = shell
        .store()
        .load::<IntelligenceKeys>()
        .map(|l| l.value)
        .unwrap_or_default();
    keys.router_url = Some(endpoint);
    keys.router_model = Some(model.clone());
    keys.lane = Some("key".into());
    let mut map = keys.router_models.take().unwrap_or_default();
    for t in ["haiku", "sonnet", "opus"] {
        map.insert(t.into(), model.clone());
    }
    keys.router_models = Some(map);
    if let Some(k) = key {
        keys.router_key = Some(k);
    } else {
        // Local Ollama: empty key is fine; clear a stale cloud key when env unset.
        let cell = live();
        let entry = cell.borrow();
        if let Some(a) = entry.get(&id)
            && a.api_key_env.is_none()
        {
            keys.router_key = None;
        }
    }
    if let Err(e) = shell.store().save(&keys) {
        tracing::warn!(target: "asx::agents", error = %e, "intelligence.json sync failed");
    }
}

/// Startup: load registry, sync into intelligence, log.
pub fn register(shell: &Shell) {
    // Pull the public routing file before the registry reads the endpoint.
    crate::features::asx_ai_routing::refresh_cache_blocking();
    let _ = live();
    sync_to_intelligence(shell);
}

/// Preferences group for Settings › Agents (list + add form).
pub fn preferences_group(shell: &Shell) -> adw::PreferencesGroup {
    use gtk4::prelude::*;
    use libadwaita as adw;
    use libadwaita::prelude::*;

    let group = adw::PreferencesGroup::new();
    group.set_title("Models");
    group.set_description(Some(
        "LLM endpoints for Alison Scorpion (Ctrl+E). File: ~/.config/copper/agents.json. Keys live in env vars only.",
    ));

    let url_row = adw::ActionRow::new();
    url_row.set_title("Chat endpoint URL");
    url_row.set_subtitle("Saved locally. Public default lives in asx-resources ai/routing.json.");
    let url_entry = gtk4::Entry::new();
    url_entry.set_hexpand(true);
    url_entry.set_valign(gtk4::Align::Center);
    url_entry.set_text(&crate::features::asx_ai_routing::chat_endpoint());
    let save_url = gtk4::Button::with_label("Save URL");
    save_url.set_valign(gtk4::Align::Center);
    let weak = shell.downgrade();
    let entry_for_save = url_entry.clone();
    save_url.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        let endpoint = entry_for_save.text().to_string();
        match crate::features::asx_ai_routing::save_local_endpoint(&endpoint) {
            Ok(()) => {
                with_mut(Some(&s), |r| {
                    if let Some(primary) = r.get_mut(DEFAULT_ID) {
                        primary.endpoint = endpoint.trim().to_string();
                    }
                });
                s.toast("Chat endpoint saved");
            }
            Err(e) => s.toast(&e),
        }
    });
    url_row.add_suffix(&url_entry);
    url_row.add_suffix(&save_url);
    group.add(&url_row);

    let group_rc = Rc::new(group.clone());
    let rebuild = Rc::new(RefCell::new(None::<Rc<dyn Fn()>>));
    let rebuild_fn = {
        let group = group_rc.clone();
        let weak = shell.downgrade();
        let rebuild = rebuild.clone();
        Rc::new(move || {
            let children: Vec<gtk4::Widget> = {
                let mut v = Vec::new();
                let mut child = group.first_child();
                while let Some(c) = child {
                    child = c.next_sibling();
                    // Keep the endpoint row. Rebuild only the agent list.
                    if c.css_name() == "row" && c.downcast_ref::<adw::ActionRow>().is_some_and(|r| r.title() == "Chat endpoint URL") {
                        continue;
                    }
                    v.push(c);
                }
                v
            };
            for c in children {
                group.remove(&c);
            }
            let Some(s) = weak.upgrade() else { return };
            let cell = live();
            let reg = cell.borrow().clone();
            for agent in &reg.agents {
                group.add(&agent_action_row(&s, agent, &reg.default, rebuild.clone()));
            }
            let add_row = adw::ActionRow::new();
            add_row.set_title("Add Agent");
            add_row.set_subtitle("Ollama or OpenAI-compatible endpoint");
            let add = gtk4::Button::with_label("Add");
            add.add_css_class("suggested-action");
            add.set_valign(gtk4::Align::Center);
            let weak = s.downgrade();
            let rebuild2 = rebuild.clone();
            add.connect_clicked(move |b| {
                let Some(s) = weak.upgrade() else { return };
                show_add_dialog(b.upcast_ref(), &s, rebuild2.clone());
            });
            add_row.add_suffix(&add);
            group.add(&add_row);
        }) as Rc<dyn Fn()>
    };
    *rebuild.borrow_mut() = Some(rebuild_fn.clone());
    rebuild_fn();
    group_rc.as_ref().clone()
}

fn agent_action_row(
    shell: &Shell,
    agent: &AgentEntry,
    default_id: &str,
    rebuild: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
) -> adw::ActionRow {
    use gtk4 as gtk;
    use gtk4::prelude::*;
    use libadwaita as adw;
    use libadwaita::prelude::*;

    let row = adw::ActionRow::new();
    row.set_title(&agent.name);
    let badge = agent.agent_type.as_str();
    let star = if agent.id == default_id { " ★" } else { "" };
    row.set_subtitle(&format!(
        "{badge} · {} · ctx {}{star}",
        agent.endpoint, agent.context
    ));

    let id = agent.id.clone();

    let star_btn = gtk::Button::from_icon_name("starred-symbolic");
    star_btn.set_valign(gtk::Align::Center);
    star_btn.set_tooltip_text(Some(if agent.id == default_id {
        "Default agent"
    } else {
        "Set as default"
    }));
    if agent.id == default_id {
        star_btn.add_css_class("suggested-action");
    }
    let weak = shell.downgrade();
    let rebuild_s = rebuild.clone();
    let id_s = id.clone();
    star_btn.connect_clicked(move |_| {
        let Some(s) = weak.upgrade() else { return };
        match with_mut(Some(&s), |r| r.set_default(&id_s)) {
            Ok(()) => {
                if let Some(f) = rebuild_s.borrow().as_ref() {
                    f();
                }
            }
            Err(e) => s.toast(&e),
        }
    });
    row.add_suffix(&star_btn);

    let toggle = gtk::Switch::new();
    toggle.set_active(agent.enabled);
    toggle.set_valign(gtk::Align::Center);
    toggle.set_tooltip_text(Some("Enabled"));
    if agent.locked {
        toggle.set_sensitive(false);
        toggle.set_tooltip_text(Some("Alison Scorpion stays enabled"));
    }
    let weak = shell.downgrade();
    let rebuild_t = rebuild.clone();
    let id_t = id.clone();
    // Avoid firing during construct: connect after set_active.
    toggle.connect_state_set(move |sw, state| {
        let Some(s) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        // Only act when the desired state differs from registry.
        let current = live().borrow().get(&id_t).map(|a| a.enabled);
        if current == Some(state) {
            return glib::Propagation::Proceed;
        }
        match with_mut(Some(&s), |r| r.toggle(&id_t)) {
            Ok(()) => {
                if let Some(f) = rebuild_t.borrow().as_ref() {
                    f();
                }
                glib::Propagation::Proceed
            }
            Err(e) => {
                s.toast(&e);
                sw.set_active(!state);
                glib::Propagation::Stop
            }
        }
    });
    row.add_suffix(&toggle);

    if !agent.locked {
        let trash = gtk::Button::from_icon_name("user-trash-symbolic");
        trash.set_valign(gtk::Align::Center);
        trash.set_tooltip_text(Some("Remove"));
        trash.add_css_class("flat");
        let weak = shell.downgrade();
        let rebuild_r = rebuild.clone();
        let id_r = id.clone();
        trash.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else { return };
            match with_mut(Some(&s), |r| r.remove(&id_r)) {
                Ok(()) => {
                    if let Some(f) = rebuild_r.borrow().as_ref() {
                        f();
                    }
                }
                Err(e) => s.toast(&e),
            }
        });
        row.add_suffix(&trash);
    }

    row
}

fn show_add_dialog(
    parent: &gtk4::Widget,
    shell: &Shell,
    rebuild: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
) {
    use gtk4 as gtk;
    use gtk4::prelude::*;
    use libadwaita as adw;
    use libadwaita::prelude::*;

    let d = adw::AlertDialog::new(Some("Add Agent"), Some("OpenAI-compatible or Ollama endpoint."));
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
    box_.set_margin_top(8);

    let name = gtk::Entry::new();
    name.set_placeholder_text(Some("Name"));
    let id = gtk::Entry::new();
    id.set_placeholder_text(Some("id (slug)"));
    let endpoint = gtk::Entry::new();
    endpoint.set_placeholder_text(Some("http://127.0.0.1:11434"));
    endpoint.set_text(&crate::features::asx_ai_routing::chat_endpoint());
    let model = gtk::Entry::new();
    model.set_placeholder_text(Some("qwen3:8b"));
    let context = gtk::SpinButton::with_range(512.0, 1_048_576.0, 1024.0);
    context.set_value(32768.0);
    let key_env = gtk::Entry::new();
    key_env.set_placeholder_text(Some("API key env var (optional)"));

    let typ = adw::ComboRow::new();
    typ.set_title("Type");
    let model_list = gtk::StringList::new(&["Ollama", "OpenAI-compatible"]);
    typ.set_model(Some(&model_list));
    typ.set_selected(0);

    for w in [
        name.upcast_ref::<gtk::Widget>(),
        id.upcast_ref(),
        typ.upcast_ref(),
        endpoint.upcast_ref(),
        model.upcast_ref(),
        context.upcast_ref(),
        key_env.upcast_ref(),
    ] {
        box_.append(w);
    }
    d.set_extra_child(Some(&box_));
    d.add_responses(&[("cancel", "Cancel"), ("add", "Add")]);
    d.set_response_appearance("add", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("add"));
    d.set_close_response("cancel");

    let weak = shell.downgrade();
    d.connect_response(None, move |_, resp| {
        if resp != "add" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        let name_t = name.text().trim().to_string();
        let model_t = model.text().trim().to_string();
        let mut id_t = id.text().trim().to_string();
        if id_t.is_empty() {
            id_t = slugify(if name_t.is_empty() {
                &model_t
            } else {
                &name_t
            });
        }
        let agent_type = if typ.selected() == 0 {
            AgentType::Ollama
        } else {
            AgentType::OpenAICompat
        };
        let key = key_env.text().trim().to_string();
        let entry = AgentEntry {
            id: id_t,
            name: if name_t.is_empty() {
                model_t.clone()
            } else {
                name_t
            },
            agent_type,
            endpoint: endpoint.text().trim().to_string(),
            model: model_t,
            context: context.value() as u32,
            enabled: true,
            api_key_env: (!key.is_empty()).then_some(key),
            locked: false,
        };
        match with_mut(Some(&s), |r| r.add(entry)) {
            Ok(()) => {
                if let Some(f) = rebuild.borrow().as_ref() {
                    f();
                }
            }
            Err(e) => s.toast(&e),
        }
    });
    d.present(Some(parent));
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if c == ' ' || c == '_' || c == '-' || c == ':' {
            if !out.ends_with('-') && !out.is_empty() {
                out.push('-');
            }
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "agent".into()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn tmp_path(tag: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("asx-agents-{tag}-{n}.json"))
    }

    #[test]
    fn load_valid_json() {
        let path = tmp_path("valid");
        let reg = AgentRegistry {
            default: "local-smol".into(),
            agents: vec![
                AgentEntry {
                    id: "local-qwen".into(),
                    name: "Qwen".into(),
                    agent_type: AgentType::Ollama,
                    endpoint: DEFAULT_ENDPOINT.into(),
                    model: DEFAULT_MODEL.into(),
                    context: 32768,
                    enabled: true,
                    api_key_env: None,
                    locked: false,
                },
                AgentEntry {
                    id: "local-smol".into(),
                    name: "Smol".into(),
                    agent_type: AgentType::OpenAICompat,
                    endpoint: "http://127.0.0.1:8000/v1".into(),
                    model: "smollm2-135m".into(),
                    context: 4096,
                    enabled: true,
                    api_key_env: None,
                    locked: false,
                },
            ],
        };
        save_to(&path, &reg).unwrap();
        let loaded = load_from(&path);
        assert!(loaded.get(DEFAULT_ID).is_some_and(|a| a.locked));
        assert_eq!(loaded.default, "local-smol");
        assert_eq!(loaded.get_default().model, "smollm2-135m");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_missing_creates_default() {
        let path = tmp_path("missing");
        let _ = std::fs::remove_file(&path);
        let loaded = load_from(&path);
        assert_eq!(loaded.agents.len(), 1);
        assert_eq!(loaded.get_default().model, DEFAULT_MODEL);
        assert!(path.is_file());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_malformed_keeps_file() {
        let path = tmp_path("bad");
        std::fs::write(&path, b"{ not json").unwrap();
        let before = std::fs::read(&path).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded.get_default().model, DEFAULT_MODEL);
        let after = std::fs::read(&path).unwrap();
        assert_eq!(before, after, "malformed file must not be overwritten");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn set_default_disabled_errors() {
        let mut reg = AgentRegistry::default_qwen();
        reg.agents.push(AgentEntry {
            id: "off".into(),
            name: "Off".into(),
            agent_type: AgentType::Ollama,
            endpoint: DEFAULT_ENDPOINT.into(),
            model: "x".into(),
            context: 1024,
            enabled: false,
            api_key_env: None,
            locked: false,
        });
        assert!(reg.set_default("off").is_err());
    }

    #[test]
    fn remove_default_errors() {
        let mut reg = AgentRegistry::default_qwen();
        reg.agents.push(AgentEntry {
            id: "other".into(),
            name: "Other".into(),
            agent_type: AgentType::Ollama,
            endpoint: DEFAULT_ENDPOINT.into(),
            model: "y".into(),
            context: 1024,
            enabled: true,
            api_key_env: None,
            locked: false,
        });
        assert!(reg.remove(DEFAULT_ID).is_err());
        reg.set_default("other").unwrap();
        assert!(reg.remove(DEFAULT_ID).is_err());
        assert!(reg.remove("other").is_err());
        reg.agents.push(AgentEntry {
            id: "spare".into(),
            name: "Spare".into(),
            agent_type: AgentType::Ollama,
            endpoint: DEFAULT_ENDPOINT.into(),
            model: "z".into(),
            context: 1024,
            enabled: true,
            api_key_env: None,
            locked: false,
        });
        assert!(reg.remove("spare").is_ok());
    }

    #[test]
    fn resolve_api_key_set_and_unset() {
        let reg = AgentRegistry::default_qwen();
        let mut entry = reg.get_default().clone();
        entry.api_key_env = Some("ASX_TEST_AGENT_KEY_XYZ".into());
        // Ensure unset
        unsafe { std::env::remove_var("ASX_TEST_AGENT_KEY_XYZ") };
        assert!(reg.resolve_api_key(&entry).is_none());
        unsafe { std::env::set_var("ASX_TEST_AGENT_KEY_XYZ", "secret-value") };
        assert_eq!(reg.resolve_api_key(&entry).as_deref(), Some("secret-value"));
        unsafe { std::env::remove_var("ASX_TEST_AGENT_KEY_XYZ") };
    }

    #[test]
    fn pick_enabled_skips_disabled_default() {
        let mut reg = AgentRegistry::default_qwen();
        reg.agents[0].enabled = false;
        reg.agents.push(AgentEntry {
            id: "local-smol".into(),
            name: "Smol".into(),
            agent_type: AgentType::OpenAICompat,
            endpoint: "http://127.0.0.1:8000/v1".into(),
            model: "smollm2-135m".into(),
            context: 4096,
            enabled: true,
            api_key_env: None,
            locked: false,
        });
        assert_eq!(reg.pick_enabled().map(|a| a.id.as_str()), Some("local-smol"));
    }
}
