//! Read to Me — offline TTS with play/pause/resume/stop.
//!
//! Backends (first found wins): `piper` (neural, natural) → `espeak-ng` →
//! `spd-say`. Header strip Audio (and optional Stop): click = play/pause;
//! Stop/eject is visible only while Playing (hidden Idle and Paused).
//! Long-press opens the audio modal (rewind / skip / stop / next-short).
//! Do not pack YouTube transport on the rail strip.
//! New page selection while speaking cancels to Idle (Brave.ai pattern).
//! ≥1 token selection → speak selection; otherwise visible page text.
//! Long text is spoken in lazy sentence-aware chunks of about [`CHUNK_CHARS`].
//! Hard cap [`HARD_CAP`]. Default Piper voice: British female `en_GB-cori-medium`.
//!
//! `GEN` is the Brave `chainId`: bump on stop/new speak so stale child-exit
//! handlers cannot resurrect Idle→Playing races.

use crate::actions::{Command, register_action, register_command};
use crate::shell::{GtkShell, Shell, WeakShell};
use copper_core::settings::keys;
use copper_engine::{PageView, World};
use gtk4 as gtk;
use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command as ProcCommand, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Target size of one spoken chunk (lazy — only this slice is held for synth).
const CHUNK_CHARS: usize = 2_000;
/// Absolute max characters Read to Me will accept from a page/selection.
const HARD_CAP: usize = 50_000;
/// Approx speaking rate for pause offset estimate when chunking is mid-flight
/// at 1.0× speed. Scaled by [`Session::speed`] in [`estimate_offset`].
const CHARS_PER_SEC: f64 = 14.0;

/// Playing-state pulse (Brave: opacity loop on the single speaker icon).
const TTS_CSS: &str = r#"
@keyframes asx-tts-pulse {
  0%, 100% { opacity: 1.0; }
  50% { opacity: 0.5; }
}
button.asx-tts-playing {
  animation: asx-tts-pulse 800ms ease-in-out infinite;
}
"#;

/// Default Piper voice: female British English (Cori, medium).
pub const DEFAULT_PIPER_VOICE: &str = "en_GB-cori-medium";

/// Default Read to Me speed multiplier. One step above 1.0× — Cori at 1.0×
/// reads too slow for page selection.
pub const DEFAULT_TTS_SPEED: f64 = 1.25;

/// Discrete speed choices for Settings › General › Read to Me speed.
pub const SPEED_OPTIONS: &[(f64, &str)] = &[
    (0.50, "0.50× · Slow"),
    (0.75, "0.75×"),
    (1.00, "1.00×"),
    (1.25, "1.25× · Default"),
    (1.50, "1.50× · Fast"),
    (1.75, "1.75×"),
    (2.00, "2.00× · Faster"),
];

const HF_VOICE_BASE: &str =
    "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0";

/// Curated English Piper voices offered in Settings (id = onnx stem).
/// `hf` is the path under the HF repo without `.onnx`.
const CATALOG: &[CatalogVoice] = &[
    CatalogVoice {
        id: "en_GB-cori-medium",
        hf: "en/en_GB/cori/medium/en_GB-cori-medium",
        label: "Cori · British · medium · female (default)",
    },
    CatalogVoice {
        id: "en_GB-cori-high",
        hf: "en/en_GB/cori/high/en_GB-cori-high",
        label: "Cori · British · high · female",
    },
    CatalogVoice {
        id: "en_GB-jenny_dioco-medium",
        hf: "en/en_GB/jenny_dioco/medium/en_GB-jenny_dioco-medium",
        label: "Jenny · British · medium · female",
    },
    CatalogVoice {
        id: "en_GB-alba-medium",
        hf: "en/en_GB/alba/medium/en_GB-alba-medium",
        label: "Alba · British · medium · female",
    },
    CatalogVoice {
        id: "en_GB-southern_english_female-low",
        hf: "en/en_GB/southern_english_female/low/en_GB-southern_english_female-low",
        label: "Southern English · British · low · female",
    },
    CatalogVoice {
        id: "en_GB-semaine-medium",
        hf: "en/en_GB/semaine/medium/en_GB-semaine-medium",
        label: "Semaine · British · medium",
    },
    CatalogVoice {
        id: "en_GB-aru-medium",
        hf: "en/en_GB/aru/medium/en_GB-aru-medium",
        label: "Aru · British · medium",
    },
    CatalogVoice {
        id: "en_GB-alan-medium",
        hf: "en/en_GB/alan/medium/en_GB-alan-medium",
        label: "Alan · British · medium · male",
    },
    CatalogVoice {
        id: "en_GB-northern_english_male-medium",
        hf: "en/en_GB/northern_english_male/medium/en_GB-northern_english_male-medium",
        label: "Northern English · British · medium · male",
    },
    CatalogVoice {
        id: "en_US-amy-medium",
        hf: "en/en_US/amy/medium/en_US-amy-medium",
        label: "Amy · American · medium · female",
    },
    CatalogVoice {
        id: "en_US-kathleen-low",
        hf: "en/en_US/kathleen/low/en_US-kathleen-low",
        label: "Kathleen · American · low · female",
    },
    CatalogVoice {
        id: "en_US-kristin-medium",
        hf: "en/en_US/kristin/medium/en_US-kristin-medium",
        label: "Kristin · American · medium · female",
    },
    CatalogVoice {
        id: "en_US-lessac-medium",
        hf: "en/en_US/lessac/medium/en_US-lessac-medium",
        label: "Lessac · American · medium · male",
    },
    CatalogVoice {
        id: "en_US-ryan-medium",
        hf: "en/en_US/ryan/medium/en_US-ryan-medium",
        label: "Ryan · American · medium · male",
    },
    CatalogVoice {
        id: "en_US-joe-medium",
        hf: "en/en_US/joe/medium/en_US-joe-medium",
        label: "Joe · American · medium · male",
    },
];

#[derive(Clone, Copy)]
struct CatalogVoice {
    id: &'static str,
    hf: &'static str,
    label: &'static str,
}

/// One voice row for Settings (installed and/or catalogued).
#[derive(Clone, Debug)]
pub struct VoiceOption {
    pub id: String,
    pub label: String,
    pub installed: bool,
}

const SELECTION_JS: &str = r#"(function(){
  var sel = window.getSelection();
  var t = sel ? (sel.toString() || '') : '';
  return t.replace(/\s+/g, ' ').trim();
})()"#;

