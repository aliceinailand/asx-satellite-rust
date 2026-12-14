# 2026-12-01 — British female Piper default + voice picker (0.8.20) + speed (0.8.21)

## Default
`en_GB-cori-medium` (Cori, female, British). Auto-download on register if Piper binary present and voice missing.

## Settings
- General › Read to Me voice — catalog of en_GB / en_US Piper voices; uninstalled rows download from Hugging Face `rhasspy/piper-voices`.
- General › Read to Me speed — 0.50×–2.00× (**default 1.25×**). Piper uses inverted `--length_scale`; espeak `-s`; spd-say `-r`.

## On disk (this host)
`~/.local/share/piper/voices/`: cori, jenny_dioco, alba, amy, lessac (+ json sidecars).

## Keys
`tts.piper_voice` and `tts.speed` in `~/.config/copper/settings.json`.
