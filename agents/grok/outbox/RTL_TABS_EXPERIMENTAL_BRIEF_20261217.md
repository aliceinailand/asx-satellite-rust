# RTL tabs experimental — Grok receipt / product brief

**Face:** `0.8.106` (product control moved to Settings — see `READING_POSITION_I18N_BRIEF_20261217.md`)  
**Flag chrome:** `asx://flags/experimental/rtl-tabs` (hub: `asx://flags/experimental`)  
**Settings keys:** `ui.reading_direction` (stable), `flags.rtl_tabs` (force-on alias), `flags.rtl_tabs_auto` (legacy auto hint)  
**Repo:** `external-tools/asx-satellite-rust` (no commit)

## Product thesis (locked)

- **Four tab positions** = accessibility-first reach (left-handed, right-handed, motor limits) + **RTL correctness**: for Hebrew/Arabic/Persian/Urdu the *start* side is **right**. Chromium mirrors **horizontal** tabs in RTL, but **left-only vertical** strips ignore that unless the shell cooperates.
- **Bottom** mirrors Top; **Right** mirrors Left (cheap symmetry).
- **Built-in**, not extensions — less RAM/clutter, one ARIA surface.
- **Experimental** until locale + mixed-script title behavior is field-tested.

## Algorithm (shipped 0.8.105)

1. **Effective flag:** `flags.rtl_tabs` OR (`flags.rtl_tabs_auto` AND primary UI locale ∈ {he, ar, fa, ur, yi, dv, ps, sd, ku, ug, arc} from `LANG` / `LC_*` / `LANGUAGE`).
2. **GTK direction:** `gtk::TextDirection::Rtl` on horizontal tab strip boxes (Top/Bottom: `TopBar.strip` + `pins`). Side columns: `Column.body`, `saved`, `today`, `pins`. GtkBox horizontal + Rtl reverses visual child order for the same row indices.
3. **New tab insert:** beside-active default is index `p+1` (LTR end). When effective, use `p` (mirror) — same for explicit `after` opens (`rtl_mirror_open_index`).
4. **Vertical RTL:** leading edge = screen-right → prefer **`TabsPosition::Right`** (already mirrored collapse chevron in 0.8.103+). Left + RTL flag sets strip direction for bidi; does not reparent panes.
5. **Out of scope:** menus, address bar, Web content direction — each widget needs its own `set_direction` later; this flag is **tab strip only**.
6. **Collapse heal (0.8.104):** untouched — min 44px strip, `sidebar-show` expand, auto-heal idle paths unchanged.

## Three elaborate Qs (short answers)

| Question | Answer |
|----------|--------|
| **Mixed LTR/RTL tab titles** | Visual tab **order** follows container `TextDirection`; **title strings** keep their script (Unicode bidi). Tooltips unchanged. |
| **Vertical RTL** | Physical leading edge is **right** → use **Tabs Right** or RTL direction on column strip; row data order stays session order unless Gtk direction mirrors paint. |
| **Other UI (menus, address)** | **Not** gated by this flag; document as follow-up GTK widget direction work. |

## Files

- `crates/copper-core/src/settings.rs` — keys, locale, `rtl_tabs_effective`, mirror helper
- `crates/copper-shell-core/src/shell/mod.rs` — open-tab index flip
- `crates/copper-app/src/features/asx_rtl_tabs.rs` — chrome sync
- `crates/copper-app/src/features/asx_flags.rs` — toggles + chrome HTML
- `crates/copper-app/src/window/{mod,topbar,column}.rs` — direction hooks + `set_layout` sync

## Enable

1. Open `asx://flags/experimental/rtl-tabs` → toggle **RTL tabs** and/or **RTL tabs auto**.
2. Or edit `~/.config/copper/settings.json`: `"flags.rtl_tabs": true` or `"flags.rtl_tabs_auto": true`.

## Build / install

```bash
export CARGO_TARGET_DIR=/home/alice/alisonscorpion/external-tools/asx-satellite-rust/target
export CARGO_INCREMENTAL=0
cd /home/alice/alisonscorpion/external-tools/asx-satellite-rust
cargo build --release -p copper-app --bin asx-satellite
install -m 755 target/release/asx-satellite ~/.local/bin/asx-satellite
```