# 2026-12-02 — TTS lazy chunks (0.8.38)

Brave paste: chunkGenerator, karaoke, stream sync, mixed lang.

## Applied (Piper path)
- Lazy sentence/word-boundary chunks (`CHUNK_CHARS` 2k); continue on child exit.
- Hard cap 50k. No eager chunk array.

## Parked / N/A
- Karaoke / word spans / onboundary — Web Speech; Satellite is offline Piper.
- Streamed SmolLM2 sentence queue — page TTS, not live agent stream.
- Mixed-lang per-utterance split — single Piper voice; Strategy 1 fine.
