# 2026-12-01 — Single instance + TTS pause + Piper

Face **0.8.15**. Repo `aliceinailand/asx-satellite` branch `shell-polish`.

## Single instance
- Key `app.single_instance` in `~/.config/copper/settings.json`.
- Settings › General switch; toast says restart to apply.
- `app.rs`: peek settings before GApplication; default multi (`NON_UNIQUE`); unique when on; `connect_activate` presents existing `SHELL` window.

## TTS pause
- Prior pause killed the child and estimated char offset → broken mid-utterance resume.
- Now `kill -19` / `kill -18` (SIGSTOP/SIGCONT) on live `aplay` / espeak / spd-say child.
- Synth-phase pause (Piper still writing WAV): mark Paused so async path skips `aplay`; resume re-speaks from offset.

## Piper
- Binary `~/.local/bin/piper`; voice `~/.local/share/piper/voices/en_US-lessac-medium.onnx`.
- Smoke needs `ESPEAK_DATA_PATH=/usr/lib/x86_64-linux-gnu/espeak-ng-data` (phontab) + `LD_LIBRARY_PATH=~/.local/lib/piper`.
- In-app path sets both on spawn. Optional Phase 1: user speechd module `piper-generic.conf` + DefaultModule piper for `spd-say` / WebKit speech.

## Verify
- `asx-satellite --version` → 0.8.15
- Piper: `ESPEAK_DATA_PATH=… echo hi | piper -m … -f /tmp/t.wav`
- SIGSTOP/CONT on `aplay` of that WAV
- Settings toggle + Restart; second icon click focuses

## Not in this slice
- Phase 2 `copper-tts` crate / rodio in-process engine (progress bar, voice picker UI)
