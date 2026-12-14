//! Reason panel: deterministic FactSheet (asx-fact) first; optional bridge
//! `/agent/reason` when up. Pure GTK — no second WebKit view.
//!
//! LLM escalation stays behind `features.reason_llm` (default OFF).

use crate::actions::{Command, Panel, register_action, register_command, register_panel};
use crate::features::asx_safety;
use crate::features::panels;
use crate::features::ui;
use crate::shell::Shell;
use asx_fact::{
    check_contradiction, check_lien, check_notarial, check_statute_of_limitations, run_all,
    CheckRequest, Confidence, FactSheet, FactSheetBuilder, SourceRef,
};
use copper_core::settings::keys;
use gtk4 as gtk;
use gtk4::prelude::*;
use serde_json::Value;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::rc::Rc;
use std::time::Duration;

thread_local! {
    /// Prefill from a Search pack (query + JSON context) applied when Reason maps.
    static PENDING_PREFILL: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// Stash query + context for the next Reason panel open (from Search pack).
pub fn prepare_from_search_pack(query: String, context_json: String) {
    PENDING_PREFILL.with(|c| *c.borrow_mut() = Some((query, context_json)));
}

/// Open Reason with a search-pack context already filled.
pub fn open_with_search_pack(shell: &Shell, query: &str, context_json: &str) {
    prepare_from_search_pack(query.to_string(), context_json.to_string());
    let key = format!("reason:{query}");
    let _ = panels::present_keyed(shell, PANEL_ID, &key);
}

const PANEL_ID: &str = "reason";
const BRIDGE_HOST: &str = "127.0.0.1";
const BRIDGE_PORT: u16 = 4124;
const EXAMPLE_CTX: &str = r#"{
  "lien": {
    "payment_posted_date": "2025-03-10",
    "lien_recorded_date": "2025-03-21",
    "case_id": "hoa-lien-2025"
  }
}"#;

pub fn register(shell: &Shell) {
    if !asx_safety::feature_on(shell, keys::FEATURE_REASON) {
        return;
    }
    register_panel(
        shell,
        Panel {
            id: PANEL_ID.into(),
            title: "Reason".into(),
            icon: "dialog-question-symbolic".into(),
            build: Rc::new(|s| {
                let (w, _refresh) = ReasonPanel::build(s);
                w
            }),
        },
    );
    register_action(shell, "reason-panel", &["<Control><Alt>e"], |s| {
        panels::toggle(s, PANEL_ID);
    });
    register_command(
        shell,
        Command::new(
            "reason-panel",
            "Reason",
            "dialog-question-symbolic",
            |s| panels::toggle(s, PANEL_ID),
        )
        .shortcut("Ctrl+Alt+E"),
    );
}

struct ReasonPanel {
    frame: ui::Frame,
    query: gtk::Entry,
    context: gtk::TextView,
    aletheia: gtk::Switch,
    layer: gtk::Label,
    gate: gtk::Label,
    hold: gtk::Label,
    facts: gtk::ListBox,
    response: gtk::TextView,
    status: gtk::Label,
}

