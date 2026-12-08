#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10,<3.13"
# dependencies = [
#   "torch",
#   "torchaudio",
#   "torchvision",
#   "whisperx>=3.3.0",
#   "spacy>=3.8.0,<3.9.0",
#   "fr-core-news-sm @ https://github.com/explosion/spacy-models/releases/download/fr_core_news_sm-3.8.0/fr_core_news_sm-3.8.0-py3-none-any.whl",
# ]
#
# [tool.uv.sources]
# # Swap "cpu" to "cu124" below when running on an NVIDIA CUDA GPU host.
# torch = { index = "pytorch-cpu" }
# torchaudio = { index = "pytorch-cpu" }
# torchvision = { index = "pytorch-cpu" }
#
# [[tool.uv.index]]
# name = "pytorch-cpu"
# url = "https://download.pytorch.org/whl/cpu"
# explicit = true
# ///
"""Stateless local French speech analysis sidecar: audio path -> AnalysisResult JSON on stdout."""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path
from typing import Any

# PyTorch 2.6+ defaults torch.load(weights_only=True), which breaks pyannote/whisperx VAD checkpoints.
os.environ.setdefault("TORCH_FORCE_NO_WEIGHTS_ONLY_LOAD", "1")

MIN_CLIP_MS = 4_000
MAX_CLIP_MS = 12_000
PAUSE_SPLIT_MS = 450
MERGE_GAP_MAX_MS = 1_000
EDGE_PAD_MS = 80
SENTENCE_ENDINGS = (".", "!", "?", "…")
NON_LEXICAL_POS = {"PUNCT", "SPACE", "SYM"}


def log(msg: str) -> None:
    print(f"[analyze.py] {msg}", file=sys.stderr, flush=True)


def extract_aligned_words(aligned_result: dict[str, Any]) -> list[dict[str, Any]]:
    """Flatten WhisperX aligned segments into clean word-level records with interpolated bounds."""
    words: list[dict[str, Any]] = []
    for seg in aligned_result.get("segments", []):
        seg_start = float(seg.get("start", 0.0))
        seg_end = float(seg.get("end", seg_start))
        raw_words = seg.get("words") or []
        if not raw_words:
            text = (seg.get("text") or "").strip()
            if not text or seg_end <= seg_start:
                continue
            tokens = text.split()
            step = (seg_end - seg_start) / max(len(tokens), 1)
            for idx, tok in enumerate(tokens):
                w_start = seg_start + idx * step
                w_end = seg_start + (idx + 1) * step
                words.append(
                    {
                        "word": tok,
                        "start_ms": max(0, round(w_start * 1000)),
                        "end_ms": max(0, round(w_end * 1000)),
                    }
                )
            continue

        # Fill missing start/end timestamps smoothly using neighbors or segment bounds
        n = len(raw_words)
        starts: list[float | None] = [
            float(w["start"]) if w.get("start") is not None else None for w in raw_words
        ]
        ends: list[float | None] = [
            float(w["end"]) if w.get("end") is not None else None for w in raw_words
        ]
        for idx, raw_w in enumerate(raw_words):
            tok = (raw_w.get("word") or "").strip()
            if not tok:
                continue
            st = starts[idx]
            en = ends[idx]
            if st is None:
                prev_end = next(
                    (ends[j] for j in range(idx - 1, -1, -1) if ends[j] is not None),
                    seg_start,
                )
                st = prev_end
            if en is None:
                next_start = next(
                    (starts[j] for j in range(idx + 1, n) if starts[j] is not None),
                    seg_end,
                )
                en = max(st + 0.05, next_start)
            start_ms = max(0, round(st * 1000))
            end_ms = max(start_ms + 10, round(en * 1000))
            words.append({"word": tok, "start_ms": start_ms, "end_ms": end_ms})

    words.sort(key=lambda w: (w["start_ms"], w["end_ms"]))
    return words


