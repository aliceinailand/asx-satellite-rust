# Container (Space) Data Model

## Overview

**ASX Satellite** is the telescope. It points at a section of the web (a topic, a project, a research question) and collects data (tabs, files, search results). **The user** is the astronomer. They name the observations, draw the boundaries, annotate the findings. The telescope does not name anything. It only collects.

A **Container** is an observation session—it owns all the data collected during that session and records the astronomer's annotations. It is a VB6-style Collection: the Container holds the references, not copies. When the user closes a Container, all the data associated with it is gone.

## Core Principle

**A Container owns data. A Tab is a view into that Container's data.**

This is the fundamental distinction:
- The **Container** (Space) owns the persistent data: the files downloaded, the search history, the operations ledger, the metadata.
- A **Tab** is an ephemeral view—a window into one of those data sources. The same Container can have multiple Tabs open, each showing different data or different sections of the same data.

Analogy: A Container is a filing cabinet. A Tab is a drawer pull. You can open multiple drawers on the same cabinet, but they all reference the same files inside.

## Hierarchy

```
Container (Space)
├── container_id: UUID
├── owner_id: UserID
├── display_name: String
├── created_at: Timestamp
├── updated_at: Timestamp
├── tabs: Vec<Tab>
│   ├── url: String
│   ├── title: String (from <title> element)
│   ├── custom_title: Option<String> (user's annotation, persists across navigation)
│   ├── title_history: Vec<String> (for undo)
│   ├── history: Vec<String> (back/forward navigation list)
│   ├── view_state: ViewState (scroll, zoom, etc.)
│   └── power_state: TabPowerState (Active, Throttled, Hibernated)
├── files: Vec<FilePath>
│   ├── path: PathBuf
│   ├── size_bytes: u64
│   ├── added_at: Timestamp
│   └── content_hash: SHA256
├── metadata: HashMap<String, Value>
│   ├── reading_state_default: ReadingState
│   ├── authorization_scope: String
│   ├── status: ContainerStatus
│   └── [user-defined fields]
├── ops_ledger: Vec<Op> (append-only audit trail)
│   ├── timestamp: Timestamp
│   ├── action: String (e.g., "tab_opened", "file_added", "tab_renamed")
│   ├── details: JSON
│   └── actor: "user" | "ai" | "system"
├── tts: Option<TtsPersistedState> (at most one active TTS at a time)
│   ├── text: String
│   ├── char_offset: usize
│   ├── voice: String
│   ├── rate: f64
│   └── is_paused: bool
└── power_state: ContainerPowerState (Active, Idle, Hibernated)
```

## Ownership Rules

| Data | Owned by | Persisted in | Rationale |
|------|----------|---|-----------|
| URL list (tabs) | Container | Snapshot JSON | User switches tabs; data persists |
| URL history (back/forward) | Tab | Snapshot JSON | Per-view history. User clears it per-tab. |
| Files / downloads | Container | Snapshot JSON (paths), Filesystem (content) | Survives tab close. User can access files after closing the tab. |
| Metadata (labels, tags) | Container | Snapshot JSON | Applies to the whole observation session. |
| Ops ledger | Container | JSONL file (append-only) | Audit trail spans all tabs and all actions. |
| TTS state | Container (single instance) | Snapshot JSON | At most one TTS playback at a time. If multiple tabs are open, the TTS belongs to the Container, not to a specific Tab. |
| Auth / cookies / session | WebKitGTK storage | WebKit's disk cache | Shared across all Tabs in the same Container. Persists via WebKit, not our JSON. |
| Reminders | Container | Snapshot JSON | User sets a reminder for the Container; it fires when any tab is active. |

## UI Mapping

| Position | Represents | Visible when | Owned by |
|----------|-----------|--------------|----------|
| Top toolbar (icons, zoom, etc.) | Tab chrome (navigation controls specific to the current tab) | Tab is Active (not hibernated) | Tab |
| Main content area | Current tab's webpage | Tab is active | Tab's WebView |
| Bottom toolbar | Container operations (file browser, search, TTS, collapse, rename) | Always visible (or conditional: show when no tab active, hide when tab active) | Container |
| Left sidebar | Container data (file list, metadata, op history) | Expandable / collapsible | Container |

**The key distinction:** The top toolbar is **Tab-specific** (zoom, navigation, back/forward, reload). The bottom toolbar and sidebar are **Container-specific** (files, search, TTS, rename, metadata).

## State Transitions