impl ReasonPanel {
    fn build(shell: &Shell) -> (gtk::Widget, Rc<dyn Fn(&Shell)>) {
        let weak = shell.downgrade();
        let frame = ui::frame("Reason", move || {
            if let Some(s) = weak.upgrade() {
                panels::close(&s);
            }
        });
        frame.subtitle.set_text("Deterministic FactSheet · local first");
        frame.subtitle.set_visible(true);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
        body.set_margin_start(12);
        body.set_margin_end(12);
        body.set_margin_top(4);

        let query = gtk::Entry::new();
        query.set_placeholder_text(Some("Query — e.g. Is the lien valid?"));
        query.add_css_class("panel-search");
        body.append(&query);

        let ctx_lab = gtk::Label::new(Some("Structured context (JSON)"));
        ctx_lab.add_css_class("panel-caption");
        ctx_lab.set_xalign(0.0);
        body.append(&ctx_lab);

        let context = gtk::TextView::new();
        context.set_wrap_mode(gtk::WrapMode::WordChar);
        context.set_monospace(true);
        context.set_editable(true);
        context.set_hexpand(true);
        context.set_vexpand(false);
        context.buffer().set_text(EXAMPLE_CTX);
        let ctx_scroll = gtk::ScrolledWindow::new();
        ctx_scroll.set_min_content_height(100);
        ctx_scroll.set_max_content_height(160);
        ctx_scroll.set_child(Some(&context));
        body.append(&ctx_scroll);

        let aletheia_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let aletheia_lab = gtk::Label::new(Some("Aletheia"));
        aletheia_lab.set_hexpand(true);
        aletheia_lab.set_xalign(0.0);
        let aletheia = gtk::Switch::new();
        aletheia.set_valign(gtk::Align::Center);
        aletheia.set_tooltip_text(Some(
            "When ON, incomplete FactSheets return HOLD instead of a soft answer",
        ));
        aletheia_row.append(&aletheia_lab);
        aletheia_row.append(&aletheia);
        body.append(&aletheia_row);

        let run = ui::pill("Run", true);
        body.append(&run);

        let layer = gtk::Label::new(Some("DETERMINISTIC"));
        layer.add_css_class("panel-caption");
        layer.set_xalign(0.0);
        body.append(&layer);

        let gate = gtk::Label::new(Some(""));
        gate.set_xalign(0.0);
        gate.set_wrap(true);
        gate.add_css_class("panel-note");
        body.append(&gate);

        let hold = gtk::Label::new(Some(""));
        hold.set_xalign(0.0);
        hold.set_wrap(true);
        hold.add_css_class("panel-note");
        hold.add_css_class("reason-hold");
        hold.set_visible(false);
        body.append(&hold);

        let facts_lab = gtk::Label::new(Some("Fact Sheet"));
        facts_lab.add_css_class("panel-caption");
        facts_lab.set_xalign(0.0);
        body.append(&facts_lab);

        let facts = gtk::ListBox::new();
        facts.add_css_class("boxed-list");
        facts.set_selection_mode(gtk::SelectionMode::None);
        body.append(&facts);

        let resp_lab = gtk::Label::new(Some("Response"));
        resp_lab.add_css_class("panel-caption");
        resp_lab.set_xalign(0.0);
        body.append(&resp_lab);

        let response = gtk::TextView::new();
        response.set_wrap_mode(gtk::WrapMode::WordChar);
        response.set_editable(false);
        response.set_monospace(false);
        let resp_scroll = gtk::ScrolledWindow::new();
        resp_scroll.set_min_content_height(80);
        resp_scroll.set_vexpand(true);
        resp_scroll.set_child(Some(&response));
        body.append(&resp_scroll);

        frame.body.append(&ui::scroller(&body));

        let status = ui::count("Local asx-fact · bridge optional");
        status.set_hexpand(true);
        frame.foot.append(&status);
        panels::escape_closes(shell, &frame.root);

        let panel = Rc::new(ReasonPanel {
            frame,
            query,
            context,
            aletheia,
            layer,
            gate,
            hold,
            facts,
            response,
            status,
        });

        let weak = shell.downgrade();
        let p = panel.clone();
        run.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                p.run(&s);
            }
        });
        let weak = shell.downgrade();
        let p = panel.clone();
        panel.query.connect_activate(move |_| {
            if let Some(s) = weak.upgrade() {
                p.run(&s);
            }
        });

        let root = panel.frame.root.clone().upcast::<gtk::Widget>();
        let p = panel.clone();
        let refresh: Rc<dyn Fn(&Shell)> = Rc::new(move |_s: &Shell| {
            PENDING_PREFILL.with(|c| {
                if let Some((q, ctx)) = c.borrow_mut().take() {
                    p.query.set_text(&q);
                    p.context.buffer().set_text(&ctx);
                    p.status.set_text("Loaded search pack → Run for FactSheet");
                }
            });
        });
        let weak = shell.downgrade();
        let r = refresh.clone();
        panel.frame.root.connect_map(move |_| {
            if let Some(s) = weak.upgrade() {
                r(&s);
            }
        });
        (root, refresh)
    }

    fn run(self: &Rc<Self>, shell: &Shell) {
        let query = self.query.text().trim().to_string();
        let (start, end) = self.context.buffer().bounds();
        let ctx_text = self.context.buffer().text(&start, &end, false).to_string();
        let aletheia = self.aletheia.is_active();
        let want_llm = asx_safety::feature_on(shell, keys::FEATURE_REASON_LLM);

        let local = match local_reason(&query, &ctx_text) {
            Ok(r) => r,
            Err(e) => {
                self.status.set_text(&format!("Local error: {e}"));
                shell.toast(&format!("Reason: {e}"));
                return;
            }
        };

        // Prefer bridge when up (adds gate_path / optional escalate stub).
        let result = match bridge_reason(&query, &ctx_text, aletheia, want_llm) {
            Some(Ok(remote)) => remote,
            Some(Err(e)) => {
                self.status
                    .set_text(&format!("Bridge error — using local ({e})"));
                local
            }
            None => {
                self.status.set_text("Bridge down — local FactSheet only");
                local
            }
        };

        self.render(&result, aletheia);
    }

    fn render(self: &Rc<Self>, result: &ReasonResult, aletheia: bool) {
        let sheet = &result.fact_sheet;
        let hold = if aletheia {
            sheet.aletheia_hold()
        } else {
            result.aletheia_hold.clone()
        };

        if result.escalated {
            self.layer.set_text("PROBABILITY LAYER");
        } else {
            self.layer.set_text("DETERMINISTIC");
        }

        if result.gate_path.is_empty() {
            self.gate.set_text("GATE0 → GATE1");
        } else {
            self.gate.set_text(&format!("Gate path: {}", result.gate_path.join(" → ")));
        }

        if let Some(h) = &hold {
            self.hold.set_markup(&format!("<span foreground=\"#b3261e\"><b>{h}</b></span>"));
            self.hold.set_visible(true);
        } else {
            self.hold.set_text("");
            self.hold.set_visible(false);
        }

        while let Some(child) = self.facts.first_child() {
            self.facts.remove(&child);
        }
        push_fact_row(&self.facts, "confidence", sheet.confidence.as_str(), Some(sheet.confidence));
        if let Some(id) = &sheet.case_id {
            push_fact_row(&self.facts, "case_id", id, None);
        }
        if let Some(c) = &sheet.category {
            push_fact_row(&self.facts, "category", c, None);
        }
        if let Some(o) = &sheet.outcome {
            push_fact_row(&self.facts, "outcome", o, None);
        }
        if let Some(h) = &sheet.holding {
            push_fact_row(&self.facts, "holding", h, None);
        }
        if !sheet.events.is_empty() {
            push_fact_row(&self.facts, "events", &sheet.events.join("; "), None);
        }
        if !sheet.missing.is_empty() {
            push_fact_row(&self.facts, "missing", &sheet.missing.join(", "), None);
        }
        for (i, src) in sheet.sources.iter().enumerate() {
            let page = src
                .page
                .map(|p| format!(" p.{p}"))
                .unwrap_or_default();
            push_fact_row(
                &self.facts,
                &format!("source[{i}]"),
                &format!("{}{page}: {}", src.doc, src.quote),
                None,
            );
        }

        // Prefer pre-voiced response (local + bridge); re-voice if empty.
        let response_text = if result.response.trim().is_empty() {
            crate::features::asx_voice::deliver(sheet, hold.as_deref())
        } else {
            result.response.clone()
        };
        self.response.buffer().set_text(&response_text);

        let tier = result.tier.clone();
        self.status.set_text(&format!(
            "{} · escalated={} · {}",
            tier,
            result.escalated,
            if result.from_bridge { "bridge" } else { "local" }
        ));
    }
}