def build_utterance_chunks(
    words: list[dict[str, Any]], duration_ms: int
) -> list[list[dict[str, Any]]]:
    """Group word timestamps into natural 4-12s utterances split on punctuation or pauses."""
    if not words:
        return []

    raw_chunks: list[list[dict[str, Any]]] = []
    current: list[dict[str, Any]] = []

    for w in words:
        if not current:
            current.append(w)
            continue

        prev = current[-1]
        gap_ms = max(0, w["start_ms"] - prev["end_ms"])
        cur_dur_ms = prev["end_ms"] - current[0]["start_ms"]
        projected_dur_ms = w["end_ms"] - current[0]["start_ms"]

        ends_sentence = prev["word"].endswith(SENTENCE_ENDINGS)

        # Skip silence/music gap by starting a fresh utterance
        if gap_ms >= MERGE_GAP_MAX_MS:
            raw_chunks.append(current)
            current = [w]
            continue

        # Natural split once we're inside the target 4-12s window
        if cur_dur_ms >= MIN_CLIP_MS and (ends_sentence or gap_ms >= PAUSE_SPLIT_MS):
            raw_chunks.append(current)
            current = [w]
            continue

        # Prevent exceeding 12s: split at best pause/clause boundary inside current chunk
        if projected_dur_ms > MAX_CLIP_MS:
            split_idx = find_best_split_index(current)
            if split_idx is not None and 0 < split_idx < len(current):
                raw_chunks.append(current[:split_idx])
                current = current[split_idx:] + [w]
            else:
                raw_chunks.append(current)
                current = [w]
            continue

        current.append(w)

    if current:
        raw_chunks.append(current)

    # Merge adjacent short chunks if close together and combined <= MAX_CLIP_MS
    merged: list[list[dict[str, Any]]] = []
    for chunk in raw_chunks:
        if not merged:
            merged.append(chunk)
            continue
        prev = merged[-1]
        prev_dur = prev[-1]["end_ms"] - prev[0]["start_ms"]
        gap = chunk[0]["start_ms"] - prev[-1]["end_ms"]
        combined_dur = chunk[-1]["end_ms"] - prev[0]["start_ms"]
        if prev_dur < MIN_CLIP_MS and gap <= MERGE_GAP_MAX_MS and combined_dur <= MAX_CLIP_MS:
            merged[-1] = prev + chunk
        else:
            merged.append(chunk)

    # Keep only valid 4-12s utterances (within audio duration)
    final_chunks: list[list[dict[str, Any]]] = []
    for chunk in merged:
        dur = chunk[-1]["end_ms"] - chunk[0]["start_ms"]
        if MIN_CLIP_MS <= dur <= MAX_CLIP_MS and chunk[0]["start_ms"] < duration_ms:
            final_chunks.append(chunk)
    return final_chunks


def find_best_split_index(words: list[dict[str, Any]]) -> int | None:
    """Find best word index to split an overly long utterance (prefers punctuation/pauses)."""
    start_ms = words[0]["start_ms"]
    best_idx: int | None = None
    best_score = -1.0
    for idx in range(1, len(words)):
        left_dur = words[idx - 1]["end_ms"] - start_ms
        if left_dur < MIN_CLIP_MS:
            continue
        gap = max(0, words[idx]["start_ms"] - words[idx - 1]["end_ms"])
        prev_word = words[idx - 1]["word"]
        score = float(gap)
        if prev_word.endswith(SENTENCE_ENDINGS):
            score += 2_000.0
        elif prev_word.endswith((",", ";", ":")):
            score += 600.0
        if score > best_score:
            best_score = score
            best_idx = idx
    return best_idx


