"""Unit tests for BattleSync analyze.py (Python 3.11 stdlib unittest)."""

from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest

import analyze


def _write_jsonl(path: Path, records: list[dict | str]) -> None:
    lines: list[str] = []
    for item in records:
        if isinstance(item, str):
            lines.append(item)
        else:
            lines.append(json.dumps(item, ensure_ascii=False))
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def _write_csv(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8")


class BattleSyncAnalyzerTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_valid_run_and_allowlist_and_manual_pairs(self) -> None:
        jsonl_path = self.tmp_dir / "valid.jsonl"
        csv_path = self.tmp_dir / "pairs.csv"

        _write_jsonl(
            jsonl_path,
            [
                {
                    "seq": 2,
                    "monoUs": 2000,
                    "side": "server",
                    "event": "effects_pass",
                    "token": "cast-1",
                    "cast": "cast-1",
                    "move": "tackle",
                    "secret_player_name": "Red",
                },
                {
                    "seq": 1,
                    "monoUs": 1000,
                    "side": "server",
                    "event": "cast",
                    "token": "cast-1",
                    "cast": "cast-1",
                    "slot": 0,
                    "move": "tackle",
                    "battle": "b-1",
                    "key": "k-1",
                    "coords": [1, 2, 3],
                },
                {
                    "seq": 3,
                    "monoUs": 3000,
                    "side": "server",
                    "event": "damage_dispatch",
                    "token": "dmg-1",
                    "cast": "cast-1",
                },
                {
                    "seq": 4,
                    "monoUs": 3600,
                    "side": "server",
                    "event": "hp_send_request",
                    "token": "dmg-1",
                    "cast": "cast-1",
                },
                {
                    "seq": 5,
                    "monoUs": 4000,
                    "side": "server",
                    "event": "hp_write",
                    "token": "tgt-1",
                    "target": "mon-2",
                },
                {
                    "seq": 6,
                    "monoUs": 5000,
                    "side": "client",
                    "event": "hp_handle",
                    "token": "pkt-1",
                },
                {
                    "seq": 7,
                    "monoUs": 5250,
                    "side": "client",
                    "event": "hp_queued",
                    "token": "pkt-1",
                },
                {
                    "seq": 8,
                    "monoUs": 6000,
                    "side": "client",
                    "event": "fx_start",
                    "token": "fx-1",
                },
                {
                    "seq": 9,
                    "monoUs": 6500,
                    "side": "client",
                    "event": "fx_launch",
                    "token": "fx-1",
                },
                {
                    "seq": 10,
                    "monoUs": 9000,
                    "side": "client",
                    "event": "hp_animation_start",
                    "token": "anim-1",
                },
                {
                    "seq": 11,
                    "monoUs": 10000,
                    "side": "client",
                    "event": "fx_contact_cue",
                    "token": "fx-1",
                },
                {
                    "seq": 12,
                    "monoUs": 11500,
                    "side": "client",
                    "event": "fx_cut",
                    "token": "fx-1",
                },
                {
                    "seq": 13,
                    "monoUs": 12500,
                    "side": "client",
                    "event": "hp_first",
                    "token": "anim-1",
                },
            ],
        )
        _write_csv(csv_path, "fx,animation,group\nfx-1,anim-1,melee\n")

        report = analyze.analyze_file(jsonl_path, csv_path)

        # Completeness flags clean.
        comp = report["completeness"]
        self.assertFalse(comp["incomplete_or_truncated"])
        self.assertFalse(comp["has_parse_errors"])
        self.assertFalse(comp["has_truncated_lines"])
        self.assertFalse(comp["has_schema_errors"])
        self.assertFalse(comp["has_drops"])
        self.assertFalse(comp["has_missing_events"])
        self.assertFalse(comp["has_timestamp_issues"])
        self.assertFalse(comp["has_unmatched_durations"])
        self.assertFalse(comp["has_rejected_pairs"])

        # Allowlist strictly enforced and extra fields stripped.
        self.assertEqual(report["summary"]["stripped_extra_field_count"], 2)
        for ev in report["events"]:
            self.assertTrue(set(ev.keys()).issubset(analyze.ALLOWLIST_SET))
            self.assertNotIn("secret_player_name", ev)
            self.assertNotIn("coords", ev)

        # Chronological ordering by monoUs.
        monos = [ev["monoUs"] for ev in report["events"]]
        self.assertEqual(monos, sorted(monos))

        # Matched durations.
        by_type = {d["pair_type"]: d for d in report["durations"]["matched"]}
        self.assertEqual(by_type["server_cast_to_effects_pass"]["delta_ms"], 1.0)
        self.assertEqual(
            by_type["server_damage_dispatch_to_hp_send_request"]["delta_ms"], 0.6
        )
        self.assertEqual(
            by_type["server_damage_dispatch_to_hp_send_request"]["cast"], "cast-1"
        )
        self.assertEqual(by_type["client_hp_handle_to_hp_queued"]["delta_ms"], 0.25)
        self.assertEqual(
            by_type["client_hp_animation_start_to_hp_first"]["delta_ms"], 3.5
        )
        self.assertEqual(by_type["client_fx_start_to_fx_launch"]["delta_ms"], 0.5)
        self.assertEqual(by_type["client_fx_launch_to_fx_contact_cue"]["delta_ms"], 3.5)
        self.assertEqual(by_type["client_fx_contact_cue_to_fx_cut"]["delta_ms"], 1.5)

        # Standalone target event preserved separately.
        self.assertEqual(len(report["durations"]["standalone_target_events"]), 1)
        self.assertEqual(
            report["durations"]["standalone_target_events"][0]["token"], "tgt-1"
        )

        # Informational FX spans.
        spans = {s["pair_type"]: s for s in report["durations"]["spans"]}
        self.assertEqual(spans["client_fx_start_to_fx_contact_cue"]["delta_ms"], 4.0)
        self.assertEqual(spans["client_fx_start_to_fx_cut"]["delta_ms"], 5.5)

        # Manual pair cue proxy stats.
        mp = report["manual_pairs"]
        self.assertTrue(mp["provided"])
        self.assertEqual(mp["measurement_basis"], "cue_proxy_only")
        self.assertIn("cue prox", mp["disclaimer"].lower())
        self.assertEqual(len(mp["accepted"]), 1)
        self.assertEqual(mp["accepted"][0]["delta_ms"], 2.5)
        self.assertEqual(mp["unmapped_counts"], {"fx_contact_cue": 0, "hp_first": 0})
        melee = mp["groups"]["melee"]
        self.assertEqual(melee["count"], 1)
        self.assertEqual(melee["early_count"], 0)
        self.assertEqual(melee["min_ms"], 2.5)
        self.assertEqual(melee["p50_ms"], 2.5)
        self.assertEqual(melee["p95_ms"], 2.5)
        self.assertEqual(melee["max_ms"], 2.5)

    def test_missing_events_no_cross_token_matching_and_cast_mismatch(self) -> None:
        jsonl_path = self.tmp_dir / "missing.jsonl"
        _write_jsonl(
            jsonl_path,
            [
                # Cast token missing effects_pass; same token on client must never match.
                {"seq": 1, "monoUs": 1000, "side": "server", "event": "cast", "token": "shared-1"},
                {"seq": 2, "monoUs": 1500, "side": "client", "event": "effects_pass", "token": "shared-1"},
                # Different damage token for dispatch vs send_request (same cast must NOT join).
                {
                    "seq": 3,
                    "monoUs": 2000,
                    "side": "server",
                    "event": "damage_dispatch",
                    "token": "dmg-a",
                    "cast": "c1",
                },
                {
                    "seq": 4,
                    "monoUs": 2500,
                    "side": "server",
                    "event": "hp_send_request",
                    "token": "dmg-b",
                    "cast": "c1",
                },
                # Same damage token with conflicting cast field -> unmatched cast_field_mismatch.
                {
                    "seq": 5,
                    "monoUs": 3000,
                    "side": "server",
                    "event": "damage_dispatch",
                    "token": "dmg-conflict",
                    "cast": "c1",
                },
                {
                    "seq": 6,
                    "monoUs": 3500,
                    "side": "server",
                    "event": "hp_send_request",
                    "token": "dmg-conflict",
                    "cast": "c2",
                },
                # hp_write sharing token string must stay standalone.
                {
                    "seq": 7,
                    "monoUs": 4000,
                    "side": "server",
                    "event": "hp_write",
                    "token": "dmg-a",
                },
                # Orphan hp_first without hp_animation_start.
                {
                    "seq": 8,
                    "monoUs": 5000,
                    "side": "client",
                    "event": "hp_first",
                    "token": "anim-orphan",
                },
                # FX token missing contact cue and cut.
                {"seq": 9, "monoUs": 6000, "side": "client", "event": "fx_start", "token": "fx-inc"},
                {"seq": 10, "monoUs": 6200, "side": "client", "event": "fx_launch", "token": "fx-inc"},
                # Duplicate start for same token -> ambiguous_duplicate_start.
                {"seq": 11, "monoUs": 7000, "side": "client", "event": "hp_handle", "token": "pkt-dup"},
                {"seq": 12, "monoUs": 7100, "side": "client", "event": "hp_handle", "token": "pkt-dup"},
                {"seq": 13, "monoUs": 7200, "side": "client", "event": "hp_queued", "token": "pkt-dup"},
            ],
        )

        report = analyze.analyze_file(jsonl_path)
        self.assertTrue(report["completeness"]["has_missing_events"])
        self.assertTrue(report["completeness"]["has_unmatched_durations"])

        # Only fx_start -> fx_launch should match.
        self.assertEqual(
            [d["pair_type"] for d in report["durations"]["matched"]],
            ["client_fx_start_to_fx_launch"],
        )

        unmatched = {(u["pair_type"], u["token"]): u["reason"] for u in report["durations"]["unmatched"]}
        self.assertEqual(
            unmatched[("server_cast_to_effects_pass", "shared-1")], "missing_end_event"
        )
        self.assertEqual(
            unmatched[("server_damage_dispatch_to_hp_send_request", "dmg-a")],
            "missing_end_event",
        )
        self.assertEqual(
            unmatched[("server_damage_dispatch_to_hp_send_request", "dmg-b")],
            "missing_start_event",
        )
        self.assertEqual(
            unmatched[("server_damage_dispatch_to_hp_send_request", "dmg-conflict")],
            "cast_field_mismatch",
        )
        self.assertEqual(
            unmatched[("client_hp_animation_start_to_hp_first", "anim-orphan")],
            "missing_start_event",
        )
        self.assertEqual(
            unmatched[("client_hp_handle_to_hp_queued", "pkt-dup")],
            "ambiguous_duplicate_start",
        )

        missing_fx = [
            m for m in report["missing_events"] if m["lifecycle"] == "client_fx" and m["token"] == "fx-inc"
        ]
        self.assertEqual(len(missing_fx), 1)
        self.assertEqual(missing_fx[0]["missing_events"], ["fx_contact_cue", "fx_cut"])

        # Without manual CSV, orphan hp_first is still reported unmapped.
        self.assertFalse(report["manual_pairs"]["provided"])
        self.assertEqual(report["manual_pairs"]["unmapped_hp_first_tokens"], ["anim-orphan"])

    def test_truncated_malformed_schema_and_drops(self) -> None:
        jsonl_path = self.tmp_dir / "corrupt.jsonl"
        raw = (
            b'{"seq": 1, "monoUs": 1000, "side": "server", "event": "cast", "token": "c1"}\n'
            b'{"seq": 2, "monoUs": 1200, "side": "server", "event": "effects_pass", "token": "c1"}\n'
            b'{"seq": 3, "monoUs": bad_json}\n'
            b'{"seq": true, "monoUs": 1400, "side": "client", "event": "hp_handle", "token": "p1"}\n'
            b'{"seq": 4, "monoUs": 1500, "side": "client", "event": "hp_handle"}\n'
            b'\xff\xfeinvalid_utf8\n'
            b'{"seq": 7, "monoUs": 2000, "side": "meta", "event": "observer_dropped_events"}\n'
            b'{"seq": 8, "monoUs": 2500, "side": "client", "event": "fx_start", "tok'
        )
        jsonl_path.write_bytes(raw)

        report = analyze.analyze_file(jsonl_path)
        comp = report["completeness"]
        self.assertTrue(comp["incomplete_or_truncated"])
        self.assertTrue(comp["has_parse_errors"])
        self.assertTrue(comp["has_truncated_lines"])
        self.assertTrue(comp["has_schema_errors"])
        self.assertTrue(comp["has_drops"])

        # Earlier valid pair still analyzed.
        self.assertEqual(report["summary"]["valid_events"], 3)
        self.assertEqual(len(report["durations"]["matched"]), 1)

        parse_kinds = {item["kind"] for item in report["parse_issues"]}
        self.assertIn("malformed_json", parse_kinds)
        self.assertIn("invalid_utf8", parse_kinds)
        self.assertIn("truncated_json", parse_kinds)

        schema_errs = [err for item in report["schema_errors"] for err in item["errors"]]
        self.assertIn("seq_must_be_int", schema_errs)
        self.assertIn("token_must_be_non_empty_string", schema_errs)

        # Seq gap between 2 and 7 => missing 3, 4, 5, 6 (4 seqs) + meta drop event.
        self.assertEqual(report["drops"]["seq_mode"], "global")
        self.assertEqual(report["drops"]["dropped_seq_count"], 4)
        self.assertEqual(len(report["drops"]["meta_drop_events"]), 1)

    def test_per_side_seq_mode_and_duplicate_seqs(self) -> None:
        jsonl_path = self.tmp_dir / "per_side.jsonl"
        _write_jsonl(
            jsonl_path,
            [
                {"seq": 1, "monoUs": 1000, "side": "server", "event": "cast", "token": "c1"},
                {"seq": 3, "monoUs": 1500, "side": "server", "event": "effects_pass", "token": "c1"},
                {"seq": 1, "monoUs": 2000, "side": "client", "event": "hp_handle", "token": "p1"},
                {"seq": 2, "monoUs": 2100, "side": "client", "event": "hp_queued", "token": "p1"},
            ],
        )

        report = analyze.analyze_file(jsonl_path)
        self.assertEqual(report["drops"]["seq_mode"], "per_side")
        self.assertTrue(report["drops"]["detected"])
        self.assertEqual(report["drops"]["dropped_seq_count"], 1)
        self.assertEqual(
            report["drops"]["per_side_seq_gaps"]["server"],
            [{"start_seq": 2, "end_seq": 2, "missing_count": 1}],
        )
        self.assertEqual(len(report["drops"]["duplicate_seqs"]), 1)

    def test_manual_csv_duplicate_and_unknown_rejection(self) -> None:
        jsonl_path = self.tmp_dir / "events.jsonl"
        csv_path = self.tmp_dir / "bad_pairs.csv"

        _write_jsonl(
            jsonl_path,
            [
                {"seq": 1, "monoUs": 1000, "side": "client", "event": "fx_contact_cue", "token": "fx-1"},
                {"seq": 2, "monoUs": 2000, "side": "client", "event": "fx_contact_cue", "token": "fx-2"},
                {"seq": 3, "monoUs": 3000, "side": "client", "event": "fx_contact_cue", "token": "fx-unmapped"},
                {"seq": 4, "monoUs": 4000, "side": "client", "event": "fx_start", "token": "fx-no-cue"},
                {"seq": 5, "monoUs": 5000, "side": "client", "event": "fx_contact_cue", "token": "fx-dup"},
                {"seq": 6, "monoUs": 5100, "side": "client", "event": "fx_contact_cue", "token": "fx-dup"},
                {"seq": 7, "monoUs": 1500, "side": "client", "event": "hp_first", "token": "anim-1"},
                {"seq": 8, "monoUs": 2500, "side": "client", "event": "hp_first", "token": "anim-2"},
                {"seq": 9, "monoUs": 3500, "side": "client", "event": "hp_first", "token": "anim-unmapped"},
                {"seq": 10, "monoUs": 4500, "side": "client", "event": "hp_animation_start", "token": "anim-no-first"},
                {"seq": 11, "monoUs": 6000, "side": "client", "event": "hp_first", "token": "anim-dup"},
                {"seq": 12, "monoUs": 6100, "side": "client", "event": "hp_first", "token": "anim-dup"},
                # Server token sharing name must NOT count as client fx_contact_cue.
                {"seq": 13, "monoUs": 7000, "side": "server", "event": "fx_contact_cue", "token": "fx-server-only"},
            ],
        )

        _write_csv(
            csv_path,
            "\n".join(
                [
                    "fx,animation,group",
                    "fx-1,anim-1,g1",
                    "fx-1,anim-1,g1",              # duplicate_pair
                    "fx-1,anim-2,g1",              # duplicate_fx_token
                    "fx-2,anim-1,g1",              # duplicate_animation_token
                    "fx-missing,anim-2,g1",        # unknown_fx_contact_cue_token
                    "fx-no-cue,anim-2,g1",         # unknown_fx_contact_cue_token
                    "fx-server-only,anim-2,g1",    # unknown_fx_contact_cue_token
                    "fx-2,anim-missing,g1",        # unknown_hp_first_token
                    "fx-2,anim-no-first,g1",       # unknown_hp_first_token
                    "fx-dup,anim-2,g1",            # ambiguous_fx_contact_cue_token
                    "fx-2,anim-dup,g1",            # ambiguous_hp_first_token
                    "fx-2,,g1",                    # empty_required_field
                    "fx-2,anim-2,g1",              # valid second pair
                ]
            )
            + "\n",
        )

        report = analyze.analyze_file(jsonl_path, csv_path)
        mp = report["manual_pairs"]

        self.assertTrue(report["completeness"]["has_rejected_pairs"])
        self.assertEqual(len(mp["accepted"]), 2)
        self.assertEqual(
            [item["reason"] for item in mp["rejected"]],
            [
                "duplicate_pair",
                "duplicate_fx_token",
                "duplicate_animation_token",
                "unknown_fx_contact_cue_token",
                "unknown_fx_contact_cue_token",
                "unknown_fx_contact_cue_token",
                "unknown_hp_first_token",
                "unknown_hp_first_token",
                "ambiguous_fx_contact_cue_token",
                "ambiguous_hp_first_token",
                "empty_required_field",
            ],
        )
        self.assertEqual(mp["unmapped_fx_contact_cue_tokens"], ["fx-dup", "fx-unmapped"])
        self.assertEqual(mp["unmapped_hp_first_tokens"], ["anim-dup", "anim-unmapped"])
        self.assertEqual(mp["unmapped_counts"], {"fx_contact_cue": 2, "hp_first": 2})

    def test_manual_csv_missing_header_raises(self) -> None:
        jsonl_path = self.tmp_dir / "empty.jsonl"
        csv_path = self.tmp_dir / "bad_header.csv"
        _write_jsonl(jsonl_path, [])
        _write_csv(csv_path, "fx,anim\nfx-1,anim-1\n")

        with self.assertRaises(ValueError):
            analyze.analyze_file(jsonl_path, csv_path)

    def test_concurrent_casts_negative_deltas_and_timestamp_issues(self) -> None:
        jsonl_path = self.tmp_dir / "concurrent.jsonl"
        csv_path = self.tmp_dir / "concurrent_pairs.csv"

        _write_jsonl(
            jsonl_path,
            [
                # Two concurrent server casts interleaved.
                {"seq": 1, "monoUs": 1000, "side": "server", "event": "cast", "token": "cast-A", "move": "beam"},
                {"seq": 2, "monoUs": 1000, "side": "server", "event": "cast", "token": "cast-B", "move": "slash"},
                {"seq": 3, "monoUs": 1800, "side": "server", "event": "effects_pass", "token": "cast-B"},
                {"seq": 4, "monoUs": 2500, "side": "server", "event": "effects_pass", "token": "cast-A"},
                # Negative timestamp and backward step on server.
                {"seq": 5, "monoUs": -500, "side": "server", "event": "damage_dispatch", "token": "dmg-neg"},
                {"seq": 6, "monoUs": -700, "side": "server", "event": "hp_send_request", "token": "dmg-neg"},
                # Group A (4 pairs) with negative (early) deltas:
                # -20.0ms, -5.0ms, 10.0ms, 30.0ms
                # Nearest rank P50 (rank 2) = -5.0, P95 (rank 4) = 30.0, early_count = 2
                {"seq": 7, "monoUs": 30000, "side": "client", "event": "fx_contact_cue", "token": "fx-a1"},
                {"seq": 8, "monoUs": 10000, "side": "client", "event": "hp_first", "token": "an-a1"},
                {"seq": 9, "monoUs": 20000, "side": "client", "event": "fx_contact_cue", "token": "fx-a2"},
                {"seq": 10, "monoUs": 15000, "side": "client", "event": "hp_first", "token": "an-a2"},
                {"seq": 11, "monoUs": 25000, "side": "client", "event": "fx_contact_cue", "token": "fx-a3"},
                {"seq": 12, "monoUs": 35000, "side": "client", "event": "hp_first", "token": "an-a3"},
                {"seq": 13, "monoUs": 40000, "side": "client", "event": "fx_contact_cue", "token": "fx-a4"},
                {"seq": 14, "monoUs": 70000, "side": "client", "event": "hp_first", "token": "an-a4"},
                # Group B (1 pair) with exact zero delta.
                {"seq": 15, "monoUs": 50000, "side": "client", "event": "fx_contact_cue", "token": "fx-b1"},
                {"seq": 16, "monoUs": 50000, "side": "client", "event": "hp_first", "token": "an-b1"},
            ],
        )

        _write_csv(
            csv_path,
            "\n".join(
                [
                    "fx,animation,group",
                    "fx-a1,an-a1,group_a",
                    "fx-a2,an-a2,group_a",
                    "fx-a3,an-a3,group_a",
                    "fx-a4,an-a4,group_a",
                    "fx-b1,an-b1,group_b",
                ]
            )
            + "\n",
        )

        report = analyze.analyze_file(jsonl_path, csv_path)

        # Concurrent casts matched strictly by token.
        casts = {
            d["token"]: d["delta_ms"]
            for d in report["durations"]["matched"]
            if d["pair_type"] == "server_cast_to_effects_pass"
        }
        self.assertEqual(casts, {"cast-A": 1.5, "cast-B": 0.8})

        # Timestamp anomalies flagged.
        ti = report["timestamp_issues"]
        self.assertTrue(report["completeness"]["has_timestamp_issues"])
        self.assertEqual(len(ti["negative_timestamps"]), 2)
        self.assertEqual(len(ti["backward_mono_steps"]), 5)
        self.assertEqual(
            sum(1 for s in ti["backward_mono_steps"] if s["side"] == "server"), 2
        )
        self.assertEqual(
            sum(1 for s in ti["backward_mono_steps"] if s["side"] == "client"), 3
        )
        self.assertEqual(len(ti["negative_durations"]), 1)
        self.assertEqual(ti["negative_durations"][0]["delta_ms"], -0.2)
        dup_monos = {(d["side"], d["monoUs"]): d["count"] for d in ti["duplicate_timestamps"]}
        self.assertEqual(dup_monos[("server", 1000)], 2)
        self.assertEqual(dup_monos[("client", 50000)], 2)

        # Group stats with nearest-rank P50/P95 and early count.
        ga = report["manual_pairs"]["groups"]["group_a"]
        self.assertEqual(ga["count"], 4)
        self.assertEqual(ga["early_count"], 2)
        self.assertEqual(ga["zero_count"], 0)
        self.assertEqual(ga["late_count"], 2)
        self.assertEqual(ga["min_ms"], -20.0)
        self.assertEqual(ga["p50_ms"], -5.0)
        self.assertEqual(ga["p95_ms"], 30.0)
        self.assertEqual(ga["max_ms"], 30.0)

        gb = report["manual_pairs"]["groups"]["group_b"]
        self.assertEqual(gb["count"], 1)
        self.assertEqual(gb["early_count"], 0)
        self.assertEqual(gb["zero_count"], 1)
        self.assertEqual(gb["min_ms"], 0.0)
        self.assertEqual(gb["p50_ms"], 0.0)
        self.assertEqual(gb["p95_ms"], 0.0)
        self.assertEqual(gb["max_ms"], 0.0)

        # Overall nearest rank across 5 sorted values: [-20, -5, 0, 10, 30]
        # P50 rank = ceil(2.5) = 3 -> 0.0; P95 rank = ceil(4.75) = 5 -> 30.0
        overall = report["manual_pairs"]["overall"]
        self.assertEqual(overall["count"], 5)
        self.assertEqual(overall["early_count"], 2)
        self.assertEqual(overall["p50_ms"], 0.0)
        self.assertEqual(overall["p95_ms"], 30.0)

    def test_nearest_rank_p95_twenty_items(self) -> None:
        # 1..20 -> P50 rank ceil(10)=10 (value 10), P95 rank ceil(19)=19 (value 19).
        vals = [float(i) for i in range(1, 21)]
        self.assertEqual(analyze._nearest_rank_percentile(vals, 50), 10.0)
        self.assertEqual(analyze._nearest_rank_percentile(vals, 95), 19.0)

    def test_cli_out_file_and_stdout(self) -> None:
        jsonl_path = self.tmp_dir / "cli.jsonl"
        csv_path = self.tmp_dir / "cli.csv"
        out_path = self.tmp_dir / "nested" / "report.json"

        _write_jsonl(
            jsonl_path,
            [
                {"seq": 1, "monoUs": 1000, "side": "client", "event": "fx_contact_cue", "token": "fx-1"},
                {"seq": 2, "monoUs": 1400, "side": "client", "event": "hp_first", "token": "an-1"},
            ],
        )
        _write_csv(csv_path, "fx,animation,group\nfx-1,an-1,test\n")

        buf_out = io.StringIO()
        with contextlib.redirect_stdout(buf_out):
            rc = analyze.main([str(jsonl_path), "--pairs", str(csv_path), "--out", str(out_path)])
        self.assertEqual(rc, 0)
        self.assertTrue(out_path.is_file())
        loaded = json.loads(out_path.read_text(encoding="utf-8"))
        self.assertEqual(loaded["manual_pairs"]["groups"]["test"]["p50_ms"], 0.4)

        buf_stdout = io.StringIO()
        with contextlib.redirect_stdout(buf_stdout):
            rc2 = analyze.main([str(jsonl_path)])
        self.assertEqual(rc2, 0)
        loaded2 = json.loads(buf_stdout.getvalue())
        self.assertFalse(loaded2["manual_pairs"]["provided"])

    def test_optional_string_fields_retained_and_type_checked(self) -> None:
        expected_fields = (
            "ageSec",
            "count",
            "timeline",
            "pack",
            "sha256",
            "stack",
            "generation",
            "status",
        )
        for field in expected_fields:
            self.assertIn(field, analyze.ALLOWLIST_SET)
            self.assertIn(field, analyze.OPTIONAL_FIELDS)

        jsonl_path = self.tmp_dir / "snapshot.jsonl"
        meta_fields = {
            "ageSec": "12.5",
            "count": "4",
            "timeline": "move_v2",
            "pack": "my_pack",
            "sha256": "abc123def456",
            "stack": "main",
            "generation": "3",
            "status": "ok",
        }
        _write_jsonl(
            jsonl_path,
            [
                {
                    "seq": 1,
                    "monoUs": 1000,
                    "side": "meta",
                    "event": "source_snapshot",
                    "token": "unknown",
                    **meta_fields,
                    "secret_path": "C:/private/file",
                },
                {
                    "seq": 2,
                    "monoUs": 2000,
                    "side": "server",
                    "event": "cast",
                    "token": "cast-1",
                    "pack": "my_pack",
                    "status": "active",
                },
            ],
        )

        report = analyze.analyze_file(jsonl_path)
        self.assertFalse(report["completeness"]["has_schema_errors"])
        self.assertFalse(report["completeness"]["incomplete_or_truncated"])
        self.assertEqual(report["summary"]["stripped_extra_field_count"], 1)
        self.assertEqual(report["summary"]["valid_events"], 2)

        meta_ev = report["events"][0]
        self.assertEqual(meta_ev["event"], "source_snapshot")
        self.assertEqual(meta_ev["token"], "unknown")
        self.assertNotIn("secret_path", meta_ev)
        for field, value in meta_fields.items():
            self.assertEqual(meta_ev[field], value)

        server_ev = report["events"][1]
        self.assertEqual(server_ev["pack"], "my_pack")
        self.assertEqual(server_ev["status"], "active")

        bad_jsonl_path = self.tmp_dir / "bad_optional_types.jsonl"
        _write_jsonl(
            bad_jsonl_path,
            [
                {"seq": 1, "monoUs": 1000, "side": "meta", "event": "source_snapshot", "ageSec": 12.5},
                {"seq": 2, "monoUs": 2000, "side": "meta", "event": "source_snapshot", "count": 4},
                {"seq": 3, "monoUs": 3000, "side": "meta", "event": "source_snapshot", "timeline": ["t"]},
                {"seq": 4, "monoUs": 4000, "side": "meta", "event": "source_snapshot", "pack": {"name": "p"}},
                {"seq": 5, "monoUs": 5000, "side": "meta", "event": "source_snapshot", "sha256": 1234},
                {"seq": 6, "monoUs": 6000, "side": "meta", "event": "source_snapshot", "stack": 0},
                {"seq": 7, "monoUs": 7000, "side": "meta", "event": "source_snapshot", "generation": 3},
                {"seq": 8, "monoUs": 8000, "side": "meta", "event": "source_snapshot", "status": True},
            ],
        )
        bad_report = analyze.analyze_file(bad_jsonl_path)
        self.assertTrue(bad_report["completeness"]["has_schema_errors"])
        self.assertEqual(bad_report["summary"]["valid_events"], 0)
        self.assertEqual(bad_report["summary"]["schema_error_count"], len(expected_fields))
        all_errors = [
            err for item in bad_report["schema_errors"] for err in item["errors"]
        ]
        for field in expected_fields:
            self.assertIn(f"optional_{field}_invalid_type", all_errors)

    def test_unknown_token_rejected_for_server_and_client_allowed_for_meta(self) -> None:
        jsonl_path = self.tmp_dir / "unknown_tokens.jsonl"
        csv_path = self.tmp_dir / "unknown_pairs.csv"
        _write_jsonl(
            jsonl_path,
            [
                {
                    "seq": 1,
                    "monoUs": 1000,
                    "side": "meta",
                    "event": "source_snapshot",
                    "token": "unknown",
                    "status": "ok",
                },
                {
                    "seq": 2,
                    "monoUs": 2000,
                    "side": "server",
                    "event": "cast",
                    "token": "unknown",
                },
                {
                    "seq": 3,
                    "monoUs": 2500,
                    "side": "server",
                    "event": "effects_pass",
                    "token": "unknown",
                },
                {
                    "seq": 4,
                    "monoUs": 3000,
                    "side": "client",
                    "event": "fx_contact_cue",
                    "token": "unknown",
                },
                {
                    "seq": 5,
                    "monoUs": 3500,
                    "side": "client",
                    "event": "hp_first",
                    "token": "unknown",
                },
                {
                    "seq": 6,
                    "monoUs": 4000,
                    "side": "server",
                    "event": "cast",
                    "token": " UNKNOWN ",
                },
            ],
        )
        _write_csv(csv_path, "fx,animation,group\nunknown,unknown,g1\n")

        report = analyze.analyze_file(jsonl_path, csv_path)
        self.assertTrue(report["completeness"]["has_schema_errors"])
        self.assertTrue(report["completeness"]["incomplete_or_truncated"])
        self.assertEqual(report["summary"]["valid_events"], 1)
        self.assertEqual(report["events"][0]["side"], "meta")
        self.assertEqual(report["events"][0]["event"], "source_snapshot")
        self.assertEqual(report["events"][0]["token"], "unknown")
        self.assertEqual(report["summary"]["schema_error_count"], 5)
        for item in report["schema_errors"]:
            self.assertIn("token_must_not_be_unknown", item["errors"])
        self.assertEqual(report["durations"]["matched"], [])
        self.assertEqual(report["manual_pairs"]["accepted"], [])
        self.assertEqual(
            [item["reason"] for item in report["manual_pairs"]["rejected"]],
            ["unknown_fx_contact_cue_token"],
        )

    def test_report_uses_basenames_only_for_source_and_pairs(self) -> None:
        jsonl_path = self.tmp_dir / "nested" / "sub" / "run.jsonl"
        csv_path = self.tmp_dir / "other" / "manual.csv"
        out_path = self.tmp_dir / "reports" / "out.json"
        jsonl_path.parent.mkdir(parents=True, exist_ok=True)
        csv_path.parent.mkdir(parents=True, exist_ok=True)

        _write_jsonl(
            jsonl_path,
            [{"seq": 1, "monoUs": 1000, "side": "client", "event": "fx_contact_cue", "token": "fx-1"}],
        )
        _write_csv(csv_path, "fx,animation,group\n")

        report = analyze.analyze_file(jsonl_path, csv_path)
        self.assertEqual(report["source_file"], "run.jsonl")
        self.assertEqual(report["pairs_file"], "manual.csv")
        serialized = json.dumps(report)
        self.assertNotIn(str(self.tmp_dir), serialized)
        self.assertNotIn(str(self.tmp_dir).replace("\\", "\\\\"), serialized)
        self.assertNotIn(self.tmp_dir.as_posix(), serialized)
        self.assertNotIn(str(jsonl_path.parent), report["source_file"])
        self.assertNotIn(str(csv_path.parent), report["pairs_file"])

        report_no_pairs = analyze.analyze_file(jsonl_path)
        self.assertEqual(report_no_pairs["source_file"], "run.jsonl")
        self.assertIsNone(report_no_pairs["pairs_file"])

        buf_out = io.StringIO()
        with contextlib.redirect_stdout(buf_out):
            rc = analyze.main([str(jsonl_path), "--pairs", str(csv_path), "--out", str(out_path)])
        self.assertEqual(rc, 0)
        loaded = json.loads(out_path.read_text(encoding="utf-8"))
        self.assertEqual(loaded["source_file"], "run.jsonl")
        self.assertEqual(loaded["pairs_file"], "manual.csv")

    def test_cli_refuses_to_overwrite_input_or_pairs(self) -> None:
        sub_dir = self.tmp_dir / "sub"
        sub_dir.mkdir()
        jsonl_path = self.tmp_dir / "input.jsonl"
        csv_path = self.tmp_dir / "pairs.csv"

        _write_jsonl(
            jsonl_path,
            [
                {"seq": 1, "monoUs": 1000, "side": "client", "event": "fx_contact_cue", "token": "fx-1"},
                {"seq": 2, "monoUs": 1400, "side": "client", "event": "hp_first", "token": "an-1"},
            ],
        )
        _write_csv(csv_path, "fx,animation,group\nfx-1,an-1,test\n")

        original_jsonl = jsonl_path.read_bytes()
        original_csv = csv_path.read_bytes()

        cases = [
            ([str(jsonl_path), "--out", str(jsonl_path)], "input JSONL"),
            ([str(jsonl_path), "--out", str(sub_dir / ".." / "input.jsonl")], "input JSONL"),
            ([str(jsonl_path), "--pairs", str(csv_path), "--out", str(csv_path)], "manual pairs CSV"),
            (
                [str(jsonl_path), "--pairs", str(csv_path), "--out", str(sub_dir / ".." / "pairs.csv")],
                "manual pairs CSV",
            ),
        ]
        for argv, expected_msg in cases:
            buf_out = io.StringIO()
            buf_err = io.StringIO()
            with contextlib.redirect_stdout(buf_out), contextlib.redirect_stderr(buf_err):
                rc = analyze.main(argv)
            self.assertEqual(rc, 2)
            self.assertEqual(buf_out.getvalue(), "")
            self.assertIn(expected_msg, buf_err.getvalue())
            self.assertEqual(jsonl_path.read_bytes(), original_jsonl)
            self.assertEqual(csv_path.read_bytes(), original_csv)


if __name__ == "__main__":
    unittest.main()
