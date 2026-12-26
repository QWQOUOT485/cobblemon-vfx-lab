#!/usr/bin/env python3
"""Offline post-Mixin HealthChangeAnimation verification CLI (Java 21)."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import difflib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from urllib.parse import urlparse
from urllib.request import url2pathname

HEALTH_ANIM_REL = Path(
    "com/cobblemon/mod/common/client/battle/animations/HealthChangeAnimation.class"
)
TARGET_EVENTS = ("hp_first", "hp_animation_start")
EXPECTED_SLOT = "p1a"
EXPECTED_ANIMATIONS = 2

EVENT_KEYS = ("event", "type", "name", "kind", "phase")
SLOT_KEYS = ("slot", "pnx", "target_slot", "actor_slot")
TOKEN_KEYS = (
    "animation_token",
    "anim_token",
    "animationToken",
    "animToken",
    "animation_id",
    "anim_id",
    "animationId",
    "animId",
    "token",
)
SLOT_KV_RE = re.compile(r"\bslot=([^\s,;\"'&]+)")

STUB_FILES: dict[str, str] = {
    "com/cobblemon/mod/common/client/battle/ActiveClientBattlePokemon.java": """\
package com.cobblemon.mod.common.client.battle;

public class ActiveClientBattlePokemon {
    private final ClientBattlePokemon battlePokemon;

    public ActiveClientBattlePokemon(ClientBattlePokemon battlePokemon) {
        this.battlePokemon = battlePokemon;
    }

    public ClientBattlePokemon getBattlePokemon() {
        return this.battlePokemon;
    }

    public String getPNX() {
        return "p1a";
    }
}
""",
    "com/cobblemon/mod/common/client/battle/ClientBattlePokemon.java": """\
package com.cobblemon.mod.common.client.battle;

public class ClientBattlePokemon {
    private float hpValue = 100f;

    public ClientBattlePokemon() {
    }

    public ClientBattlePokemon(float hpValue) {
        this.hpValue = hpValue;
    }

    public boolean isHpFlat() {
        return true;
    }

    public float getHpValue() {
        return this.hpValue;
    }

    public void setHpValue(float hpValue) {
        this.hpValue = hpValue;
    }
}
""",
    "kotlin/jvm/internal/Intrinsics.java": """\
package kotlin.jvm.internal;

public final class Intrinsics {
    private Intrinsics() {
    }

    public static void checkNotNullParameter(Object value, String paramName) {
        if (value == null) {
            throw new NullPointerException(paramName + " must not be null");
        }
    }
}
""",
    "kotlin/jvm/internal/DefaultConstructorMarker.java": """\
package kotlin.jvm.internal;

public final class DefaultConstructorMarker {
    private DefaultConstructorMarker() {
    }
}
""",
    "kotlin/ranges/RangesKt.java": """\
package kotlin.ranges;

public final class RangesKt {
    private RangesKt() {
    }

    public static float coerceAtMost(float value, float maximumValue) {
        return value > maximumValue ? maximumValue : value;
    }
}
""",
}

DRIVER_SOURCE = """\
import com.cobblemon.mod.common.client.battle.ActiveClientBattlePokemon;
import com.cobblemon.mod.common.client.battle.ClientBattlePokemon;
import com.cobblemon.mod.common.client.battle.animations.HealthChangeAnimation;
import java.security.CodeSource;
import java.security.ProtectionDomain;
import java.util.Locale;

public final class HealthCheckDriver {
    private static final int MAX_STEPS = 20;
    private static final float DELTA = 1.0f;
    private static final float DURATION = 0.5f;
    private static final float START_HP = 100f;
    private static final float HP_EPSILON = 1e-4f;

    private HealthCheckDriver() {
    }

    public static void main(String[] args) {
        ProtectionDomain pd = HealthChangeAnimation.class.getProtectionDomain();
        CodeSource cs = pd != null ? pd.getCodeSource() : null;
        String source = (cs != null && cs.getLocation() != null)
                ? cs.getLocation().toString()
                : "unknown";
        System.err.println("HEALTH_ANIM_SOURCE=" + source);

        runCase("half", 50f);
        runCase("ko", 0f);
    }