def analyze_audio(
    audio_path: Path,
    device: str,
    compute_type: str,
    model_name: str,
    language: str,
    batch_size: int,
) -> dict[str, Any]:
    import spacy
    import torch
    import whisperx

    resolved_device = device
    if resolved_device == "auto":
        resolved_device = "cuda" if torch.cuda.is_available() else "cpu"

    resolved_compute = compute_type
    if resolved_compute == "auto":
        resolved_compute = "float16" if resolved_device == "cuda" else "int8"

    log(
        f"Loading WhisperX model={model_name} device={resolved_device} compute_type={resolved_compute}"
    )
    model = whisperx.load_model(
        model_name,
        resolved_device,
        compute_type=resolved_compute,
        language=language,
    )

    log(f"Loading audio: {audio_path}")
    audio = whisperx.load_audio(str(audio_path))
    duration_ms = round(len(audio) / 16_000.0 * 1000.0)

    log("Transcribing...")
    result = model.transcribe(audio, batch_size=batch_size, language=language)

    log(f"Running wav2vec2 forced alignment ({language})...")
    align_model, metadata = whisperx.load_align_model(
        language_code=language, device=resolved_device
    )
    aligned = whisperx.align(
        result["segments"],
        align_model,
        metadata,
        audio,
        resolved_device,
        return_char_alignments=False,
    )

    log("Loading spaCy fr_core_news_sm...")
    nlp = spacy.load("fr_core_news_sm")

    words = extract_aligned_words(aligned)
    chunks = build_utterance_chunks(words, duration_ms)
    log(f"Extracted {len(words)} aligned words -> {len(chunks)} utterances (4-12s)")

    segments: list[dict[str, Any]] = []
    for idx, chunk in enumerate(chunks):
        raw_start = chunk[0]["start_ms"]
        raw_end = chunk[-1]["end_ms"]

        prev_end = chunks[idx - 1][-1]["end_ms"] if idx > 0 else 0
        next_start = chunks[idx + 1][0]["start_ms"] if idx + 1 < len(chunks) else duration_ms

        start_ms = max(prev_end, raw_start - EDGE_PAD_MS, 0)
        end_ms = min(next_start, raw_end + EDGE_PAD_MS, duration_ms)
        if end_ms <= start_ms:
            start_ms = raw_start
            end_ms = raw_end

        text = " ".join(w["word"] for w in chunk).strip()
        if not text:
            continue

        doc = nlp(text)
        tokens = [
            {"text": tok.text, "lemma": tok.lemma_, "pos": tok.pos_}
            for tok in doc
            if not tok.is_space
        ]
        lexical_count = sum(1 for tok in doc if not tok.is_space and tok.pos_ not in NON_LEXICAL_POS)
        dur_min = max((end_ms - start_ms) / 60_000.0, 1e-6)
        wpm = round(lexical_count / dur_min, 1)

        segments.append(
            {
                "start_ms": int(start_ms),
                "end_ms": int(end_ms),
                "text": text,
                "wpm": wpm,
                "words": [
                    {
                        "word": w["word"],
                        "start_ms": int(w["start_ms"]),
                        "end_ms": int(w["end_ms"]),
                    }
                    for w in chunk
                ],
                "tokens": tokens,
            }
        )

    return {
        "language": language,
        "duration_ms": int(duration_ms),
        "segments": segments,
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Analyze French audio with WhisperX + spaCy and emit AnalysisResult JSON."
    )
    parser.add_argument("audio_path", type=Path, help="Path to local audio file")
    parser.add_argument("--device", choices=["auto", "cpu", "cuda"], default="auto")
    parser.add_argument(
        "--compute-type",
        choices=["auto", "int8", "float16", "float32"],
        default="auto",
    )
    parser.add_argument(
        "--model", choices=["tiny", "base", "small", "medium"], default="small"
    )
    parser.add_argument("--language", default="fr")
    parser.add_argument("--batch-size", type=int, default=8)
    args = parser.parse_args()

    if not args.audio_path.is_file():
        log(f"Audio file not found: {args.audio_path}")
        return 1

    # Guarantee third-party libraries cannot pollute JSON stdout
    real_stdout = sys.stdout
    sys.stdout = sys.stderr
    try:
        output = analyze_audio(
            audio_path=args.audio_path,
            device=args.device,
            compute_type=args.compute_type,
            model_name=args.model,
            language=args.language,
            batch_size=args.batch_size,
        )
    finally:
        sys.stdout = real_stdout

    real_stdout.write(json.dumps(output, ensure_ascii=False))
    real_stdout.write("\n")
    real_stdout.flush()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
