# 2026-12-01 — Brave.ai TTS pattern → Satellite Read to Me

## Source
Alice pasted Brave.ai TTS design (SpeechSynthesis-oriented). Applied to
existing Piper/GTK path in `crates/copper-app/src/features/asx_tts.rs`.

## Mapped
| Brave | Satellite |
|-------|-----------|
| One speaker icon, left toggle | Already shipped |
| Right-click stop | Already shipped |
| Long-press 500ms exclusive+capture | Hardened this slice |
| Selection change → cancel → Idle | `start_selection_watch` poll |
| `chainId` / activeUtterance guard | `GEN` AtomicU64 + session generation |
| V1 no voice picker (Web Speech) | Keep Piper Settings picker (offline) |
| speechSynthesis chunking / 15s bug | N/A (Piper WAV + SIGSTOP/CONT) |
| Haptics / AudioSession | Skip (desktop GTK) |

## Face
**0.8.25**