    private static void runCase(String name, float targetHp) {
        ClientBattlePokemon pokemon = new ClientBattlePokemon(START_HP);
        ActiveClientBattlePokemon active = new ActiveClientBattlePokemon(pokemon);
        HealthChangeAnimation animation = new HealthChangeAnimation(targetHp, DURATION);

        System.out.printf(
                Locale.ROOT,
                "CASE %s target=%.4f start=%.4f%n",
                name,
                targetHp,
                pokemon.getHpValue()
        );
        boolean completed = false;
        for (int step = 1; step <= MAX_STEPS; step++) {
            boolean done = animation.invoke(active, DELTA);
            System.out.printf(
                    Locale.ROOT,
                    "%s step=%02d hp=%.4f returned=%b%n",
                    name,
                    step,
                    pokemon.getHpValue(),
                    done
            );
            if (done) {
                completed = true;
                break;
            }
        }
        float finalHp = pokemon.getHpValue();
        if (!completed) {
            throw new AssertionError(String.format(
                    Locale.ROOT,
                    "CASE %s did not complete within %d steps (final hp=%.4f, target=%.4f)",
                    name,
                    MAX_STEPS,
                    finalHp,
                    targetHp
            ));
        }
        if (!(Math.abs(finalHp - targetHp) <= HP_EPSILON)) {
            throw new AssertionError(String.format(
                    Locale.ROOT,
                    "CASE %s did not reach target hp (final hp=%.4f, target=%.4f, eps=%.6f)",
                    name,
                    finalHp,
                    targetHp,
                    HP_EPSILON
            ));
        }
    }
}
"""


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Offline test for exported post-Mixin HealthChangeAnimation "
            "using minimal Java 21 stubs."
        )
    )
    parser.add_argument("--bin", required=True, type=Path, help="JDK bin directory path")
    parser.add_argument("--cb", required=True, type=Path, help="Unmodified Cobblemon jar")
    parser.add_argument("--mixin", required=True, type=Path, help="Mixin jar")
    parser.add_argument("--observer", required=True, type=Path, help="Observer jar")
    parser.add_argument(
        "--export",
        required=True,
        type=Path,
        help="Path to .mixin.out/class directory (or exported HealthChangeAnimation.class)",
    )
    return parser.parse_args()


def find_jdk_tool(bin_dir: Path, name: str) -> Path:
    candidates = [bin_dir / f"{name}.exe", bin_dir / name] if os.name == "nt" else [bin_dir / name]
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    raise SystemExit(f"JDK tool '{name}' not found in {bin_dir}")


def resolve_export_root(export_arg: Path) -> Path:
    resolved = export_arg.resolve()
    if resolved.is_dir():
        class_file = resolved / HEALTH_ANIM_REL
        if not class_file.is_file():
            raise SystemExit(f"Exported class not found at {class_file}")
        return resolved

    if resolved.is_file() and resolved.name == HEALTH_ANIM_REL.name:
        expected_parts = HEALTH_ANIM_REL.parts
        if resolved.parts[-len(expected_parts) :] != expected_parts:
            raise SystemExit(
                f"Exported class file path does not end with {HEALTH_ANIM_REL}: {resolved}"
            )
        return Path(*resolved.parts[: -len(expected_parts)])

    raise SystemExit(f"Invalid --export path: {resolved}")


def require_file(path: Path, label: str) -> Path:
    resolved = path.resolve()
    if not resolved.is_file():
        raise SystemExit(f"{label} file not found: {resolved}")
    return resolved


def run_cmd(cmd: list[str], cwd: Path, label: str) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        cmd,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if result.returncode != 0:
        details = [f"{label} failed (exit {result.returncode}):", "  cmd: " + " ".join(cmd)]
        if result.stdout.strip():
            details.append("  stdout:\n" + result.stdout.rstrip())
        if result.stderr.strip():
            details.append("  stderr:\n" + result.stderr.rstrip())
        raise SystemExit("\n".join(details))
    return result


def build_classpath(entries: list[Path]) -> str:
    return os.pathsep.join(str(entry) for entry in entries)


def norm_path(path: Path) -> str:
    return os.path.normcase(str(path.resolve()))


def extract_code_source(stderr: str) -> Path | None:
    for line in stderr.splitlines():
        if line.startswith("HEALTH_ANIM_SOURCE="):
            raw = line.split("=", 1)[1].strip()
            if not raw or raw == "unknown":
                return None
            parsed = urlparse(raw)
            if parsed.scheme != "file":
                return None
            uri_path = f"//{parsed.netloc}{parsed.path}" if parsed.netloc else parsed.path
            try:
                return Path(url2pathname(uri_path)).resolve()
            except (OSError, ValueError):
                return None
    return None


def verify_code_source(stderr: str, expected: Path, label: str, allow_parent: bool = False) -> None:
    actual = extract_code_source(stderr)
    if actual is None:
        raise SystemExit(f"{label}: could not determine loaded HealthChangeAnimation code source")
    expected_norm = norm_path(expected)
    actual_norm = norm_path(actual)
    matched = actual_norm == expected_norm
    if not matched and allow_parent:
        matched = expected.resolve() in actual.resolve().parents
    if not matched:
        raise SystemExit(
            f"{label}: HealthChangeAnimation loaded from unexpected source.\n"
            f"  expected: {expected.resolve()}\n"
            f"  actual:   {actual}"
        )


def iter_record_dicts(record: dict) -> list[dict]:
    dicts = [record]
    for nested_key in ("data", "payload"):
        nested = record.get(nested_key)
        if isinstance(nested, dict):
            dicts.append(nested)
    return dicts


def extract_event(record: dict) -> str | None:
    for d in iter_record_dicts(record):
        for key in EVENT_KEYS:
            value = d.get(key)
            if isinstance(value, str) and value in TARGET_EVENTS:
                return value
    return None


def extract_slot(record: dict) -> str | None:
    for d in iter_record_dicts(record):
        for key in SLOT_KEYS:
            value = d.get(key)
            if isinstance(value, str) and value.strip():
                return value.strip()
        for value in d.values():
            if isinstance(value, str):
                match = SLOT_KV_RE.search(value)
                if match:
                    return match.group(1)
    return None


def extract_anim_token(record: dict) -> str | None:
    for d in iter_record_dicts(record):
        for key in TOKEN_KEYS:
            value = d.get(key)
            if value is not None and str(value).strip():
                return str(value).strip()
    return None


def verify_jsonl_logs(run_dir: Path) -> None:
    log_dir = run_dir / "logs" / "battle-sync"
    jsonl_files = sorted(log_dir.glob("*.jsonl")) if log_dir.is_dir() else []
    if not jsonl_files:
        raise SystemExit(f"No JSONL logs found under {log_dir}")

    all_records: list[tuple[Path, int, dict]] = []
    for path in jsonl_files:
        text = path.read_text(encoding="utf-8")
        for line_no, raw_line in enumerate(text.splitlines(), start=1):
            line = raw_line.strip()
            if not line:
                continue
            try:
                parsed = json.loads(line)
            except json.JSONDecodeError as exc:
                raise SystemExit(f"Invalid JSON in {path}:{line_no}: {exc}") from exc
            if not isinstance(parsed, dict):
                raise SystemExit(f"Expected JSON object in {path}:{line_no}, got {type(parsed).__name__}")
            all_records.append((path, line_no, parsed))

    matched: list[tuple[Path, int, str, str | None, dict]] = []
    for path, line_no, record in all_records:
        event = extract_event(record)
        if event is None:
            continue
        slot = extract_slot(record)
        if slot != EXPECTED_SLOT:
            raise SystemExit(
                f"Event '{event}' in {path}:{line_no} has slot={slot!r}, expected {EXPECTED_SLOT!r}: "
                f"{json.dumps(record, ensure_ascii=False)}"
            )
        token = extract_anim_token(record)
        matched.append((path, line_no, event, token, record))

    if not matched:
        sample = [json.dumps(r, ensure_ascii=False) for _, _, r in all_records[:5]]
        raise SystemExit(
            f"No {TARGET_EVENTS} events found in {len(jsonl_files)} log file(s) under {log_dir}.\n"
            f"Total records: {len(all_records)}\n"
            f"Sample records: {sample}"
        )

    totals = Counter(event for _, _, event, _, _ in matched)
    for event_name in TARGET_EVENTS:
        if totals[event_name] != EXPECTED_ANIMATIONS:
            raise SystemExit(
                f"Expected '{event_name}' exactly {EXPECTED_ANIMATIONS} time(s) "
                f"(once per animation) for slot={EXPECTED_SLOT}, got {totals[event_name]}.\n"
                f"All matched counts: {dict(totals)}"
            )

    tokens_present = [token for _, _, _, token, _ in matched if token is not None]
    if tokens_present and len(tokens_present) != len(matched):
        raise SystemExit(
            "Inconsistent token fields across matched events: "
            f"{len(tokens_present)}/{len(matched)} records have a token field."
        )

    if tokens_present:
        per_token: dict[str, Counter[str]] = defaultdict(Counter)
        for _, _, event, token, _ in matched:
            assert token is not None
            per_token[token][event] += 1

        if len(per_token) == EXPECTED_ANIMATIONS:
            for token, counts in sorted(per_token.items()):
                for event_name in TARGET_EVENTS:
                    if counts[event_name] != 1:
                        raise SystemExit(
                            f"Token {token!r} expected '{event_name}' once, got {counts[event_name]}. "
                            f"Counts per token: { {k: dict(v) for k, v in sorted(per_token.items())} }"
                        )
        elif len(per_token) == 1:
            only_token = next(iter(per_token))
            if only_token not in {EXPECTED_SLOT, f"slot={EXPECTED_SLOT}"}:
                raise SystemExit(
                    f"Expected {EXPECTED_ANIMATIONS} distinct animation tokens or slot token "
                    f"'{EXPECTED_SLOT}', got single token {only_token!r}: {dict(per_token[only_token])}"
                )
        else:
            raise SystemExit(
                f"Expected {EXPECTED_ANIMATIONS} distinct animation tokens (or single slot token), "
                f"got {len(per_token)}: { {k: dict(v) for k, v in sorted(per_token.items())} }"
            )

    print(
        f"Log check OK: {len(jsonl_files)} file(s), "
        f"slot={EXPECTED_SLOT}, counts={dict(totals)}"
    )


def main() -> int:
    args = parse_args()

    bin_dir = args.bin.resolve()
    javac = find_jdk_tool(bin_dir, "javac")
    java = find_jdk_tool(bin_dir, "java")
    cb_jar = require_file(args.cb, "--cb")
    mixin_jar = require_file(args.mixin, "--mixin")
    observer_jar = require_file(args.observer, "--observer")
    export_root = resolve_export_root(args.export)

    with tempfile.TemporaryDirectory(prefix="battlesync-health-check-") as tmp_str:
        tmp = Path(tmp_str)
        stubs_src = tmp / "stubs-src"
        stubs_out = tmp / "stubs-out"
        driver_src = tmp / "driver-src"
        driver_out = tmp / "driver-out"
        baseline_dir = tmp / "run-baseline"
        exported_dir = tmp / "run-exported"

        for directory in (stubs_out, driver_src, driver_out, baseline_dir, exported_dir):
            directory.mkdir(parents=True, exist_ok=True)

        stub_paths: list[str] = []
        for rel_path, content in STUB_FILES.items():
            target = stubs_src / rel_path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(content, encoding="utf-8")
            stub_paths.append(str(target))

        driver_path = driver_src / "HealthCheckDriver.java"
        driver_path.write_text(DRIVER_SOURCE, encoding="utf-8")

        run_cmd(
            [str(javac), "-proc:none", "-d", str(stubs_out), *stub_paths],
            cwd=tmp,
            label="Compile stubs",
        )
        run_cmd(
            [
                str(javac),
                "-proc:none",
                "-cp",
                build_classpath([stubs_out, cb_jar]),
                "-d",
                str(driver_out),
                str(driver_path),
            ],
            cwd=tmp,
            label="Compile test driver",
        )

        baseline_cp = build_classpath([stubs_out, driver_out, cb_jar])
        baseline_res = run_cmd(
            [str(java), "-cp", baseline_cp, "HealthCheckDriver"],
            cwd=baseline_dir,
            label="Run baseline (unmodified Cobblemon)",
        )
        verify_code_source(baseline_res.stderr, cb_jar, "Baseline")

        exported_cp = build_classpath(
            [stubs_out, driver_out, export_root, cb_jar, observer_jar, mixin_jar]
        )
        exported_res = run_cmd(
            [str(java), "-cp", exported_cp, "HealthCheckDriver"],
            cwd=exported_dir,
            label="Run exported post-Mixin",
        )
        verify_code_source(exported_res.stderr, export_root, "Exported", allow_parent=True)

        baseline_lines = baseline_res.stdout.splitlines()
        exported_lines = exported_res.stdout.splitlines()
        if baseline_lines != exported_lines:
            diff = "\n".join(
                difflib.unified_diff(
                    baseline_lines,
                    exported_lines,
                    fromfile="baseline-cb",
                    tofile="exported-post-mixin",
                    lineterm="",
                )
            )
            raise SystemExit(f"Stdout mismatch between baseline and exported:\n{diff}")

        print(f"Stdout match OK ({len(exported_lines)} lines):")
        for line in exported_lines:
            print(f"  {line}")

        verify_jsonl_logs(exported_dir)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