/// Visible page text when nothing is selected (title + body.innerText).
const PAGE_TEXT_JS: &str = r#"(function(){
  try {
    var title = document.title || '';
    var body = document.body ? (document.body.innerText || '') : '';
    var t = (title + '\n' + body).replace(/\s+/g, ' ').trim();
    return t;
  } catch (e) {
    return '';
  }
})()"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Backend {
    Piper,
    EspeakNg,
    SpdSay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TtsState {
    Idle,
    Playing,
    Paused,
}

struct Session {
    text: String,
    /// Char offset into `text` where the current utterance began.
    offset: usize,
    /// Char offset where the current utterance ends (exclusive). Next chunk
    /// starts here when the child exits cleanly while still Playing.
    chunk_end: usize,
    started_at: Instant,
    child: Option<Child>,
    generation: u64,
    /// Speaking rate multiplier active for this utterance (`1.0` = normal).
    speed: f64,
}

/// Exclusive end index for the next lazy chunk, backed up to a sentence or
/// word boundary so we do not cut mid-word (Brave chunkGenerator pattern).
fn chunk_end_at(text: &str, start: usize, target: usize) -> usize {
    let total = text.chars().count();
    if start >= total {
        return start;
    }
    let ideal = (start + target).min(total);
    if ideal >= total {
        return total;
    }
    let slice: String = text.chars().skip(start).take(ideal - start).collect();
    let min_rel = ((ideal - start) * 3) / 5; // keep ≥60% of the target
    let mut last_sent: Option<usize> = None;
    let mut last_space: Option<usize> = None;
    for (i, c) in slice.chars().enumerate() {
        if i < min_rel {
            continue;
        }
        if matches!(c, '.' | '!' | '?' | '。' | '\n') {
            last_sent = Some(i + 1);
        }
        if c.is_whitespace() {
            last_space = Some(i);
        }
    }
    if let Some(rel) = last_sent.or(last_space) {
        return start + rel;
    }
    ideal
}

fn take_chunk(text: &str, start: usize) -> (String, usize) {
    let end = chunk_end_at(text, start, CHUNK_CHARS);
    let body: String = text.chars().skip(start).take(end.saturating_sub(start)).collect();
    (body, end)
}

thread_local! {
    static STATE: Cell<TtsState> = const { Cell::new(TtsState::Idle) };
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static BUTTONS: RefCell<Vec<glib::WeakRef<gtk::Button>>> = const { RefCell::new(Vec::new()) };
    static SHELL: RefCell<Option<WeakShell>> = const { RefCell::new(None) };
    static PLAY_BUTTON: RefCell<Option<glib::WeakRef<gtk::Button>>> = const { RefCell::new(None) };
    static STOP_BUTTON: RefCell<Option<glib::WeakRef<gtk::Button>>> = const { RefCell::new(None) };
}

static GEN: AtomicU64 = AtomicU64::new(1);

fn which(bin: &str) -> Option<PathBuf> {
    ProcCommand::new("which")
        .arg(bin)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let p = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if p.is_empty() {
                None
            } else {
                Some(PathBuf::from(p))
            }
        })
}

/// Piper TTS binary (not the gaming `piper` GTK app). Heuristic: `--help`
/// mentions "onnx" or "voice" or the binary lives under a piper-tts path.
fn piper_tts() -> Option<PathBuf> {
    // Prefer an explicit user install (desktop PATH often lacks ~/.local/bin).
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for name in ["piper", "piper-tts"] {
            let p = home.join(".local/bin").join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let candidates = ["piper", "piper-tts"];
    for name in candidates {
        let Some(path) = which(name) else { continue };
        let help = ProcCommand::new(&path)
            .arg("--help")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .ok();
        let Some(out) = help else { continue };
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .to_lowercase();
        // Gaming device app help mentions "ratbag" / "libratbag"; skip those.
        if text.contains("ratbag") || text.contains("gaming") {
            continue;
        }
        if text.contains("onnx")
            || text.contains("voice")
            || text.contains("piper")
            || text.contains("wav")
        {
            return Some(path);
        }
    }
    None
}

fn voices_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let p = home.join(".local/share/piper/voices");
        if p.is_dir() || std::fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    PathBuf::from("/usr/share/piper/voices")
}

fn voice_onnx_path(id: &str) -> PathBuf {
    voices_dir().join(format!("{id}.onnx"))
}

fn voice_is_installed(id: &str) -> bool {
    voice_onnx_path(id).is_file()
}

/// Settings / env voice id (onnx stem). Falls back to British female default.
pub fn selected_voice_id(shell: &Shell) -> String {
    if let Ok(p) = std::env::var("ASX_PIPER_MODEL") {
        let pb = PathBuf::from(&p);
        if pb.is_file() {
            if let Some(stem) = pb.file_stem().and_then(|s| s.to_str()) {
                return stem.to_string();
            }
        }
    }
    shell
        .settings()
        .string(keys::TTS_PIPER_VOICE)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_PIPER_VOICE)
        .to_string()
}

/// Speaking rate multiplier from Settings (`1.0` = normal). Clamped to `0.5`–`2.0`.
pub fn selected_speed(shell: &Shell) -> f64 {
    let raw = shell
        .settings()
        .number(keys::TTS_SPEED)
        .unwrap_or(DEFAULT_TTS_SPEED);
    if !raw.is_finite() {
        return DEFAULT_TTS_SPEED;
    }
    raw.clamp(0.5, 2.0)
}

/// Persist speaking rate from the Settings combo.
pub fn set_speed(shell: &Shell, speed: f64) {
    let speed = if speed.is_finite() {
        speed.clamp(0.5, 2.0)
    } else {
        DEFAULT_TTS_SPEED
    };
    shell.update_settings(|st| st.set(keys::TTS_SPEED, speed));
}

/// Piper `--length_scale`: higher = slower. Invert the UI speed multiplier.
fn piper_length_scale(speed: f64) -> f64 {
    let s = if speed.is_finite() && speed > 0.0 {
        speed.clamp(0.5, 2.0)
    } else {
        DEFAULT_TTS_SPEED
    };
    (1.0 / s).clamp(0.5, 2.0)
}