fn push_fact_row(list: &gtk::ListBox, key: &str, value: &str, badge: Option<Confidence>) {
    let row = gtk::ListBoxRow::new();
    row.add_css_class("panel-row");
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    box_.set_margin_start(8);
    box_.set_margin_end(8);
    box_.set_margin_top(4);
    box_.set_margin_bottom(4);
    let k = gtk::Label::new(Some(key));
    k.add_css_class("row-side");
    k.set_width_chars(12);
    k.set_xalign(0.0);
    let v = gtk::Label::new(Some(value));
    v.add_css_class("row-title");
    v.set_hexpand(true);
    v.set_xalign(0.0);
    v.set_wrap(true);
    box_.append(&k);
    box_.append(&v);
    if let Some(c) = badge {
        let b = gtk::Label::new(Some(c.as_str()));
        b.add_css_class("chip");
        match c {
            Confidence::Verified => b.set_tooltip_text(Some("VERIFIED")),
            Confidence::Inference => b.set_tooltip_text(Some("INFERENCE")),
            Confidence::Speculation => b.set_tooltip_text(Some("SPECULATION")),
        }
        box_.append(&b);
    }
    row.set_child(Some(&box_));
    list.append(&row);
}

#[derive(Clone)]
struct ReasonResult {
    fact_sheet: FactSheet,
    gate_path: Vec<String>,
    response: String,
    tier: String,
    escalated: bool,
    aletheia_hold: Option<String>,
    from_bridge: bool,
}