```
                   ┌─────────────┐
                   │   Idle      │
                   │ (no tabs)   │
                   └──────┬──────┘
                          │
                   open_tab (by user)
                          │
                   ┌──────▼──────┐
                   │   Active    │◄─┐
                   │ (tab focus) │  │
                   └──────┬──────┘  │
                          │        │
        ┌──────────────────┼────────┘
        │                  │
  60s inactivity    new tab / close tab
        │                  │
  ┌─────▼─────┐    ┌──────▼──────┐
  │ Throttled │    │   Active    │
  │ (5 tabs)  │    │ (new tab)   │
  └─────┬─────┘    └─────────────┘
        │
  300s inactivity
        │
  ┌─────▼─────┐
  │ Hibernated│
  │ (save tab │
  │  state)   │
  └───────────┘
        │
   user clicks hibernated tab
        │
  ┌─────▼─────┐
  │  Active   │  (restore from saved state)
  └───────────┘
```

**Transition rules:**

1. **Active → Throttled** (60s inactivity on tab): Reduce background activity. Network requests throttled, timers delayed.
2. **Throttled → Hibernated** (300s total inactivity): Save tab state, destroy WebView, free memory.
3. **Hibernated → Active** (user clicks tab): Restore from saved state.
4. **Active → Active** (user opens new tab): Reset inactivity timer.
5. **Active → Idle** (user closes last tab): Container has no active tabs.
6. **Idle → Active** (user opens first tab): Create new tab.

**During hibernation:** Audio/TTS is excluded (checked via `webview.is_playing_audio()`). If TTS is active, the tab stays in Throttled, not Hibernated.

## State Invariants

1. **A Container with zero tabs is always in Idle state.** (or Hibernated, if no activity expected).
2. **A Tab never outlives its Container.** When Container is deleted, all Tabs are destroyed. We use `Weak<Container>` in Tab to enforce this.
3. **The ops ledger is append-only; never rewritten.** Each action appends a line to the JSONL file. Even if a previous entry was wrong, we don't edit it—we append a correction entry.
4. **At most one TTS is active at any time.** The TTS state is Container-global, not Tab-scoped. If TTS is playing on Tab 1 and the user clicks Tab 2, the TTS continues on Tab 1 until explicitly stopped.
5. **Top toolbar is invisible ⟺ no active Tab.** If `active_tab == None`, the top toolbar (tab-specific controls) is hidden.
6. **Bottom toolbar is visible unless explicitly hidden.** The Container controls are always accessible (or conditionally shown/hidden, but typically always visible).
7. **Custom titles are persistent.** A Tab's `custom_title` survives page navigation, reload, and hibernation. It is stored in the snapshot and restored on wake.
8. **The operations ledger records all user actions.** Every tab open, close, rename, file added, TTS started/stopped is logged. The AI's suggestions are logged as a separate action type with an `accepted` flag.

## Persistence Strategy

### Snapshot (JSON)

**File:** `~/.local/share/asx-satellite/<container_id>.json`

**Format:** One complete JSON object representing the Container's current state.

**Atomic writes:** Write to `.tmp`, then `rename()` to `.json`. Guarantees the file is either completely written or completely old—never partial.

**When:** Every tab open/close, file add/remove, rename. Debounced 500ms to avoid disk thrashing.

**What it contains:**
- Tabs (URL, title, custom_title, power_state, etc.)
- Files (paths)
- Metadata
- TTS state
- Reminders
- Last activity timestamp