/// espeak-ng `-s` words-per-minute from UI speed (base 160 at 1.0×).
fn espeak_wpm(speed: f64) -> u32 {
    let s = if speed.is_finite() && speed > 0.0 {
        speed.clamp(0.5, 2.0)
    } else {
        DEFAULT_TTS_SPEED
    };
    ((160.0 * s).round() as u32).clamp(80, 450)
}

/// speech-dispatcher `-r` (−100…+100) from UI speed.
fn spd_rate(speed: f64) -> i32 {
    let s = if speed.is_finite() && speed > 0.0 {
        speed.clamp(0.5, 2.0)
    } else {
        DEFAULT_TTS_SPEED
    };
    (((s - 1.0) * 100.0).round() as i32).clamp(-100, 100)
}

/// All voices for the Settings combo: curated catalog + any extra installed onnx.
pub fn voice_options() -> Vec<VoiceOption> {
    let mut out: Vec<VoiceOption> = CATALOG
        .iter()
        .map(|c| VoiceOption {
            id: c.id.to_string(),
            label: {
                let installed = voice_is_installed(c.id);
                if installed {
                    c.label.to_string()
                } else {
                    format!("{} · not installed", c.label)
                }
            },
            installed: voice_is_installed(c.id),
        })
        .collect();
    // Extra onnx files on disk that are not in the catalog.
    if let Ok(rd) = std::fs::read_dir(voices_dir()) {
        for ent in rd.flatten() {
            let path = ent.path();
            if path.extension().and_then(|e| e.to_str()) != Some("onnx") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if CATALOG.iter().any(|c| c.id == stem) {
                continue;
            }
            out.push(VoiceOption {
                id: stem.to_string(),
                label: format!("{stem} · installed"),
                installed: true,
            });
        }
    }
    out
}