fn local_reason(query: &str, ctx_text: &str) -> Result<ReasonResult, String> {
    let req = parse_check_request(ctx_text)?;
    let sheets = run_all(&req);
    let sheet = if let Some(s) = sheets.into_iter().next() {
        s
    } else {
        // Try flat inference from query keywords + empty → helpful HOLD.
        infer_from_query(query, ctx_text)?
    };
    let hold = sheet.aletheia_hold();
    let response = crate::features::asx_voice::deliver(&sheet, hold.as_deref());
    let tier = sheet.confidence.as_str().to_string();
    Ok(ReasonResult {
        fact_sheet: sheet,
        gate_path: vec!["GATE0".into(), "GATE1".into()],
        response,
        tier,
        escalated: false,
        aletheia_hold: hold,
        from_bridge: false,
    })
}

fn parse_check_request(ctx_text: &str) -> Result<CheckRequest, String> {
    let trimmed = ctx_text.trim();
    if trimmed.is_empty() {
        return Ok(CheckRequest::default());
    }
    let v: Value = serde_json::from_str(trimmed).map_err(|e| format!("JSON context: {e}"))?;
    // Prefer nested CheckRequest shape; also accept flat single-checker objects.
    if let Ok(req) = serde_json::from_value::<CheckRequest>(v.clone()) {
        if req.sol.is_some()
            || req.lien.is_some()
            || req.notarial.is_some()
            || req.contradiction.is_some()
        {
            return Ok(req);
        }
    }
    let mut req = CheckRequest::default();
    if let Some(obj) = v.get("lien").cloned().or_else(|| {
        if v.get("payment_posted_date").is_some() {
            Some(v.clone())
        } else {
            None
        }
    }) {
        req.lien = serde_json::from_value(obj).ok();
    }
    if let Some(obj) = v.get("notarial").cloned().or_else(|| {
        if v.get("has_stamp").is_some() {
            Some(v.clone())
        } else {
            None
        }
    }) {
        req.notarial = serde_json::from_value(obj).ok();
    }
    if let Some(obj) = v.get("sol").cloned().or_else(|| {
        if v.get("accrual_date").is_some() {
            Some(v.clone())
        } else {
            None
        }
    }) {
        req.sol = serde_json::from_value(obj).ok();
    }
    if let Some(obj) = v.get("contradiction").cloned().or_else(|| {
        if v.get("doc_a").is_some() {
            Some(v.clone())
        } else {
            None
        }
    }) {
        req.contradiction = serde_json::from_value(obj).ok();
    }
    Ok(req)
}

