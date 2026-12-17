# ASX Satellite Games Pack

Low-cost single-file HTML/JS games for `asx://games` (offline waiting-room pack).

- Index: `asx://games` (Jump submenu + live filter)
- Play: `asx://games/{id}` (aliases: `2048`, `t-rex`, `space-invaders`, `bricks`, …)

## Sources / intent

**Copilot Games Construct baseline (~12):** T-Rex Runner, Pac-Man, Space Invaders, Asteroids, Tic-Tac-Toe, Solitaire, Hearts, Chess, 2048, Snake, Minesweeper, Breakout.

**Also offered (offline HTML/JS):** Bricks (Breakout alias), Memory, Tetris, Pong, Backgammon, Checkers, Connect Four, Frogger, Flappy, Sudoku, Lights Out.

Face ELF does **not** embed game bytes — Construct reads `manifest.json` + `{file}` from disk under `~/.local/share/asx-satellite/games/` (engine also accepts the legacy WebKit data tree `…/copper/games/`).

## Persistence (face ≥0.8.87)

`file://` + WebKitGTK sandbox = **no `localStorage` / IndexedDB**. Do not rely on them.

1. Call `saveState(obj)` — posts to `window.webkit.messageHandlers.save` as
   `{ game: "<id>", state: obj }`.
2. Face writes `{engine_data}/games/{game}_state.json` under the legacy engine
   data dir `~/.local/share/copper/` (operator-owned, local only, no network).
   No FMS seal for scores. Path folder name is engine-compat, not product brand.
3. On load, face injects `window.__COPPER_STATE__ = …` before game JS (JS bridge
   symbol; product name remains ASX); also provides `loadState()` → that object
   (or `null`).
4. Query-param scores remain fine for non-secret scores.
5. In-memory remains the default when nothing was saved.

```js
// save
saveState({ score: 12, level: 3 });

// restore
var s = loadState();
if (s && typeof s.score === 'number') { /* … */ }
```