/// Resolve the onnx path for a voice id (or ASX_PIPER_MODEL override).
fn piper_model_for(voice_id: &str) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ASX_PIPER_MODEL") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let path = voice_onnx_path(voice_id);
    if path.is_file() {
        return Some(path);
    }
    // Fallbacks if the chosen voice is missing.
    for id in [DEFAULT_PIPER_VOICE, "en_US-lessac-medium", "en_US-amy-medium"] {
        let p = voice_onnx_path(id);
        if p.is_file() {
            return Some(p);
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let legacy = [
        home.join(".local/share/asx-satellite/piper/en_US-lessac-medium.onnx"),
        PathBuf::from("/usr/share/piper/voices/en_US-lessac-medium.onnx"),
    ];
    legacy.into_iter().find(|p| p.is_file())
}

fn any_piper_model() -> bool {
    piper_model_for(DEFAULT_PIPER_VOICE).is_some()
        || std::fs::read_dir(voices_dir())
            .ok()
            .map(|rd| {
                rd.flatten().any(|e| {
                    e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        == Some("onnx")
                })
            })
            .unwrap_or(false)
}

/// Download a catalogued voice into `~/.local/share/piper/voices/`.
pub async fn download_voice(id: &str) -> Result<PathBuf, String> {
    let entry = CATALOG
        .iter()
        .find(|c| c.id == id)
        .ok_or_else(|| format!("Unknown voice “{id}” — not in the download catalog"))?;
    let dir = voices_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let onnx = dir.join(format!("{}.onnx", entry.id));
    let json = dir.join(format!("{}.onnx.json", entry.id));
    if onnx.is_file() {
        return Ok(onnx);
    }
    let client = reqwest::Client::builder()
        .user_agent("AlisonScorpionSatellite/0.8 (piper-voices)")
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    for (url_path, dest) in [
        (format!("{}.onnx", entry.hf), &onnx),
        (format!("{}.onnx.json", entry.hf), &json),
    ] {
        let url = format!("{HF_VOICE_BASE}/{url_path}");
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Download failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Download HTTP {} for {url}", resp.status()));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        let tmp = dest.with_extension("tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
    }
    Ok(onnx)
}

/// Set the active Piper voice (downloads from the catalog when needed).
pub fn set_voice(shell: &Shell, id: &str) {
    let id = id.trim();
    if id.is_empty() {
        return;
    }
    if voice_is_installed(id) {
        shell.update_settings(|st| st.set(keys::TTS_PIPER_VOICE, id));
        shell.toast(&format!("Voice: {id}"));
        return;
    }
    if !CATALOG.iter().any(|c| c.id == id) {
        shell.toast(&format!("Voice “{id}” is not installed"));
        return;
    }
    shell.toast(&format!("Downloading {id}…"));
    let weak = shell.downgrade();
    let id_owned = id.to_string();
    glib::spawn_future_local(async move {
        let id = id_owned.clone();
        let result = crate::net::on_runtime(async move { download_voice(&id).await }).await;
        let Some(s) = weak.upgrade() else { return };
        match result {
            Ok(Ok(_)) => {
                s.update_settings(|st| st.set(keys::TTS_PIPER_VOICE, id_owned.as_str()));
                s.toast(&format!("Voice ready: {id_owned}"));
            }
            Ok(Err(e)) | Err(e) => s.toast(&e),
        }
    });
}

fn pick_backend() -> Option<Backend> {
    if piper_tts().is_some() && any_piper_model() {
        return Some(Backend::Piper);
    }
    if which("espeak-ng").is_some() {
        return Some(Backend::EspeakNg);
    }
    if which("spd-say").is_some() {
        return Some(Backend::SpdSay);
    }
    None
}

fn resume_preferred(shell: &Shell) -> bool {
    shell.settings().bool_or(keys::TTS_RESUME_AFTER_PAUSE, true)
}

fn kill_child(child: &mut Option<Child>) {
    if let Some(mut c) = child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    let _ = ProcCommand::new("spd-say")
        .args(["-C"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Pause/resume playback without killing the process (works for `aplay` /
/// `espeak-ng` / `spd-say`). Stop still uses [`kill_child`].
fn signal_child(child: &Child, sig: i32) -> bool {
    let pid = child.id() as i32;
    if pid <= 1 {
        return false;
    }
    // Prefer `kill` binary so we don't need an extra libc crate dep.
    ProcCommand::new("kill")
        .args([format!("-{sig}"), pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

const SIGSTOP: i32 = 19; // POSIX SIGSTOP
const SIGCONT: i32 = 18; // POSIX SIGCONT

fn install_tts_css() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(TTS_CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
}

fn set_state(s: TtsState) {
    let old_state = STATE.with(|c| c.get());
    STATE.with(|c| c.set(s));
    eprintln!("[TTS] State transition: {:?} → {:?}", old_state, s);
    refresh_buttons();
    update_tts_control_visibility();
    if let Some(shell) = get_shell() {
        crate::features::asx_a11y::refresh_strip_chrome(&shell);
    }
}

fn current_state() -> TtsState {
    STATE.with(|c| c.get())
}

pub fn is_playing() -> bool {
    current_state() == TtsState::Playing
}

pub fn is_paused() -> bool {
    current_state() == TtsState::Paused
}

pub fn is_idle() -> bool {
    current_state() == TtsState::Idle
}

fn refresh_buttons() {
    let (icon, tip, playing) = match current_state() {
        TtsState::Idle => (
            "audio-speakers-symbolic",
            "Read to Me — click to play; long-press opens audio controls",
            false,
        ),
        TtsState::Playing => (
            "media-playback-pause-symbolic",
            "Pause — click to pause; long-press opens audio controls",
            true,
        ),
        TtsState::Paused => (
            "media-playback-start-symbolic",
            "Resume — click to resume; long-press opens audio controls",
            false,
        ),
    };
    // Only the play/pause speaker — never rewrite stop/rewind icons.
    PLAY_BUTTON.with(|pb| {
        if let Some(btn) = pb.borrow().as_ref().and_then(|w| w.upgrade()) {
            btn.set_icon_name(icon);
            btn.set_tooltip_text(Some(tip));
            btn.update_property(&[gtk::accessible::Property::Label(tip)]);
            if playing {
                btn.add_css_class("asx-tts-playing");
            } else {
                btn.remove_css_class("asx-tts-playing");
            }
        }
    });
    BUTTONS.with(|list| {
        list.borrow_mut().retain(|w| w.upgrade().is_some());
    });
}

/// While Playing/Paused: a new non-empty page selection cancels to Idle
/// (Brave `onSelectionChange` → `cancel()`). Empty selection is ignored so
/// clearing the highlight does not kill audio.
fn start_selection_watch(shell: &Shell, generation: u64, spoken: String) {
    let weak = shell.downgrade();
    let spoken_norm = spoken.replace(|c: char| c.is_whitespace(), " ");
    let spoken_norm = spoken_norm.split_whitespace().collect::<Vec<_>>().join(" ");
    glib::timeout_add_local(Duration::from_millis(450), move || {
        if current_state() == TtsState::Idle {
            return glib::ControlFlow::Break;
        }
        let still = SESSION.with(|s| {
            s.borrow()
                .as_ref()
                .map(|x| x.generation == generation)
                .unwrap_or(false)
        });
        if !still {
            return glib::ControlFlow::Break;
        }
        let Some(s) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let Some(page) = s.active_page() else {
            return glib::ControlFlow::Continue;
        };
        let weak2 = weak.clone();
        let spoken_cmp = spoken_norm.clone();
        let watch_gen = generation;
        glib::spawn_future_local(async move {
            let Ok(v) = page.eval(SELECTION_JS, &World::Page).await else {
                return;
            };
            let raw = v.as_str().unwrap_or("").trim().to_string();
            if raw.is_empty() {
                return;
            }
            let norm = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            if norm == spoken_cmp {
                return;
            }
            let still = SESSION.with(|sess| {
                sess.borrow()
                    .as_ref()
                    .map(|x| x.generation == watch_gen)
                    .unwrap_or(false)
            });
            if !still || current_state() == TtsState::Idle {
                return;
            }
            // Brave: cancel + IDLE; next left-click reads the new selection.
            stop_hard();
            if let Some(shell) = weak2.upgrade() {
                shell.toast("Stopped (new selection)");
            }
        });
        glib::ControlFlow::Continue
    });
}

fn offer_install(shell: &Shell) {
    if which("pkexec").is_none() {
        shell.toast(
            "Text-to-speech needs espeak-ng (or Piper). Install espeak-ng from your package manager.",
        );
        return;
    }
    let d = adw::AlertDialog::new(
        Some("Install text-to-speech?"),
        Some(
            "Read to Me needs espeak-ng (robotic but small). For a natural voice later, install Piper TTS separately. Satellite can install espeak-ng now.",
        ),
    );
    d.add_responses(&[("cancel", "Cancel"), ("install", "Install espeak-ng")]);
    d.set_response_appearance("install", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("install"));
    d.set_close_response("cancel");
    let weak = shell.downgrade();
    d.connect_response(None, move |_, r| {
        if r != "install" {
            return;
        }
        let Some(s) = weak.upgrade() else { return };
        s.toast("Installing espeak-ng…");
        let weak = s.downgrade();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(|| {
                ProcCommand::new("pkexec")
                    .args(["apt-get", "install", "-y", "espeak-ng"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .status()
            })
            .await;
            let Some(s) = weak.upgrade() else { return };
            match result {
                Ok(Ok(status)) if status.success() && pick_backend().is_some() => {
                    s.toast("espeak-ng installed. Click Read to Me to hear the page.");
                }
                Ok(Ok(_)) => s.toast("Install did not finish. Check network / apt, then retry."),
                Ok(Err(e)) => s.toast(&format!("Install failed: {e}")),
                Err(e) => s.toast(&format!("Install failed: {e:?}")),
            }
        });
    });
    d.present(Some(shell.window()));
}

fn spawn_stream_backend(backend: Backend, chunk: &str, speed: f64) -> Result<Child, String> {
    match backend {
        Backend::EspeakNg => {
            let wpm = espeak_wpm(speed).to_string();
            let mut child = ProcCommand::new("espeak-ng")
                .args(["-v", "en-us", "-s", &wpm, "-p", "50"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(chunk.as_bytes());
            }
            Ok(child)
        }
        Backend::SpdSay => {
            let rate = spd_rate(speed).to_string();
            let mut child = ProcCommand::new("spd-say")
                .args(["-w", "-e", "-r", &rate])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(chunk.as_bytes());
            }
            Ok(child)
        }
        Backend::Piper => Err("piper uses async path".into()),
    }
}

fn start_watch(shell: &Shell, generation: u64) {
    let weak = shell.downgrade();
    glib::timeout_add_local(Duration::from_millis(400), move || {
        let done = SESSION.with(|s| {
            let mut borrow = s.borrow_mut();
            let Some(sess) = borrow.as_mut() else {
                return true;
            };
            if sess.generation != generation {
                return true;
            }
            match sess.child.as_mut() {
                Some(child) => match child.try_wait() {
                    Ok(Some(_)) => {
                        sess.child = None;
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        sess.child = None;
                        true
                    }
                },
                None => true,
            }
        });
        if done {
            if current_state() == TtsState::Playing {
                // Lazy next chunk (Brave chunkGenerator): keep fullText, speak
                // only the next slice. Do not pre-build an array of chunks.
                let next = SESSION.with(|s| {
                    s.borrow().as_ref().and_then(|sess| {
                        let total = sess.text.chars().count();
                        if sess.chunk_end < total {
                            Some((sess.text.clone(), sess.chunk_end))
                        } else {
                            None
                        }
                    })
                });
                if let Some((text, offset)) = next {
                    if let Some(s) = weak.upgrade() {
                        speak_from(&s, text, offset);
                        return glib::ControlFlow::Break;
                    }
                }
                SESSION.with(|s| *s.borrow_mut() = None);
                set_state(TtsState::Idle);
            }
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn speak_from(shell: &Shell, text: String, offset: usize) {
    let Some(backend) = pick_backend() else {
        offer_install(shell);
        return;
    };
    let (body, chunk_end) = take_chunk(&text, offset);
    if body.trim().chars().count() < 8 {
        shell.toast("Not enough text left to read");
        stop_hard();
        return;
    }

    SESSION.with(|s| {
        if let Some(mut sess) = s.borrow_mut().take() {
            kill_child(&mut sess.child);
        }
    });

    let generation = GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let continuing = offset > 0;

    if backend == Backend::Piper {
        let weak = shell.downgrade();
        let text_c = text.clone();
        let body_c = body.clone();
        let voice_id = selected_voice_id(shell);
        let speed = selected_speed(shell);
        let length_scale = piper_length_scale(speed);
        // Ensure default British female is on disk when nothing else is chosen yet.
        if !voice_is_installed(&voice_id) && voice_id == DEFAULT_PIPER_VOICE {
            shell.toast("Downloading default British voice (Cori)…");
            let weak2 = shell.downgrade();
            let text2 = text.clone();
            let off2 = offset;
            glib::spawn_future_local(async move {
                let _ = crate::net::on_runtime(async {
                    download_voice(DEFAULT_PIPER_VOICE).await
                })
                .await;
                if let Some(s) = weak2.upgrade() {
                    speak_from(&s, text2, off2);
                }
            });
            return;
        }
        if !continuing {
            shell.toast(&format!("Synthesizing… (Piper · {voice_id} · {speed:.2}×)"));
        }
        set_state(TtsState::Playing);
        SESSION.with(|s| {
            *s.borrow_mut() = Some(Session {
                text: text_c,
                offset,
                chunk_end,
                started_at: Instant::now(),
                child: None,
                generation,
                speed,
            });
        });
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let bin = piper_tts().ok_or_else(|| "piper missing".to_string())?;
                let model = piper_model_for(&voice_id)
                    .ok_or_else(|| format!("piper voice “{voice_id}” missing"))?;
                let wav = std::env::temp_dir().join(format!("asx-tts-{}.wav", std::process::id()));
                let mut synth = ProcCommand::new(bin);
                // Debian/Ubuntu ship phoneme tables under /usr/lib/…/espeak-ng-data.
                let espeak_data = [
                    "/usr/lib/x86_64-linux-gnu/espeak-ng-data",
                    "/usr/lib/espeak-ng-data",
                    "/usr/share/espeak-ng-data",
                ]
                .into_iter()
                .find(|p| PathBuf::from(p).join("phontab").is_file());
                if let Some(data) = espeak_data {
                    synth.env("ESPEAK_DATA_PATH", data);
                }
                // Piper ships shared libs next to ~/.local/lib/piper.
                if let Some(home) = std::env::var_os("HOME") {
                    let lib = PathBuf::from(home).join(".local/lib/piper");
                    if lib.is_dir() {
                        let cur = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
                        let mut paths = lib.into_os_string();
                        if !cur.is_empty() {
                            paths.push(":");
                            paths.push(cur);
                        }
                        synth.env("LD_LIBRARY_PATH", paths);
                    }
                }
                let length_s = format!("{length_scale:.4}");
                let mut synth = synth
                    .args([
                        "--model",
                        model.to_str().unwrap_or(""),
                        "--output_file",
                        wav.to_str().unwrap_or(""),
                        "--length_scale",
                        &length_s,
                    ])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                if let Some(mut stdin) = synth.stdin.take() {
                    let _ = stdin.write_all(body_c.as_bytes());
                }
                let status = synth.wait().map_err(|e| e.to_string())?;
                if !status.success() {
                    let _ = std::fs::remove_file(&wav);
                    return Err("piper synthesis failed".to_string());
                }
                Ok(wav)
            })
            .await;
            let Some(s) = weak.upgrade() else { return };
            let still = SESSION.with(|sess| {
                sess.borrow()
                    .as_ref()
                    .map(|x| x.generation == generation)
                    .unwrap_or(false)
            });
            if !still || current_state() != TtsState::Playing {
                if let Ok(Ok(wav)) = &result {
                    let _ = std::fs::remove_file(wav);
                }
                return;
            }
            match result {
                Ok(Ok(wav)) => {
                    match ProcCommand::new("aplay")
                        .args(["-q", wav.to_str().unwrap_or("")])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                    {
                        Ok(play) => {
                            SESSION.with(|sess| {
                                if let Some(x) = sess.borrow_mut().as_mut() {
                                    if x.generation == generation {
                                        x.child = Some(play);
                                        x.started_at = Instant::now();
                                    }
                                }
                            });
                            if offset == 0 {
                                s.toast("Reading… (Piper)");
                            }
                            start_watch(&s, generation);
                            let spoken = SESSION.with(|sess| {
                                sess.borrow()
                                    .as_ref()
                                    .map(|x| x.text.clone())
                                    .unwrap_or_default()
                            });
                            start_selection_watch(&s, generation, spoken);
                            let wav_clean = wav;
                            glib::timeout_add_local_once(Duration::from_secs(180), move || {
                                let _ = std::fs::remove_file(&wav_clean);
                            });
                        }
                        Err(e) => {
                            let _ = std::fs::remove_file(&wav);
                            s.toast(&format!("Playback failed: {e}"));
                            stop_hard();
                        }
                    }
                }
                Ok(Err(e)) => {
                    s.toast(&format!("Piper failed: {e} — falling back"));
                    if which("espeak-ng").is_some() {
                        speak_from_stream(&s, text, offset, Backend::EspeakNg);
                    } else {
                        stop_hard();
                    }
                }
                Err(e) => {
                    s.toast(&format!("Piper failed: {e:?} — falling back"));
                    if which("espeak-ng").is_some() {
                        speak_from_stream(&s, text, offset, Backend::EspeakNg);
                    } else {
                        stop_hard();
                    }
                }
            }
        });
        return;
    }

    speak_from_stream(shell, text, offset, backend);
}

fn speak_from_stream(shell: &Shell, text: String, offset: usize, backend: Backend) {
    let (body, chunk_end) = take_chunk(&text, offset);
    if body.trim().chars().count() < 8 {
        shell.toast("Not enough text left to read");
        stop_hard();
        return;
    }
    let generation = GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let speed = selected_speed(shell);
    let child = match spawn_stream_backend(backend, &body, speed) {
        Ok(c) => c,
        Err(e) => {
            shell.toast(&format!("Speech failed: {e}"));
            stop_hard();
            return;
        }
    };
    let spoken = text.clone();
    SESSION.with(|s| {
        *s.borrow_mut() = Some(Session {
            text,
            offset,
            chunk_end,
            started_at: Instant::now(),
            child: Some(child),
            generation,
            speed,
        });
    });
    set_state(TtsState::Playing);
    let via = match backend {
        Backend::Piper => "Piper",
        Backend::EspeakNg => "espeak-ng",
        Backend::SpdSay => "Speech Dispatcher",
    };
    if offset == 0 {
        shell.toast(&format!("Reading… ({via} · {speed:.2}×)"));
    }
    start_watch(shell, generation);
    start_selection_watch(shell, generation, spoken);
}

fn estimate_offset(sess: &Session) -> usize {
    let elapsed = sess.started_at.elapsed().as_secs_f64();
    let rate = CHARS_PER_SEC * sess.speed.clamp(0.5, 2.0);
    let advanced = (elapsed * rate) as usize;
    (sess.offset + advanced).min(sess.text.chars().count())
}

fn pause(shell: &Shell) {
    if current_state() != TtsState::Playing {
        return;
    }
    let mut stopped_player = false;
    SESSION.with(|s| {
        if let Some(sess) = s.borrow_mut().as_mut() {
            // Prefer freeze-in-place so Piper WAV / espeak mid-utterance
            // resume without re-synthesis (kill+estimate was the pause bug).
            if let Some(child) = sess.child.as_ref() {
                if signal_child(child, SIGSTOP) {
                    stopped_player = true;
                } else {
                    let next = estimate_offset(sess);
                    sess.offset = next;
                    kill_child(&mut sess.child);
                }
            } else {
                // Still synthesizing (Piper): keep session, mark paused so
                // the async path will not start aplay.
                let next = estimate_offset(sess);
                sess.offset = next;
            }
        }
    });
    set_state(TtsState::Paused);
    shell.toast(if stopped_player {
        "Paused"
    } else {
        "Paused (will resume from here)"
    });
}

fn resume(shell: &Shell) {
    if current_state() != TtsState::Paused {
        return;
    }
    // If the playback child is still alive (SIGSTOP), continue it.
    let cont = SESSION.with(|s| {
        let borrow = s.borrow();
        let Some(sess) = borrow.as_ref() else {
            return false;
        };
        let Some(child) = sess.child.as_ref() else {
            return false;
        };
        signal_child(child, SIGCONT)
    });
    if cont {
        set_state(TtsState::Playing);
        let (generation, spoken) = SESSION.with(|s| {
            s.borrow()
                .as_ref()
                .map(|x| (x.generation, x.text.clone()))
                .unwrap_or((0, String::new()))
        });
        if generation > 0 {
            start_watch(shell, generation);
            start_selection_watch(shell, generation, spoken);
        }
        shell.toast("Reading…");
        return;
    }

    let (text, offset) = SESSION.with(|s| {
        s.borrow()
            .as_ref()
            .map(|sess| (sess.text.clone(), sess.offset))
            .unwrap_or_default()
    });
    if text.is_empty() {
        set_state(TtsState::Idle);
        shell.toast("Nothing to resume — click Read to Me again");
        return;
    }
    let start = if resume_preferred(shell) { offset } else { 0 };
    speak_from(shell, text, start);
}

fn stop_hard() {
    // Bump chainId so in-flight watches / piper async paths bail.
    GEN.fetch_add(1, Ordering::Relaxed);
    SESSION.with(|s| {
        if let Some(mut sess) = s.borrow_mut().take() {
            kill_child(&mut sess.child);
        }
    });
    set_state(TtsState::Idle);
}

pub fn rewind_reading(shell: &Shell) {
    if current_state() == TtsState::Idle {
        return;
    }
    // Stop current playback and restart from the beginning
    stop_hard();
    begin_read(shell);
}

pub fn stop_reading(shell: &Shell) {
    if current_state() == TtsState::Idle {
        return;
    }
    stop_hard();
    shell.toast("Stopped");
}

pub fn primary_click(shell: &Shell) {
    match current_state() {
        TtsState::Playing => pause(shell),
        TtsState::Paused => resume(shell),
        TtsState::Idle => begin_read(shell),
    }
}

/// True when the selection has at least one whitespace-separated token.
fn selection_has_token(s: &str) -> bool {
    s.split_whitespace().next().is_some()
}

/// Selection overrides; otherwise speak visible page text. No modal.
fn begin_read(shell: &Shell) {
    let Some(page) = shell.active_page() else {
        shell.toast("No active tab");
        return;
    };
    if pick_backend().is_none() {
        offer_install(shell);
        return;
    }
    let weak = shell.downgrade();
    glib::spawn_future_local(async move {
        let selection = match page.eval(SELECTION_JS, &World::Page).await {
            Ok(v) => v.as_str().unwrap_or("").to_string(),
            Err(e) => {
                if let Some(s) = weak.upgrade() {
                    s.toast(&format!("Read failed: {e}"));
                }
                return;
            }
        };
        let trimmed_sel = selection.trim().to_string();
        // ≥ 1 token → speak the selection; otherwise the visible page.
        let from_sel = selection_has_token(&trimmed_sel);
        let mut text = if from_sel {
            trimmed_sel
        } else {
            let page_text = match page.eval(PAGE_TEXT_JS, &World::Page).await {
                Ok(v) => v.as_str().unwrap_or("").to_string(),
                Err(e) => {
                    if let Some(s) = weak.upgrade() {
                        s.toast(&format!("Read failed: {e}"));
                    }
                    return;
                }
            };
            page_text.trim().to_string()
        };
        let Some(s) = weak.upgrade() else { return };
        if !from_sel && text.chars().count() < 8 {
            s.toast("No text on this page to read");
            return;
        }
        if text.chars().count() > HARD_CAP {
            text = text.chars().take(HARD_CAP).collect();
            s.toast(&format!("Reading first {HARD_CAP} characters"));
        }
        speak_from(&s, text, 0);
    });
}

/// Foot speaker: idle = speakers icon; playing = pause; paused = play.
/// Click toggles play/pause. Long-press opens the audio modal.
pub fn tts_button(shell: &Shell) -> gtk::Button {
    install_tts_css();
    let btn = gtk::Button::from_icon_name("audio-speakers-symbolic");
    btn.add_css_class("foot-button");
    btn.add_css_class("flat");
    btn.set_valign(gtk::Align::Center);
    btn.set_tooltip_text(Some("Read to Me — click to play"));
    btn.update_property(&[gtk::accessible::Property::Label("Read to Me")]);

    SHELL.with(|s| {
        *s.borrow_mut() = Some(shell.downgrade());
    });
    PLAY_BUTTON.with(|pb| {
        *pb.borrow_mut() = Some(btn.downgrade());
    });

    let weak_btn = btn.downgrade();
    btn.connect_clicked(move |_| {
        if let Some(shell) = get_shell() {
            primary_click(&shell);
        }
        if let Some(button) = weak_btn.upgrade() {
            update_tts_button_state(&button);
            update_tts_control_visibility();
        }
    });

    let long = gtk::GestureLongPress::new();
    long.connect_pressed(move |_, _, _| {
        if let Some(shell) = get_shell() {
            show_audio_modal(&shell);
        }
    });
    btn.add_controller(long);

    BUTTONS.with(|list| {
        list.borrow_mut().push(btn.downgrade());
    });
    refresh_buttons();
    update_tts_control_visibility();
    btn
}

/// Stop (eject) — packed on the foot; hidden by default; visible only while Playing.
pub fn tts_stop_button(_shell: &Shell) -> gtk::Button {
    let btn = gtk::Button::from_icon_name("media-eject-symbolic");
    btn.add_css_class("foot-button");
    btn.add_css_class("flat");
    btn.set_valign(gtk::Align::Center);
    btn.set_tooltip_text(Some("Stop"));
    btn.update_property(&[gtk::accessible::Property::Label("Stop")]);
    // Conditional: no audio playing → no eject. Prefer hide over grayed disable.
    btn.set_visible(false);

    btn.connect_clicked(move |_| {
        if let Some(shell) = get_shell() {
            stop_reading(&shell);
            update_tts_button_state(&get_tts_main_button());
            update_tts_control_visibility();
        }
    });

    STOP_BUTTON.with(|sb| {
        *sb.borrow_mut() = Some(btn.downgrade());
    });
    btn
}

/// Audio modal: rewind 5s, skip to end, stop (Playing only), next short.
/// Transport buttons are enabled while TTS is playing/paused OR when viewing YouTube.
/// Stop is omitted when idle (and when paused) — no grayed-out eject.
pub fn show_audio_modal(shell: &Shell) {
    let dialog = adw::Dialog::new();
    dialog.set_title("Audio");
    dialog.set_content_width(280);

    let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
    col.set_margin_top(16);
    col.set_margin_bottom(16);
    col.set_margin_start(16);
    col.set_margin_end(16);

    // Enable transport buttons if TTS is playing/paused OR if viewing YouTube
    let is_tts_active = !is_idle();
    let show_stop = is_playing();
    let is_youtube = shell.active_id()
        .and_then(|id| shell.browser().tab(&id).map(|t| t.url.clone()))
        .map(|url| crate::features::asx_youtube::is_youtube_watch_or_shorts(&url))
        .unwrap_or(false);
    let live = is_tts_active || is_youtube;

    let rewind = modal_action_button(
        "media-seek-backward-symbolic",
        "Rewind 5s",
        live,
        || {
            if let Some(s) = get_shell() {
                crate::features::asx_youtube::seek_back_5(&s);
            }
        },
    );
    let skip = modal_action_button(
        "media-seek-forward-symbolic",
        "Skip to end",
        live,
        || {
            if let Some(s) = get_shell() {
                crate::features::asx_youtube::skip_end(&s);
            }
        },
    );
    let next = modal_action_button(
        "go-down-symbolic",
        "Next Short",
        live,
        || {
            if let Some(s) = get_shell() {
                crate::features::asx_youtube::go_next_short(&s);
            }
        },
    );
    col.append(&rewind);
    col.append(&skip);
    // Prefer omit over disabled Stop when not Playing.
    if show_stop {
        let stop = modal_action_button(
            "media-eject-symbolic",
            "Stop",
            true,
            || {
                if let Some(s) = get_shell() {
                    stop_reading(&s);
                }
            },
        );
        col.append(&stop);
    }
    col.append(&next);

    let close = gtk::Button::with_label("Close");
    close.add_css_class("pill");
    let d = dialog.clone();
    close.connect_clicked(move |_| {
        d.close();
    });
    col.append(&close);

    dialog.set_child(Some(&col));
    dialog.present(Some(shell.window()));
}

fn modal_action_button(
    icon: &str,
    label: &str,
    sensitive: bool,
    on_click: impl Fn() + 'static,
) -> gtk::Button {
    let btn = gtk::Button::new();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let img = gtk::Image::from_icon_name(icon);
    row.append(&img);
    row.append(&gtk::Label::new(Some(label)));
    btn.set_child(Some(&row));
    btn.set_sensitive(sensitive);
    btn.add_css_class("flat");
    btn.connect_clicked(move |_| on_click());
    btn
}

fn update_tts_button_state(btn: &gtk::Button) {
    match current_state() {
        TtsState::Playing => {
            btn.set_icon_name("media-playback-pause-symbolic");
            btn.set_tooltip_text(Some("Pause"));
        }
        TtsState::Paused => {
            btn.set_icon_name("media-playback-start-symbolic");
            btn.set_tooltip_text(Some("Resume"));
        }
        TtsState::Idle => {
            btn.set_icon_name("audio-speakers-symbolic");
            btn.set_tooltip_text(Some("Read to Me"));
        }
    }
}

fn get_tts_main_button() -> gtk::Button {
    PLAY_BUTTON.with(|pb| {
        pb.borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .unwrap_or_else(|| gtk::Button::new())
    })
}

/// Foot: idle/paused = speaker only; Playing = speaker (pause) + eject/stop.
fn update_tts_control_visibility() {
    let show_stop = matches!(current_state(), TtsState::Playing);
    STOP_BUTTON.with(|sb| {
        if let Some(stop) = sb.borrow().as_ref().and_then(|w| w.upgrade()) {
            stop.set_visible(show_stop);
        }
    });
}

/// Get the shell from thread-local storage.
fn get_shell() -> Option<Shell> {
    SHELL.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
    })
}

fn update_state_label(label: &gtk::Label) {
    let text = match current_state() {
        TtsState::Playing => "▶ Playing",
        TtsState::Paused => "⏸ Paused",
        TtsState::Idle => "⏹ Ready",
    };
    label.set_text(text);
}

pub fn register(shell: &Shell) {
    install_tts_css();
    // Persist default British female voice when unset.
    if shell
        .settings()
        .string(keys::TTS_PIPER_VOICE)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        shell.update_settings(|st| st.set(keys::TTS_PIPER_VOICE, DEFAULT_PIPER_VOICE));
    }
    // Persist default speed (1.25×) when unset.
    if shell.settings().number(keys::TTS_SPEED).is_none() {
        shell.update_settings(|st| st.set(keys::TTS_SPEED, DEFAULT_TTS_SPEED));
    }
    // Background-fetch Cori if Piper is present but the default voice is missing.
    if piper_tts().is_some() && !voice_is_installed(DEFAULT_PIPER_VOICE) {
        let weak = shell.downgrade();
        glib::spawn_future_local(async move {
            match crate::net::on_runtime(async { download_voice(DEFAULT_PIPER_VOICE).await }).await
            {
                Ok(Ok(_)) => {
                    if let Some(s) = weak.upgrade() {
                        s.toast("Read to Me: British voice Cori ready");
                    }
                }
                Ok(Err(e)) | Err(e) => {
                    tracing::warn!(error = %e, "default piper voice download failed")
                }
            }
        });
    }
    register_action(shell, "read-to-me", &["<Control><Alt>s"], primary_click);
    // Pause/resume while speaking (same as left-click on the speaker).
    register_action(shell, "tts-pause-toggle", &["<Control><Alt>p"], primary_click);
    register_action(shell, "stop-reading", &[], stop_reading);
    register_command(
        shell,
        Command::new(
            "read-to-me",
            "Read to Me",
            "audio-volume-high-symbolic",
            primary_click,
        )
        .shortcut("Ctrl+Alt+S"),
    );
    register_command(
        shell,
        Command::new(
            "stop-reading",
            "Stop Reading",
            "media-playback-stop-symbolic",
            stop_reading,
        ),
    );
    shell.window().connect_close_request(|_| {
        stop_hard();
        glib::Propagation::Proceed
    });
}

#[cfg(test)]
mod chunk_tests {
    use super::{chunk_end_at, CHUNK_CHARS};

    #[test]
    fn backs_up_to_sentence() {
        let text = format!(
            "{}End of thought. More words after the break that keep going.",
            "AAAA ".repeat(100)
        );
        let start = 0;
        let target = text.find('.').unwrap() + 20;
        let end = chunk_end_at(&text, start, target);
        let slice: String = text.chars().skip(start).take(end - start).collect();
        assert!(slice.trim_end().ends_with('.'), "slice={slice:?}");
        assert!(end < text.chars().count());
    }

    #[test]
    fn short_text_is_one_chunk() {
        let text = "Hello world.";
        assert_eq!(chunk_end_at(text, 0, CHUNK_CHARS), text.chars().count());
    }

    #[test]
    fn selection_token_is_any_nonempty_word() {
        assert!(super::selection_has_token("Hi"));
        assert!(super::selection_has_token("  ok  "));
        assert!(!super::selection_has_token(""));
        assert!(!super::selection_has_token(" \t\n "));
    }
}

#[cfg(test)]
mod audio_modal_tests {
    use super::*;

    #[test]
    fn test_youtube_detection_patterns() {
        // Test that YouTube URLs are properly detected for modal transport controls
        let youtube_urls = vec![
            "https://www.youtube.com/watch?v=abc123",
            "https://youtube.com/shorts/abc123",
            "https://youtu.be/abc123",
            "https://www.youtube.com/watch?v=xyz&list=abc",
        ];

        for url in youtube_urls {
            assert!(
                crate::features::asx_youtube::is_youtube_watch_or_shorts(url),
                "URL {} should be detected as YouTube",
                url
            );
        }
    }

    #[test]
    fn test_non_youtube_urls() {
        // Verify that non-YouTube URLs are not detected as YouTube
        let non_youtube_urls = vec![
            "https://www.youtube.com/",  // homepage, not watch/shorts
            "https://www.example.com",
            "https://www.vimeo.com/123456",
            "https://www.google.com/search?q=youtube",
        ];

        for url in non_youtube_urls {
            if !url.contains("youtube.com/watch") && !url.contains("youtube.com/shorts") && !url.contains("youtu.be/") {
                assert!(
                    !crate::features::asx_youtube::is_youtube_watch_or_shorts(url),
                    "URL {} should not be detected as YouTube watch/shorts",
                    url
                );
            }
        }
    }

    #[test]
    fn test_audio_modal_enabled_on_youtube() {
        // This test verifies that the logic for enabling modal buttons is correct:
        // Transport buttons should be enabled when:
        // 1. TTS is playing/paused (!is_idle()), OR
        // 2. The active page is YouTube
        
        // We test the YouTube detection part since we can't mock Shell in unit tests
        let youtube_url = "https://www.youtube.com/watch?v=abc123";
        let non_youtube_url = "https://www.example.com";

        assert!(crate::features::asx_youtube::is_youtube_watch_or_shorts(youtube_url));
        assert!(!crate::features::asx_youtube::is_youtube_watch_or_shorts(non_youtube_url));
    }
}