fn infer_from_query(query: &str, ctx_text: &str) -> Result<FactSheet, String> {
    if let Some(sheet) = fact_sheet_from_web_search(query, ctx_text) {
        return Ok(sheet);
    }
    let req = parse_check_request(ctx_text)?;
    if let Some(l) = &req.lien {
        return Ok(check_lien(l));
    }
    if let Some(n) = &req.notarial {
        return Ok(check_notarial(n));
    }
    if let Some(s) = &req.sol {
        return Ok(check_statute_of_limitations(s));
    }
    if let Some(c) = &req.contradiction {
        return Ok(check_contradiction(c));
    }
    let _ = query;
    Ok(FactSheetBuilder::new(
        Confidence::Speculation,
        "No deterministic checker matched. Paste structured JSON context (lien / notarial / sol / contradiction / web_search).",
    )
    .checker("none")
    .outcome("no_checker")
    .holding("HOLD — Ambiguous target. Supply structured facts.")
    .missing(["checker", "structured_context"])
    .build())
}

/// Build a Speculation FactSheet from a search-pack JSON context.
fn fact_sheet_from_web_search(query: &str, ctx_text: &str) -> Option<FactSheet> {
    let v: Value = serde_json::from_str(ctx_text.trim()).ok()?;
    // Prefer an already-seeded sheet from the pack.
    if let Some(seed) = v.get("fact_sheet_seed") {
        if let Ok(sheet) = serde_json::from_value::<FactSheet>(seed.clone()) {
            return Some(sheet);
        }
    }
    let ws = v.get("web_search")?;
    let q = ws
        .get("query")
        .and_then(|x| x.as_str())
        .unwrap_or(query)
        .to_string();
    let hits = ws.get("hits")?.as_array()?;
    let mut sources = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        let url = h.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if url.is_empty() {
            continue;
        }
        let title = h.get("title").and_then(|x| x.as_str()).unwrap_or("");
        let snippet = h.get("snippet").and_then(|x| x.as_str()).unwrap_or("");
        let quote = if snippet.is_empty() {
            title.to_string()
        } else {
            snippet.to_string()
        };
        let pos = h
            .get("position")
            .and_then(|x| x.as_u64())
            .unwrap_or((i as u64) + 1) as u32;
        sources.push(SourceRef {
            doc: url,
            page: Some(pos),
            quote,
        });
    }
    if sources.is_empty() {
        return None;
    }
    let n = sources.len();
    let mut b = FactSheetBuilder::new(
        Confidence::Speculation,
        format!("Web search pack for “{q}” — {n} hit(s). Snippets are unverified SERP text."),
    )
    .category("web_search")
    .checker("search_pack")
    .outcome("serp_pack")
    .missing(["primary_source_verification", "full_page_extract"]);
    for s in sources {
        b = b.source(s.doc, s.page, s.quote);
    }
    Some(b.build())
}

fn bridge_reason(
    query: &str,
    ctx_text: &str,
    aletheia: bool,
    escalate_llm: bool,
) -> Option<Result<ReasonResult, String>> {
    if !bridge_up() {
        return None;
    }
    let context: Value = serde_json::from_str(ctx_text.trim()).unwrap_or(Value::Object(Default::default()));
    let body = serde_json::json!({
        "query": query,
        "context": context,
        "aletheia": aletheia,
        "escalate_llm": escalate_llm,
    });
    Some(http_post_json("/agent/reason", &body).and_then(parse_bridge_response))
}

fn bridge_up() -> bool {
    http_get_json("/agent/health")
        .ok()
        .and_then(|v| v.get("reason").and_then(|r| r.as_str()).map(|s| s == "ready"))
        .unwrap_or(false)
}

