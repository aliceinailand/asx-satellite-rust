# ASX Satellite Games Pack

Low-cost single-file HTML/JS games for `asx://games` (offline waiting-room pack).

- Index: `asx://games` (Jump submenu + live filter)
- Play: `asx://games/{id}` (aliases: `2048`, `t-rex`, `space-invaders`, `bricks`, …)

## Sources / intent

**Copilot Games Construct baseline (~12):** T-Rex Runner, Pac-Man, Space Invaders, Asteroids, Tic-Tac-Toe, Solitaire, Hearts, Chess, 2048, Snake, Minesweeper, Breakout.

**Also offered (offline HTML/JS):** Bricks (Breakout alias), Memory, Tetris, Pong, Backgammon, Checkers, Connect Four, Frogger, Flappy, Sudoku, Lights Out.

Face ELF does **not** embed game bytes — Construct reads `manifest.json` + `{file}` from disk under `~/.local/share/asx-satellite/games/` (or `copper/games/`).
