"""Offline analyzer for BattleSync read-only Fabric observer JSONL logs.

Usage:
    py analyze.py <single.jsonl> [--pairs manual.csv] [--out report.json]

All timestamps are interpreted strictly per record (``monoUs`` integer microseconds).
Matching is performed exclusively within the same ``side`` and exact ``token``;
cross-token matching is never inferred. Manual CSV pairings map unique client
``fx_contact_cue`` tokens to unique client ``hp_first`` tokens as a cue proxy
only and never claim actual visual or physical contact.
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path
import sys
from typing import Any, Sequence

SCHEMA_VERSION = 1

VALID_SIDES = frozenset({"server", "client", "meta"})

OPTIONAL_STRING_FIELDS = (
    "ageSec",
    "count",
    "timeline",
    "pack",
    "sha256",
    "stack",
    "generation",
    "status",
)
OPTIONAL_STRING_SET = frozenset(OPTIONAL_STRING_FIELDS)

ALLOWLIST_FIELDS = (
    "seq",
    "monoUs",
    "side",
    "event",
    "token",
    "slot",
    "cast",
    "target",
    "move",
    "battle",
    "key",
    *OPTIONAL_STRING_FIELDS,
)
OPTIONAL_FIELDS = (
    "slot",
    "cast",
    "target",
    "move",
    "battle",
    "key",
    *OPTIONAL_STRING_FIELDS,
)
ALLOWLIST_SET = frozenset(ALLOWLIST_FIELDS)

REQUIRED_CSV_COLUMNS = ("fx", "animation", "group")

CUE_PROXY_DISCLAIMER = (
    "Manual fx_contact_cue to hp_first deltas are cue proxies only; "
    "never claim actual visual or physical contact."
)

# (pair_type, side, start_event, end_event)
PAIR_SPECS: tuple[tuple[str, str, str, str], ...] = (
    ("server_cast_to_effects_pass", "server", "cast", "effects_pass"),
    (
        "server_damage_dispatch_to_hp_send_request",
        "server",
        "damage_dispatch",
        "hp_send_request",
    ),
    ("client_hp_handle_to_hp_queued", "client", "hp_handle", "hp_queued"),
    (
        "client_hp_animation_start_to_hp_first",
        "client",
        "hp_animation_start",
        "hp_first",
    ),
    ("client_fx_start_to_fx_launch", "client", "fx_start", "fx_launch"),
    ("client_fx_launch_to_fx_contact_cue", "client", "fx_launch", "fx_contact_cue"),
    ("client_fx_contact_cue_to_fx_cut", "client", "fx_contact_cue", "fx_cut"),
)

# Informational same-side same-token spans emitted only when both endpoints exist
# unambiguously (never added to unmatched so step pairs are not double-counted).
SPAN_SPECS: tuple[tuple[str, str, str, str], ...] = (
    ("client_fx_start_to_fx_contact_cue", "client", "fx_start", "fx_contact_cue"),
    ("client_fx_start_to_fx_cut", "client", "fx_start", "fx_cut"),
)

# (lifecycle_name, side, expected_events_in_order)
LIFECYCLE_SPECS: tuple[tuple[str, str, tuple[str, ...]], ...] = (
    ("server_cast", "server", ("cast", "effects_pass")),
    ("server_damage", "server", ("damage_dispatch", "hp_send_request")),
    ("client_hp_packet", "client", ("hp_handle", "hp_queued")),
    ("client_hp_animation", "client", ("hp_animation_start", "hp_first")),
    ("client_fx", "client", ("fx_start", "fx_launch", "fx_contact_cue", "fx_cut")),
)

META_DROP_KEYWORDS = ("drop", "dropped", "overflow", "lost")


def _is_strict_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _is_non_empty_str(value: Any) -> bool:
    return isinstance(value, str) and value != ""


def _preview_text(text: str, limit: int = 120) -> str:
    if len(text) <= limit:
        return text
    return text[:limit] + "..."


def _looks_truncated_json(text: str, err: json.JSONDecodeError, is_last_non_empty: bool) -> bool:
    msg = err.msg
    if "Unterminated string" in msg:
        return True
    if msg.startswith("Expecting") and err.pos >= max(len(text) - 1, 0):
        return True
    if is_last_non_empty and text.startswith("{") and not text.endswith("}"):
        return True
    if text.startswith("{") and text.count("{") > text.count("}"):
        return True
    return False


def _nearest_rank_percentile(sorted_values: Sequence[float], percentile: int) -> float:
    if not sorted_values:
        raise ValueError("Cannot compute percentile of empty sequence.")
    n = len(sorted_values)
    # Exact integer ceiling of (percentile / 100) * n, clamped to [1, n].
    rank = (percentile * n + 99) // 100
    rank = max(1, min(n, rank))
    return sorted_values[rank - 1]


def _compute_delta_stats(delta_us_list: Sequence[int]) -> dict[str, Any]:
    sorted_us = sorted(delta_us_list)
    sorted_ms = [v / 1000.0 for v in sorted_us]
    return {
        "count": len(sorted_us),
        "early_count": sum(1 for v in sorted_us if v < 0),
        "zero_count": sum(1 for v in sorted_us if v == 0),
        "late_count": sum(1 for v in sorted_us if v > 0),
        "min_ms": sorted_ms[0],
        "p50_ms": _nearest_rank_percentile(sorted_ms, 50),
        "p95_ms": _nearest_rank_percentile(sorted_ms, 95),
        "max_ms": sorted_ms[-1],
    }


def _find_seq_gaps(seqs: Sequence[int]) -> list[dict[str, int]]:
    unique_sorted = sorted(set(seqs))
    gaps: list[dict[str, int]] = []
    for prev_seq, curr_seq in zip(unique_sorted, unique_sorted[1:]):
        diff = curr_seq - prev_seq
        if diff > 1:
            gaps.append(
                {
                    "start_seq": prev_seq + 1,
                    "end_seq": curr_seq - 1,
                    "missing_count": diff - 1,
                }
            )
    return gaps


def _sanitize_event(raw: dict[str, Any]) -> tuple[dict[str, Any], int]:
    sanitized: dict[str, Any] = {}
    extra_count = 0
    for key in raw:
        if key not in ALLOWLIST_SET:
            extra_count += 1
    for field in ALLOWLIST_FIELDS:
        if field in raw and raw[field] is not None:
            sanitized[field] = raw[field]
    return sanitized, extra_count


def _parse_jsonl(
    jsonl_path: Path,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]], list[dict[str, Any]], dict[str, int]]:
    raw_bytes = jsonl_path.read_bytes()
    raw_lines = raw_bytes.splitlines()

    last_non_empty_idx = -1
    for idx in range(len(raw_lines) - 1, -1, -1):
        if raw_lines[idx].strip():
            last_non_empty_idx = idx
            break

    valid_records: list[dict[str, Any]] = []
    parse_issues: list[dict[str, Any]] = []
    schema_errors: list[dict[str, Any]] = []
    stats = {
        "total_lines": len(raw_lines),
        "blank_lines": 0,
        "parsed_records": 0,
        "truncated_line_count": 0,
        "stripped_extra_field_count": 0,
    }

    for idx, line_bytes in enumerate(raw_lines):
        line_number = idx + 1
        if not line_bytes.strip():
            stats["blank_lines"] += 1
            continue

        try:
            line_text = line_bytes.decode("utf-8")
        except UnicodeDecodeError as exc:
            parse_issues.append(
                {
                    "line": line_number,
                    "kind": "invalid_utf8",
                    "truncated": idx == last_non_empty_idx,
                    "error": str(exc),
                }
            )
            if idx == last_non_empty_idx:
                stats["truncated_line_count"] += 1
            continue

        stripped = line_text.strip()
        try:
            parsed = json.loads(stripped)
        except json.JSONDecodeError as exc:
            is_truncated = _looks_truncated_json(stripped, exc, idx == last_non_empty_idx)
            if is_truncated:
                stats["truncated_line_count"] += 1
            parse_issues.append(
                {
                    "line": line_number,
                    "kind": "truncated_json" if is_truncated else "malformed_json",
                    "truncated": is_truncated,
                    "error": exc.msg,
                    "preview": _preview_text(stripped),
                }
            )
            continue

        if not isinstance(parsed, dict):
            parse_issues.append(
                {
                    "line": line_number,
                    "kind": "non_object_json",
                    "truncated": False,
                    "actual_type": type(parsed).__name__,
                }
            )
            continue

        stats["parsed_records"] += 1
        sanitized, extra_count = _sanitize_event(parsed)
        stats["stripped_extra_field_count"] += extra_count

        errors: list[str] = []
        seq = sanitized.get("seq")
        mono_us = sanitized.get("monoUs")
        side = sanitized.get("side")
        event = sanitized.get("event")
        token = sanitized.get("token")

        if not _is_strict_int(seq):
            errors.append("seq_must_be_int")
        if not _is_strict_int(mono_us):
            errors.append("monoUs_must_be_int")
        if side not in VALID_SIDES:
            errors.append("invalid_side")
        if not _is_non_empty_str(event):
            errors.append("event_must_be_non_empty_string")

        if side in {"server", "client"}:
            if not _is_non_empty_str(token):
                errors.append("token_must_be_non_empty_string")
            elif token.strip().lower() == "unknown":
                errors.append("token_must_not_be_unknown")
        elif side == "meta":
            if "token" in sanitized and not isinstance(token, str):
                errors.append("token_must_be_string")

        for opt in OPTIONAL_FIELDS:
            if opt not in sanitized:
                continue
            value = sanitized[opt]
            if opt in OPTIONAL_STRING_SET:
                if not isinstance(value, str):
                    errors.append(f"optional_{opt}_invalid_type")
            elif isinstance(value, bool) or not isinstance(value, (str, int)):
                errors.append(f"optional_{opt}_invalid_type")

        if errors:
            schema_errors.append(
                {
                    "line": line_number,
                    "errors": errors,
                    "partial_event": {
                        k: v for k, v in sanitized.items() if k in ALLOWLIST_SET
                    },
                }
            )
            continue

        valid_records.append({"_line": line_number, "event": sanitized})

    return valid_records, parse_issues, schema_errors, stats


def _build_counts(events: Sequence[dict[str, Any]]) -> dict[str, dict[str, int]]:
    by_side: Counter[str] = Counter()
    by_event: Counter[str] = Counter()
    by_side_event: Counter[str] = Counter()
    for ev in events:
        side = ev["side"]
        event_name = ev["event"]
        by_side[side] += 1
        by_event[event_name] += 1
        by_side_event[f"{side}:{event_name}"] += 1
    return {
        "by_side": dict(sorted(by_side.items())),
        "by_event": dict(sorted(by_event.items())),
        "by_side_event": dict(sorted(by_side_event.items())),
    }


def _detect_drops(records: Sequence[dict[str, Any]]) -> dict[str, Any]:
    seq_entries: dict[int, list[dict[str, Any]]] = defaultdict(list)
    side_seqs: dict[str, list[int]] = defaultdict(list)
    meta_drop_events: list[dict[str, Any]] = []

    for rec in records:
        ev = rec["event"]
        seq = ev["seq"]
        side = ev["side"]
        seq_entries[seq].append(ev)
        side_seqs[side].append(seq)
        if side == "meta":
            lowered = ev["event"].lower()
            if any(kw in lowered for kw in META_DROP_KEYWORDS):
                meta_drop_events.append(dict(ev))

    duplicate_seqs: list[dict[str, Any]] = []
    cross_side_seq_overlap = False
    for seq in sorted(seq_entries):
        group = seq_entries[seq]
        if len(group) > 1:
            sides = sorted({g["side"] for g in group})
            if len(sides) > 1:
                cross_side_seq_overlap = True
            duplicate_seqs.append(
                {
                    "seq": seq,
                    "count": len(group),
                    "sides": sides,
                    "same_side": len(sides) == 1,
                    "events": [g["event"] for g in group],
                }
            )

    if not records:
        seq_mode = "none"
        global_seq_gaps: list[dict[str, int]] = []
        per_side_seq_gaps: dict[str, list[dict[str, int]]] = {}
        dropped_seq_count = 0
    elif cross_side_seq_overlap:
        seq_mode = "per_side"
        global_seq_gaps = []
        per_side_seq_gaps = {}
        dropped_seq_count = 0
        for side in sorted(side_seqs):
            gaps = _find_seq_gaps(side_seqs[side])
            if gaps:
                per_side_seq_gaps[side] = gaps
                dropped_seq_count += sum(g["missing_count"] for g in gaps)
    else:
        seq_mode = "global"
        global_seq_gaps = _find_seq_gaps(list(seq_entries.keys()))
        per_side_seq_gaps = {}
        dropped_seq_count = sum(g["missing_count"] for g in global_seq_gaps)

    detected = bool(global_seq_gaps or per_side_seq_gaps or meta_drop_events)
    all_seqs = list(seq_entries.keys())
    return {
        "detected": detected,
        "seq_mode": seq_mode,
        "first_seq": min(all_seqs) if all_seqs else None,
        "last_seq": max(all_seqs) if all_seqs else None,
        "dropped_seq_count": dropped_seq_count,
        "global_seq_gaps": global_seq_gaps,
        "per_side_seq_gaps": per_side_seq_gaps,
        "duplicate_seqs": duplicate_seqs,
        "meta_drop_events": meta_drop_events,
    }


def _match_same_side_token_durations(
    records: Sequence[dict[str, Any]],
) -> tuple[
    list[dict[str, Any]],
    list[dict[str, Any]],
    list[dict[str, Any]],
    list[dict[str, Any]],
]:
    by_side_token_event: dict[tuple[str, str, str], list[dict[str, Any]]] = defaultdict(list)
    by_side_token_events_present: dict[tuple[str, str], set[str]] = defaultdict(set)
    standalone_target_events: list[dict[str, Any]] = []

    for rec in records:
        ev = rec["event"]
        side = ev["side"]
        if side not in {"server", "client"}:
            continue
        token = ev["token"]
        event_name = ev["event"]
        by_side_token_event[(side, token, event_name)].append(ev)
        by_side_token_events_present[(side, token)].add(event_name)
        if side == "server" and event_name == "hp_write":
            standalone_target_events.append(dict(ev))

    matched: list[dict[str, Any]] = []
    unmatched: list[dict[str, Any]] = []

    for pair_type, side, start_event, end_event in PAIR_SPECS:
        tokens = sorted(
            {
                token
                for (s, token), ev_set in by_side_token_events_present.items()
                if s == side and (start_event in ev_set or end_event in ev_set)
            }
        )
        for token in tokens:
            starts = by_side_token_event.get((side, token, start_event), [])
            ends = by_side_token_event.get((side, token, end_event), [])

            if not starts:
                unmatched.append(
                    {
                        "pair_type": pair_type,
                        "side": side,
                        "token": token,
                        "start_event": start_event,
                        "end_event": end_event,
                        "reason": "missing_start_event",
                        "present_start_seqs": [],
                        "present_end_seqs": [e["seq"] for e in ends],
                    }
                )
                continue
            if not ends:
                unmatched.append(
                    {
                        "pair_type": pair_type,
                        "side": side,
                        "token": token,
                        "start_event": start_event,
                        "end_event": end_event,
                        "reason": "missing_end_event",
                        "present_start_seqs": [s["seq"] for s in starts],
                        "present_end_seqs": [],
                    }
                )
                continue
            if len(starts) > 1 or len(ends) > 1:
                if len(starts) > 1 and len(ends) > 1:
                    reason = "ambiguous_duplicate_both"
                elif len(starts) > 1:
                    reason = "ambiguous_duplicate_start"
                else:
                    reason = "ambiguous_duplicate_end"
                unmatched.append(
                    {
                        "pair_type": pair_type,
                        "side": side,
                        "token": token,
                        "start_event": start_event,
                        "end_event": end_event,
                        "reason": reason,
                        "present_start_seqs": [s["seq"] for s in starts],
                        "present_end_seqs": [e["seq"] for e in ends],
                    }
                )
                continue

            start_ev = starts[0]
            end_ev = ends[0]

            # Optional cast consistency check for damage_dispatch -> hp_send_request.
            start_cast = start_ev.get("cast")
            end_cast = end_ev.get("cast")
            if (
                pair_type == "server_damage_dispatch_to_hp_send_request"
                and start_cast is not None
                and end_cast is not None
                and start_cast != end_cast
            ):
                unmatched.append(
                    {
                        "pair_type": pair_type,
                        "side": side,
                        "token": token,
                        "start_event": start_event,
                        "end_event": end_event,
                        "reason": "cast_field_mismatch",
                        "start_cast": start_cast,
                        "end_cast": end_cast,
                        "present_start_seqs": [start_ev["seq"]],
                        "present_end_seqs": [end_ev["seq"]],
                    }
                )
                continue

            delta_us = end_ev["monoUs"] - start_ev["monoUs"]
            entry: dict[str, Any] = {
                "pair_type": pair_type,
                "side": side,
                "token": token,
                "start_event": start_event,
                "end_event": end_event,
                "start_seq": start_ev["seq"],
                "end_seq": end_ev["seq"],
                "start_monoUs": start_ev["monoUs"],
                "end_monoUs": end_ev["monoUs"],
                "delta_us": delta_us,
                "delta_ms": delta_us / 1000.0,
                "negative_duration": delta_us < 0,
                "out_of_order_seq": end_ev["seq"] < start_ev["seq"],
            }
            if pair_type == "server_damage_dispatch_to_hp_send_request":
                if start_cast is not None and end_cast is not None:
                    entry["cast"] = start_cast
                elif start_cast is not None or end_cast is not None:
                    entry["cast"] = start_cast if start_cast is not None else end_cast
                    entry["partial_cast_field"] = True
            matched.append(entry)

    spans: list[dict[str, Any]] = []
    for pair_type, side, start_event, end_event in SPAN_SPECS:
        tokens = sorted(
            {
                token
                for (s, token), ev_set in by_side_token_events_present.items()
                if s == side and start_event in ev_set and end_event in ev_set
            }
        )
        for token in tokens:
            starts = by_side_token_event.get((side, token, start_event), [])
            ends = by_side_token_event.get((side, token, end_event), [])
            if len(starts) != 1 or len(ends) != 1:
                continue
            start_ev = starts[0]
            end_ev = ends[0]
            delta_us = end_ev["monoUs"] - start_ev["monoUs"]
            spans.append(
                {
                    "pair_type": pair_type,
                    "side": side,
                    "token": token,
                    "start_event": start_event,
                    "end_event": end_event,
                    "start_seq": start_ev["seq"],
                    "end_seq": end_ev["seq"],
                    "start_monoUs": start_ev["monoUs"],
                    "end_monoUs": end_ev["monoUs"],
                    "delta_us": delta_us,
                    "delta_ms": delta_us / 1000.0,
                    "negative_duration": delta_us < 0,
                    "out_of_order_seq": end_ev["seq"] < start_ev["seq"],
                }
            )

    return matched, unmatched, spans, standalone_target_events


def _summarize_durations(matched: Sequence[dict[str, Any]]) -> dict[str, dict[str, Any]]:
    grouped: dict[str, list[int]] = defaultdict(list)
    for item in matched:
        grouped[item["pair_type"]].append(item["delta_us"])
    summary: dict[str, dict[str, Any]] = {}
    for pair_type in sorted(grouped):
        summary[pair_type] = _compute_delta_stats(grouped[pair_type])
    return summary


def _find_missing_events(records: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    events_by_side_token: dict[tuple[str, str], set[str]] = defaultdict(set)
    for rec in records:
        ev = rec["event"]
        if ev["side"] in {"server", "client"}:
            events_by_side_token[(ev["side"], ev["token"])].add(ev["event"])

    missing_items: list[dict[str, Any]] = []
    for lifecycle_name, side, expected_tuple in LIFECYCLE_SPECS:
        expected_set = set(expected_tuple)
        tokens = sorted(
            {
                token
                for (s, token), present in events_by_side_token.items()
                if s == side and (present & expected_set)
            }
        )
        for token in tokens:
            present = events_by_side_token[(side, token)]
            missing = [e for e in expected_tuple if e not in present]
            if missing:
                present_ordered = [e for e in expected_tuple if e in present]
                missing_items.append(
                    {
                        "side": side,
                        "lifecycle": lifecycle_name,
                        "token": token,
                        "present_events": present_ordered,
                        "missing_events": missing,
                    }
                )
    return missing_items


def _find_timestamp_issues(
    records: Sequence[dict[str, Any]],
    matched_durations: Sequence[dict[str, Any]],
) -> dict[str, list[dict[str, Any]]]:
    negative_timestamps: list[dict[str, Any]] = []
    by_side_seq: dict[str, list[dict[str, Any]]] = defaultdict(list)
    by_side_mono: dict[tuple[str, int], list[dict[str, Any]]] = defaultdict(list)
    by_mono_all: dict[int, list[dict[str, Any]]] = defaultdict(list)

    for rec in records:
        ev = rec["event"]
        mono_us = ev["monoUs"]
        side = ev["side"]
        if mono_us < 0:
            negative_timestamps.append(
                {
                    "seq": ev["seq"],
                    "monoUs": mono_us,
                    "side": side,
                    "event": ev["event"],
                    "token": ev.get("token"),
                }
            )
        by_side_seq[side].append(ev)
        by_side_mono[(side, mono_us)].append(ev)
        by_mono_all[mono_us].append(ev)

    backward_mono_steps: list[dict[str, Any]] = []
    for side in sorted(by_side_seq):
        ordered = sorted(by_side_seq[side], key=lambda e: (e["seq"], e["monoUs"]))
        for prev_ev, curr_ev in zip(ordered, ordered[1:]):
            if curr_ev["monoUs"] < prev_ev["monoUs"]:
                backward_mono_steps.append(
                    {
                        "side": side,
                        "prev_seq": prev_ev["seq"],
                        "curr_seq": curr_ev["seq"],
                        "prev_monoUs": prev_ev["monoUs"],
                        "curr_monoUs": curr_ev["monoUs"],
                        "delta_us": curr_ev["monoUs"] - prev_ev["monoUs"],
                    }
                )

    duplicate_timestamps: list[dict[str, Any]] = []
    for (side, mono_us) in sorted(by_side_mono):
        group = by_side_mono[(side, mono_us)]
        if len(group) > 1:
            duplicate_timestamps.append(
                {
                    "side": side,
                    "monoUs": mono_us,
                    "count": len(group),
                    "seqs": [g["seq"] for g in group],
                    "events": [g["event"] for g in group],
                }
            )

    cross_side_same_timestamps: list[dict[str, Any]] = []
    for mono_us in sorted(by_mono_all):
        group = by_mono_all[mono_us]
        sides = sorted({g["side"] for g in group})
        if len(sides) > 1:
            cross_side_same_timestamps.append(
                {
                    "monoUs": mono_us,
                    "sides": sides,
                    "count": len(group),
                    "seqs": [g["seq"] for g in group],
                }
            )

    negative_durations = [
        {
            "pair_type": d["pair_type"],
            "side": d["side"],
            "token": d["token"],
            "start_monoUs": d["start_monoUs"],
            "end_monoUs": d["end_monoUs"],
            "delta_us": d["delta_us"],
            "delta_ms": d["delta_ms"],
        }
        for d in matched_durations
        if d["negative_duration"]
    ]

    return {
        "negative_timestamps": negative_timestamps,
        "backward_mono_steps": backward_mono_steps,
        "negative_durations": negative_durations,
        "duplicate_timestamps": duplicate_timestamps,
        "cross_side_same_timestamps": cross_side_same_timestamps,
    }


def _evaluate_manual_pairs(
    records: Sequence[dict[str, Any]],
    pairs_path: Path | None,
) -> dict[str, Any]:
    fx_cue_events: dict[str, list[dict[str, Any]]] = defaultdict(list)
    hp_first_events: dict[str, list[dict[str, Any]]] = defaultdict(list)

    for rec in records:
        ev = rec["event"]
        if ev["side"] != "client":
            continue
        if ev["event"] == "fx_contact_cue":
            fx_cue_events[ev["token"]].append(ev)
        elif ev["event"] == "hp_first":
            hp_first_events[ev["token"]].append(ev)

    all_fx_tokens = sorted(fx_cue_events.keys())
    all_anim_tokens = sorted(hp_first_events.keys())

    result: dict[str, Any] = {
        "provided": pairs_path is not None,
        "metric": "hp_first_minus_fx_contact_cue_ms",
        "percentile_method": "nearest_rank",
        "measurement_basis": "cue_proxy_only",
        "disclaimer": CUE_PROXY_DISCLAIMER,
        "accepted": [],
        "rejected": [],
        "unmapped_fx_contact_cue_tokens": [],
        "unmapped_hp_first_tokens": [],
        "unmapped_counts": {"fx_contact_cue": 0, "hp_first": 0},
        "groups": {},
        "overall": None,
    }

    if pairs_path is None:
        result["unmapped_fx_contact_cue_tokens"] = all_fx_tokens
        result["unmapped_hp_first_tokens"] = all_anim_tokens
        result["unmapped_counts"] = {
            "fx_contact_cue": len(all_fx_tokens),
            "hp_first": len(all_anim_tokens),
        }
        return result

    used_fx: set[str] = set()
    used_anim: set[str] = set()
    used_pairs: set[tuple[str, str]] = set()
    accepted: list[dict[str, Any]] = []
    rejected: list[dict[str, Any]] = []

    with pairs_path.open("r", encoding="utf-8-sig", newline="") as handle:
        reader = csv.DictReader(handle)
        if reader.fieldnames is None:
            raise ValueError(f"Manual pairs CSV has no header row: {pairs_path}")
        normalized_headers = [name.strip() for name in reader.fieldnames if name is not None]
        missing_cols = [col for col in REQUIRED_CSV_COLUMNS if col not in normalized_headers]
        if missing_cols:
            raise ValueError(
                f"Manual pairs CSV missing required columns {missing_cols}: {pairs_path}"
            )
        header_map = {
            name: name.strip() for name in reader.fieldnames if name is not None
        }

        for row_idx, raw_row in enumerate(reader, start=2):
            row: dict[str, str] = {}
            for orig_key, val in raw_row.items():
                if orig_key is None:
                    continue
                norm_key = header_map[orig_key]
                row[norm_key] = val.strip() if isinstance(val, str) else ""

            if not any(row.get(col, "") for col in REQUIRED_CSV_COLUMNS):
                continue

            fx_token = row.get("fx", "")
            anim_token = row.get("animation", "")
            group = row.get("group", "")

            if not fx_token or not anim_token or not group:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "empty_required_field",
                    }
                )
                continue

            if (fx_token, anim_token) in used_pairs:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "duplicate_pair",
                    }
                )
                continue
            if fx_token in used_fx:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "duplicate_fx_token",
                    }
                )
                continue
            if anim_token in used_anim:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "duplicate_animation_token",
                    }
                )
                continue

            fx_matches = fx_cue_events.get(fx_token, [])
            anim_matches = hp_first_events.get(anim_token, [])

            if not fx_matches:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "unknown_fx_contact_cue_token",
                    }
                )
                continue
            if not anim_matches:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "unknown_hp_first_token",
                    }
                )
                continue
            if len(fx_matches) > 1:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "ambiguous_fx_contact_cue_token",
                    }
                )
                continue
            if len(anim_matches) > 1:
                rejected.append(
                    {
                        "row": row_idx,
                        "fx": fx_token,
                        "animation": anim_token,
                        "group": group,
                        "reason": "ambiguous_hp_first_token",
                    }
                )
                continue

            fx_ev = fx_matches[0]
            anim_ev = anim_matches[0]
            delta_us = anim_ev["monoUs"] - fx_ev["monoUs"]

            used_fx.add(fx_token)
            used_anim.add(anim_token)
            used_pairs.add((fx_token, anim_token))

            accepted.append(
                {
                    "row": row_idx,
                    "fx": fx_token,
                    "animation": anim_token,
                    "group": group,
                    "fx_contact_cue_seq": fx_ev["seq"],
                    "hp_first_seq": anim_ev["seq"],
                    "fx_contact_cue_monoUs": fx_ev["monoUs"],
                    "hp_first_monoUs": anim_ev["monoUs"],
                    "delta_us": delta_us,
                    "delta_ms": delta_us / 1000.0,
                    "early": delta_us < 0,
                }
            )

    grouped_deltas: dict[str, list[int]] = defaultdict(list)
    for item in accepted:
        grouped_deltas[item["group"]].append(item["delta_us"])

    groups_summary: dict[str, dict[str, Any]] = {}
    for group_name in sorted(grouped_deltas):
        groups_summary[group_name] = _compute_delta_stats(grouped_deltas[group_name])

    unmapped_fx = [t for t in all_fx_tokens if t not in used_fx]
    unmapped_anim = [t for t in all_anim_tokens if t not in used_anim]

    result["accepted"] = accepted
    result["rejected"] = rejected
    result["unmapped_fx_contact_cue_tokens"] = unmapped_fx
    result["unmapped_hp_first_tokens"] = unmapped_anim
    result["unmapped_counts"] = {
        "fx_contact_cue": len(unmapped_fx),
        "hp_first": len(unmapped_anim),
    }
    result["groups"] = groups_summary
    result["overall"] = (
        _compute_delta_stats([item["delta_us"] for item in accepted])
        if accepted
        else None
    )
    return result


def analyze_file(jsonl_path: Path, pairs_path: Path | None = None) -> dict[str, Any]:
    """Analyze a single JSONL observer run and optional manual CSV pair mapping."""
    valid_records, parse_issues, schema_errors, parse_stats = _parse_jsonl(jsonl_path)

    chronological_records = sorted(
        valid_records,
        key=lambda rec: (rec["event"]["monoUs"], rec["event"]["seq"], rec["_line"]),
    )
    events_table = [dict(rec["event"]) for rec in chronological_records]

    counts = _build_counts(events_table)
    drops = _detect_drops(valid_records)
    matched, unmatched, spans, standalone_targets = _match_same_side_token_durations(
        valid_records
    )
    missing_events = _find_missing_events(valid_records)
    timestamp_issues = _find_timestamp_issues(valid_records, matched)
    manual_pairs = _evaluate_manual_pairs(valid_records, pairs_path)

    has_parse_errors = bool(parse_issues)
    has_truncated_lines = parse_stats["truncated_line_count"] > 0
    has_schema_errors = bool(schema_errors)
    has_drops = drops["detected"]
    has_missing_events = bool(missing_events)
    has_timestamp_issues = bool(
        timestamp_issues["negative_timestamps"]
        or timestamp_issues["backward_mono_steps"]
        or timestamp_issues["negative_durations"]
        or timestamp_issues["duplicate_timestamps"]
    )
    has_unmatched_durations = bool(unmatched)
    has_rejected_pairs = bool(manual_pairs["rejected"])

    incomplete_or_truncated = (
        has_parse_errors
        or has_truncated_lines
        or has_schema_errors
        or has_drops
        or len(valid_records) == 0
    )

    return {
        "schema_version": SCHEMA_VERSION,
        "source_file": jsonl_path.name,
        "pairs_file": pairs_path.name if pairs_path is not None else None,
        "measurement_basis": "cue_proxy_only",
        "disclaimer": CUE_PROXY_DISCLAIMER,
        "completeness": {
            "incomplete_or_truncated": incomplete_or_truncated,
            "has_parse_errors": has_parse_errors,
            "has_truncated_lines": has_truncated_lines,
            "has_schema_errors": has_schema_errors,
            "has_drops": has_drops,
            "has_missing_events": has_missing_events,
            "has_timestamp_issues": has_timestamp_issues,
            "has_unmatched_durations": has_unmatched_durations,
            "has_rejected_pairs": has_rejected_pairs,
        },
        "summary": {
            "total_lines": parse_stats["total_lines"],
            "blank_lines": parse_stats["blank_lines"],
            "parsed_records": parse_stats["parsed_records"],
            "valid_events": len(valid_records),
            "parse_error_count": len(parse_issues),
            "truncated_line_count": parse_stats["truncated_line_count"],
            "schema_error_count": len(schema_errors),
            "stripped_extra_field_count": parse_stats["stripped_extra_field_count"],
            "dropped_seq_count": drops["dropped_seq_count"],
            "meta_drop_event_count": len(drops["meta_drop_events"]),
        },
        "counts": counts,
        "events": events_table,
        "durations": {
            "matched": matched,
            "unmatched": unmatched,
            "spans": spans,
            "summary_by_pair_type": _summarize_durations(matched),
            "standalone_target_events": standalone_targets,
        },
        "missing_events": missing_events,
        "timestamp_issues": timestamp_issues,
        "drops": drops,
        "parse_issues": parse_issues,
        "schema_errors": schema_errors,
        "manual_pairs": manual_pairs,
    }


def _build_arg_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Analyze a single BattleSync observer JSONL log with optional "
            "human-verified manual CSV pairing (cue proxy only)."
        )
    )
    parser.add_argument("jsonl", type=Path, help="Path to single UTF-8 JSONL run log.")
    parser.add_argument(
        "--pairs",
        type=Path,
        default=None,
        help="Optional CSV mapping unique client fx,animation,group tokens.",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        help="Optional output path for JSON report (prints to stdout if omitted).",
    )
    return parser


def _is_same_path(candidate: Path, target: Path) -> bool:
    if candidate.exists() and target.exists():
        try:
            if candidate.samefile(target):
                return True
        except OSError:
            pass
    return candidate.resolve() == target.resolve()


def main(argv: Sequence[str] | None = None) -> int:
    parser = _build_arg_parser()
    args = parser.parse_args(argv)

    if not args.jsonl.is_file():
        print(f"Error: JSONL file not found: {args.jsonl}", file=sys.stderr)
        return 2
    if args.pairs is not None and not args.pairs.is_file():
        print(f"Error: Manual pairs CSV file not found: {args.pairs}", file=sys.stderr)
        return 2
    if args.out is not None:
        if _is_same_path(args.out, args.jsonl):
            print(
                f"Error: Output path must not overwrite input JSONL file: {args.out}",
                file=sys.stderr,
            )
            return 2
        if args.pairs is not None and _is_same_path(args.out, args.pairs):
            print(
                f"Error: Output path must not overwrite manual pairs CSV file: {args.out}",
                file=sys.stderr,
            )
            return 2

    try:
        report = analyze_file(args.jsonl, args.pairs)
    except (OSError, ValueError, csv.Error, UnicodeDecodeError) as exc:
        print(f"Error: {exc}", file=sys.stderr)
        return 2

    rendered = json.dumps(report, indent=2, ensure_ascii=False)
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(rendered + "\n", encoding="utf-8")
        print(f"Report written to {args.out}")
    else:
        print(rendered)

    if report["completeness"]["has_rejected_pairs"]:
        print(
            f"Warning: {len(report['manual_pairs']['rejected'])} manual pair row(s) rejected.",
            file=sys.stderr,
        )
    if report["completeness"]["incomplete_or_truncated"]:
        print(
            "Warning: run flagged as incomplete, truncated, or having drops/errors.",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
