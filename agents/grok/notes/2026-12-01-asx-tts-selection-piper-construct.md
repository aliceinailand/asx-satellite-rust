# 2026-12-01 — TTS selection UX + Piper preference + Construct chrome (0.8.9)

## Done

- Read to Me requires selection; left = play/pause/resume; right/long-press = stop.
- Settings › General › Resume after pause.
- Prefer Piper when installed + model present; else espeak-ng / spd-say.
- Construct foot: Open | Copy | Download.

## Free TTS verdict

| Engine | Quality | Fit |
|--------|---------|-----|
| **Piper** | Neural, natural | Best free desktop upgrade; CPU OK |
| Kokoro-82M | Higher | Heavier (~80–300 MB) |
| RHVoice | Mid | Assistive, not as modern as Piper |
| espeak-ng | Robotic | Keep as fallback (already shipping) |

Piper install (Alice machine, optional): download OHF-Voice/piper1-gpl binary + `en_US-lessac-medium.onnx`; set `ASX_PIPER_MODEL` or `~/.local/share/piper/voices/…`.

## Parked next

- Python `quality_gate.py` (pyspellchecker + harper-py + there/how-come patterns) on ASX server / smol_response_pipeline.
