from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import zipfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent
JAR_NAME = "astra-battle-observer-0.1.0.jar"
JSON_ROOT_FILES = ("fabric.mod.json", "battlesync.mixins.json")
EXPECTED_EVENT_COUNT = 100
EXPECTED_SIDE = "client"
EXPECTED_EVENT = "test"
EXPECTED_DEMO = 'quoted "value"\nnext line'


def find_jdk_tool(bin_dir: Path, name: str) -> Path:
    candidates = [bin_dir / f"{name}.exe", bin_dir / name]
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    raise FileNotFoundError(f"Could not find {name} in JDK bin directory: {bin_dir}")


def run_cmd(cmd: list[str], *, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        cmd,
        cwd=str(cwd) if cwd is not None else None,
        text=True,
        encoding="utf-8",
        errors="replace",
        capture_output=True,
        check=False,
    )
    if result.stdout:
        print(result.stdout, end="")
    if result.stderr:
        print(result.stderr, end="", file=sys.stderr)
    if result.returncode != 0:
        raise RuntimeError(f"Command failed with exit code {result.returncode}: {cmd}")
    return result


def build_jar(javac: Path, mixin_jar: Path, classes_dir: Path, jar_path: Path) -> None:
    src_dir = ROOT / "src"
    if not src_dir.is_dir():
        raise FileNotFoundError(f"Source directory not found: {src_dir}")

    sources = sorted(src_dir.rglob("*.java"))
    if not sources:
        raise FileNotFoundError(f"No .java files found under {src_dir}")

    for rel_name in JSON_ROOT_FILES:
        meta_path = ROOT / rel_name
        if not meta_path.is_file():
            raise FileNotFoundError(f"Required metadata file not found: {meta_path}")

    classes_dir.mkdir(parents=True, exist_ok=True)
    run_cmd(
        [
            str(javac),
            "--release",
            "21",
            "-encoding",
            "UTF-8",
            "-proc:none",
            "-cp",
            str(mixin_jar),
            "-d",
            str(classes_dir),
            *[str(src) for src in sources],
        ]
    )

    class_files = sorted(classes_dir.rglob("*.class"))
    if not class_files:
        raise RuntimeError(f"Compilation produced no .class files in {classes_dir}")

    jar_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(jar_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for rel_name in JSON_ROOT_FILES:
            zf.write(ROOT / rel_name, arcname=rel_name)
        for class_file in class_files:
            zf.write(class_file, arcname=class_file.relative_to(classes_dir).as_posix())

    verify_jar(jar_path)


def verify_jar(jar_path: Path) -> None:
    allowed_root = set(JSON_ROOT_FILES)
    with zipfile.ZipFile(jar_path, "r") as zf:
        bad_entry = zf.testzip()
        if bad_entry is not None:
            raise AssertionError(f"CRC check failed for JAR entry: {bad_entry}")

        names = zf.namelist()
        if not allowed_root.issubset(names):
            missing = sorted(allowed_root.difference(names))
            raise AssertionError(f"JAR missing root metadata files: {missing}")

        unexpected = [
            name for name in names if name not in allowed_root and not name.endswith(".class")
        ]
        if unexpected:
            raise AssertionError(f"JAR contains unexpected entries: {unexpected}")

        class_count = sum(1 for name in names if name.endswith(".class"))
        if class_count == 0:
            raise AssertionError("JAR contains no .class entries")

    data = jar_path.read_bytes()
    jar_crc = zlib.crc32(data) & 0xFFFFFFFF
    jar_sha256 = hashlib.sha256(data).hexdigest()

    print(f"Built JAR: {jar_path}")
    print(f"Entries: {len(names)} ({class_count} classes, {len(JSON_ROOT_FILES)} json)")
    print(f"CRC32: {jar_crc:08x}")
    print(f"SHA256: {jar_sha256}")


def verify_disabled_run(run_dir: Path) -> None:
    jsonl_files = sorted(run_dir.rglob("*.jsonl"))
    if jsonl_files:
        raise AssertionError(f"Expected no .jsonl logs when disabled, found: {jsonl_files}")

    logs_dir = run_dir / "logs"
    if logs_dir.exists():
        log_files = sorted(p for p in logs_dir.rglob("*") if p.is_file())
        if log_files:
            raise AssertionError(f"Expected no log files when disabled, found: {log_files}")


def verify_enabled_run(run_dir: Path) -> None:
    log_dir = run_dir / "logs" / "battle-sync"
    jsonl_files = sorted(log_dir.glob("*.jsonl"))
    if not jsonl_files:
        raise AssertionError(f"Expected JSONL log files under {log_dir}, found none")

    records: list[dict[str, object]] = []
    for log_file in jsonl_files:
        content = log_file.read_text(encoding="utf-8")
        for line_no, raw_line in enumerate(content.splitlines(), start=1):
            if not raw_line.strip():
                continue
            parsed = json.loads(raw_line)
            if not isinstance(parsed, dict):
                raise AssertionError(
                    f"Expected JSON object in {log_file}:{line_no}, got {type(parsed).__name__}"
                )
            records.append(parsed)

    test_events = [rec for rec in records if rec.get("event") == EXPECTED_EVENT]
    if len(test_events) != EXPECTED_EVENT_COUNT:
        raise AssertionError(
            f"Expected {EXPECTED_EVENT_COUNT} '{EXPECTED_EVENT}' events, found {len(test_events)}"
        )

    seqs: set[int] = set()
    tokens: set[str] = set()

    for idx, rec in enumerate(test_events):
        if rec.get("side") != EXPECTED_SIDE:
            raise AssertionError(
                f"Event {idx} expected side={EXPECTED_SIDE!r}, got {rec.get('side')!r}"
            )
        if rec.get("demo") != EXPECTED_DEMO:
            raise AssertionError(
                f"Event {idx} expected demo={EXPECTED_DEMO!r}, got {rec.get('demo')!r}"
            )

        seq = rec.get("seq")
        if not isinstance(seq, int) or isinstance(seq, bool):
            raise AssertionError(f"Event {idx} expected integer seq, got {seq!r}")
        seqs.add(seq)

        mono_us = rec.get("monoUs")
        if not isinstance(mono_us, int) or isinstance(mono_us, bool) or mono_us < 0:
            raise AssertionError(f"Event {idx} expected non-negative integer monoUs, got {mono_us!r}")

        if "token" not in rec or rec["token"] is None or rec["token"] == "":
            raise AssertionError(f"Event {idx} missing non-empty token: {rec!r}")
        tokens.add(json.dumps(rec["token"], sort_keys=True, ensure_ascii=False))

    if len(seqs) != EXPECTED_EVENT_COUNT:
        raise AssertionError(
            f"Expected {EXPECTED_EVENT_COUNT} unique seq values, found {len(seqs)}"
        )
    if len(tokens) != 1:
        raise AssertionError(f"Expected 1 shared token across all test events, found {len(tokens)}")

    print(
        f"Verified {len(test_events)} test events across {len(jsonl_files)} log file(s): "
        f"{len(seqs)} unique seq values, 1 stable token."
    )


def run_tests(javac: Path, java: Path, jar_path: Path, work_dir: Path) -> None:
    test_source = ROOT / "tests" / "TraceTest.java"
    if not test_source.is_file():
        raise FileNotFoundError(f"Test source not found: {test_source}")

    test_classes_dir = work_dir / "test-classes"
    test_classes_dir.mkdir(parents=True, exist_ok=True)
    run_cmd(
        [
            str(javac),
            "--release",
            "21",
            "-encoding",
            "UTF-8",
            "-proc:none",
            "-cp",
            str(jar_path),
            "-d",
            str(test_classes_dir),
            str(test_source),
        ]
    )

    test_cp = f"{test_classes_dir}{os.pathsep}{jar_path}"

    disabled_dir = work_dir / "run-disabled"
    disabled_dir.mkdir(parents=True, exist_ok=True)
    run_cmd([str(java), "-Dbattlesync.off=true", "-cp", test_cp, "TraceTest"], cwd=disabled_dir)
    verify_disabled_run(disabled_dir)
    print("Verified disabled run produced no logs.")

    enabled_dir = work_dir / "run-enabled"
    enabled_dir.mkdir(parents=True, exist_ok=True)
    run_cmd([str(java), "-cp", test_cp, "TraceTest"], cwd=enabled_dir)
    verify_enabled_run(enabled_dir)


def main() -> int:
    parser = argparse.ArgumentParser(description="Build and test astra-battle-observer.")
    parser.add_argument("--bin", required=True, dest="bin_dir", help="Path to JDK bin directory.")
    parser.add_argument("--mixin", required=True, dest="mixin_jar", help="Path to Mixin JAR.")
    args = parser.parse_args()

    bin_dir = Path(args.bin_dir).resolve()
    mixin_jar = Path(args.mixin_jar).resolve()
    if not bin_dir.is_dir():
        raise FileNotFoundError(f"JDK bin directory not found: {bin_dir}")
    if not mixin_jar.is_file():
        raise FileNotFoundError(f"Mixin JAR not found: {mixin_jar}")

    javac = find_jdk_tool(bin_dir, "javac")
    java = find_jdk_tool(bin_dir, "java")
    jar_path = ROOT / "build" / JAR_NAME

    with tempfile.TemporaryDirectory(prefix="battlesync-build-") as tmp:
        work_dir = Path(tmp)
        build_jar(javac, mixin_jar, work_dir / "classes", jar_path)
        run_tests(javac, java, jar_path, work_dir)

    return 0


if __name__ == "__main__":
    sys.exit(main())