fn parse_bridge_response(v: Value) -> Result<ReasonResult, String> {
    if v.get("ok") == Some(&Value::Bool(false)) {
        return Err(v
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("bridge rejected")
            .into());
    }
    let sheet_v = v
        .get("fact_sheet")
        .cloned()
        .ok_or_else(|| "bridge: missing fact_sheet".to_string())?;
    // Bridge Python sheet is close enough; map via JSON into FactSheet when possible.
    let sheet: FactSheet = match serde_json::from_value(sheet_v.clone()) {
        Ok(s) => s,
        Err(_) => {
            // Looser map for Python snake_case confidence strings already matching.
            let conf = match sheet_v
                .get("confidence")
                .and_then(|c| c.as_str())
                .unwrap_or("speculation")
            {
                "verified" => Confidence::Verified,
                "inference" => Confidence::Inference,
                _ => Confidence::Speculation,
            };
            let mut b = asx_fact::FactSheetBuilder::new(
                conf,
                sheet_v
                    .get("verdict")
                    .and_then(|x| x.as_str())
                    .unwrap_or(""),
            )
            .checker(
                sheet_v
                    .get("checker")
                    .and_then(|x| x.as_str())
                    .unwrap_or("bridge"),
            );
            if let Some(o) = sheet_v.get("outcome").and_then(|x| x.as_str()) {
                b = b.outcome(o);
            }
            if let Some(h) = sheet_v.get("holding").and_then(|x| x.as_str()) {
                b = b.holding(h);
            }
            if let Some(id) = sheet_v.get("case_id").and_then(|x| x.as_str()) {
                b = b.case_id(id);
            }
            if let Some(c) = sheet_v.get("category").and_then(|x| x.as_str()) {
                b = b.category(c);
            }
            if let Some(arr) = sheet_v.get("missing").and_then(|x| x.as_array()) {
                let m: Vec<String> = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect();
                b = b.missing(m);
            }
            if let Some(arr) = sheet_v.get("sources").and_then(|x| x.as_array()) {
                for s in arr {
                    let doc = s.get("doc").and_then(|x| x.as_str()).unwrap_or("?");
                    let quote = s.get("quote").and_then(|x| x.as_str()).unwrap_or("");
                    let page = s.get("page").and_then(|x| x.as_u64()).map(|p| p as u32);
                    b = b.source(doc, page, quote);
                }
            }
            b.build()
        }
    };
    let gate_path = v
        .get("gate_path")
        .and_then(|g| g.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let response = v
        .get("response")
        .and_then(|r| r.as_str())
        .unwrap_or(&sheet.verdict)
        .to_string();
    let tier = v
        .get("tier")
        .and_then(|t| t.as_str())
        .unwrap_or(sheet.confidence.as_str())
        .to_string();
    let escalated = v
        .get("escalated")
        .and_then(|e| e.as_bool())
        .unwrap_or(false);
    let aletheia_hold = v
        .get("aletheia_hold")
        .and_then(|h| h.as_str())
        .map(str::to_string);
    Ok(ReasonResult {
        fact_sheet: sheet,
        gate_path,
        response,
        tier,
        escalated,
        aletheia_hold,
        from_bridge: true,
    })
}

fn http_get_json(path: &str) -> Result<Value, String> {
    http_exchange("GET", path, None)
}

fn http_post_json(path: &str, body: &Value) -> Result<Value, String> {
    let bytes = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    http_exchange("POST", path, Some(bytes))
}

fn http_exchange(method: &str, path: &str, body: Option<Vec<u8>>) -> Result<Value, String> {
    let addr = format!("{BRIDGE_HOST}:{BRIDGE_PORT}");
    let mut stream = TcpStream::connect_timeout(
        &addr
            .parse()
            .map_err(|e| format!("addr: {e}"))?,
        Duration::from_secs(2),
    )
    .map_err(|e| format!("connect: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {BRIDGE_HOST}:{BRIDGE_PORT}\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if let Some(ref b) = body {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    if let Some(b) = body {
        stream.write_all(&b).map_err(|e| e.to_string())?;
    }
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let Some(idx) = text.find("\r\n\r\n") else {
        return Err("bad HTTP response".into());
    };
    let body_str = &text[idx + 4..];
    serde_json::from_str(body_str).map_err(|e| format!("json: {e}"))
}