**What it does NOT contain:**
- Ops ledger (that's JSONL, append-only)
- Full contents of files (just paths)
- WebKit cookies/auth (that's in WebKit's storage, not ours)

**Recovery:** On app crash, the snapshot is the source of truth. If the snapshot is corrupt, the user loses the current session, but can still access cached files.

### Ops Ledger (JSONL)

**File:** `~/.local/share/asx-satellite/<container_id>.jsonl`

**Format:** One JSON object per line. No commas between lines. Each line is independent.

**Append-only:** Every new action appends a line. Never edited.

**When:** After every action (tab open, file add, rename, etc.).

**Buffered writes:** Use `BufWriter` with 8 KiB buffer. At your event rate (~10–50/hour), the buffer fills maybe once per day. Flush on 5-second timer, shutdown, or buffer full.

**What it records:**
- Timestamp, action, tab_index (or file_path), details, actor (user/ai)
- Example: `{"ts":1734123456,"action":"tab_renamed","tab_index":0,"from":"Old Title","to":"New Title","actor":"user"}`
- AI suggestions: `{"ts":1734123457,"action":"ai_suggestion","source":"alison","suggestion":"Rename to 'ASX Architecture'","accepted":false}`

**Rotation:** When the file exceeds 10 MB, rename it to `.jsonl.1`, create a new `.jsonl`, and keep last 3 versions for forensics.

**Recovery:** The ledger is a forensic log, not a recovery source. Use it to debug "what happened?" not to restore state. The snapshot is the restore source.

## Schema Versioning

**Current schema version:** 5

| Version | Date | Changes |
|---------|------|---------|
| 1 | Early | Tabs, files, metadata |
| 2 | — | Added TTS state |
| 3 | — | Added ops ledger reference |
| 4 | — | Added custom_title to tabs |
| 5 | Current | Added title_history, reminder integration |

**Migration:** Add new fields with defaults. Old snapshots with missing fields get the default value on load. No breaking changes.

## AI Boundary

**What Alison Scorpion can do:**
- Read the ops ledger (MCP scope: Container's directory only)
- Suggest a tab rename (logged as `ai_suggestion` with `accepted=false`)
- Analyze the Container's data to answer questions
- Recommend file organization or labeling

**What Alison Scorpion CANNOT do:**
- Write to the ops ledger (only user/system actions append)
- Close tabs (user must do it)
- Navigate to new URLs (user must do it)
- Modify custom_title directly (user must approve via UI)
- Delete files (user must do it)
- Modify metadata (user owns the annotations)

**The model:** Alison is an instrument. It reads the data, interprets it, suggests actions. The user is the astronomer. They decide what to do with the suggestions.

## Example: User Workflow

1. User creates a new Container: "ASX Satellite Architecture"
2. Opens Tab 0: https://github.com/aliceinailand/asx-satellite
3. Opens Tab 1: https://docs.gtk.org/gtk4/
4. Ops ledger: `{"ts":1734123400,"action":"container_created","container_id":"...","display_name":"ASX Satellite Architecture"}`
5. Ops ledger: `{"ts":1734123410,"action":"tab_opened","tab_index":0,"url":"https://github.com/..."}`
6. Ops ledger: `{"ts":1734123420,"action":"tab_opened","tab_index":1,"url":"https://docs.gtk.org/..."}`
7. User renames Tab 0 to "GitHub Repo": ops ledger `{"ts":1734123430,"action":"tab_renamed","tab_index":0,"from":"GitHub - aliceinailand/asx-satellite","to":"GitHub Repo"}`
8. User downloads a file (gtk4.pdf): ops ledger `{"ts":1734123440,"action":"file_added","file_path":"/home/alice/Downloads/gtk4.pdf","size":5242880}`
9. After 60s of no activity on Tab 0: Container power state → Throttled. Ops ledger: `{"ts":1734123540,"action":"power_state_changed","container_id":"...","from":"Active","to":"Throttled"}`
10. After 300s more: Container power state → Hibernated. Tab 0 WebView destroyed, state saved. Ops ledger: `{"ts":1734123840,"action":"power_state_changed","container_id":"...","from":"Throttled","to":"Hibernated"}`
11. User clicks Tab 0: Container power state → Active, Tab 0 restored from saved state. Ops ledger: `{"ts":1734124500,"action":"power_state_changed","container_id":"...","from":"Hibernated","to":"Active"}`
12. User clicks TTS: Container TTS state → Playing. Tab 0's text begins reading. Ops ledger: `{"ts":1734124510,"action":"tts_started","container_id":"...","tab_index":0,"text":"Building ASX Satellite..."}`
13. User clicks Stop: Container TTS state → Idle. Ops ledger: `{"ts":1734124570,"action":"tts_stopped","container_id":"...","seconds_played":60}`

## Future Extensions

### Multi-Container (Road map)

When the user has multiple observation sessions open:
- Each Container has its own snapshot JSON + ops ledger
- Cross-Container visibility is explicit and permissioned (never automatic)
- Sharing a Container with another user requires a share token (future work)

### Reminders (Integrated)

Reminders are Container-global (not Tab-specific):
- User sets a reminder in the Container metadata
- When the timer fires, the Container notification badge shows "⏰ ALARM"
- If the tab is hibernated, wake it on first user activity after the reminder fires
- The reminder state is persisted in the snapshot

### Session Export (Future)

Export a Container to an HTML or PDF report:
- Include all tab URLs, custom titles, file list
- Include a summary of the ops ledger
- Good for sharing findings or archiving

---

**Version:** 1.0  
**Updated:** 2026-12-13  
**Status:** Locked for ASX Satellite v0.8+
