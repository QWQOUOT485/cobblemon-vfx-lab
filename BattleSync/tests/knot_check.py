"""Isolated Fabric KnotClient mixin verification script (Windows, Python 3.11 stdlib)."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from typing import Callable
import zipfile

COBBLEMON_PREFIX = "com.cobblemon.mod.common."
TARGETS: tuple[tuple[str, int], ...] = (
    (f"{COBBLEMON_PREFIX}battles.interpreter.instructions.MoveInstruction", 2),
    (f"{COBBLEMON_PREFIX}battles.interpreter.instructions.DamageInstruction", 4),
    (f"{COBBLEMON_PREFIX}battles.interpreter.instructions.FaintInstruction", 1),
    (f"{COBBLEMON_PREFIX}client.net.battle.BattleHealthChangeHandler", 2),
    (f"{COBBLEMON_PREFIX}client.battle.animations.HealthChangeAnimation", 2),
    (f"{COBBLEMON_PREFIX}api.moves.animations.ActionEffects", 1),
    ("irisflare.Nozzle", 1),
)

FABRIC_LOADER_JAR = "fabric-loader-0.19.1.jar"
SAN_MOD_JAR = "san-cobblemon招式技能.jar"
READY_MARKER = "OBSERVER_MIXINS_CHECKED"
KNOT_TIMEOUT_SECONDS = 90
JAVAP_TIMEOUT_SECONDS = 30

FORBIDDEN_OUTPUT_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    (
        "Mixin apply failure",
        re.compile(r"Mixin apply .*failed", re.IGNORECASE),
    ),
    (
        "InvalidInjectionException",
        re.compile(r"InvalidInjectionException", re.IGNORECASE),
    ),
)

INJECTED_CALL_RE = re.compile(r"invoke.*Method .*\$battlesync\$\w+:", re.IGNORECASE)


def safe_print(text: str) -> None:
    encoding = getattr(sys.stdout, "encoding", None) or "utf-8"
    print(text.encode(encoding, errors="replace").decode(encoding, errors="replace"))


def resolve_jdk_tool(bin_dir: Path, name: str) -> Path:
    for candidate_name in (f"{name}.exe", name):
        candidate = bin_dir / candidate_name
        if candidate.is_file():
            return candidate
    raise RuntimeError(f"JDK tool '{name}' not found under {bin_dir}")


def find_single(paths: list[Path], description: str) -> Path:
    if len(paths) != 1:
        listed = ", ".join(str(p) for p in paths) if paths else "<none>"
        raise RuntimeError(f"Expected exactly 1 {description}, found {len(paths)}: {listed}")
    return paths[0]


def ensure_absent(path: Path, label: str) -> None:
    if path.exists() or path.is_symlink():
        raise RuntimeError(f"{label} path must not already exist: {path}")


def is_cobblemon_class(entry_name: str) -> bool:
    return entry_name.startswith("com/cobblemon/") and entry_name.endswith(".class")


def is_direct_irisflare_class(entry_name: str) -> bool:
    if not (entry_name.startswith("irisflare/") and entry_name.endswith(".class")):
        return False
    remainder = entry_name[len("irisflare/"):]
    return bool(remainder) and "/" not in remainder


def build_lab_jar(classes_dir: Path, dest_jar: Path) -> None:
    probe_class = classes_dir / "lab" / "LoadProbe.class"
    if not probe_class.is_file():
        raise RuntimeError(f"Compiled probe class not found: {probe_class}")

    metadata = {
        "schemaVersion": 1,
        "id": "observer_lab",
        "version": "1.0.0",
        "entrypoints": {
            "preLaunch": ["lab.LoadProbe"],
        },
    }
    metadata_bytes = json.dumps(metadata, indent=2).encode("utf-8")

    with zipfile.ZipFile(dest_jar, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("fabric.mod.json", metadata_bytes)
        for class_file in sorted((classes_dir / "lab").glob("*.class")):
            if class_file.is_file():
                arcname = class_file.relative_to(classes_dir).as_posix()
                zf.write(class_file, arcname)


def build_fixture_jar(
    source_jar: Path,
    dest_jar: Path,
    predicate: Callable[[str], bool],
    mod_id: str,
    version: str,
) -> int:
    metadata = {
        "schemaVersion": 1,
        "id": mod_id,
        "version": version,
    }
    metadata_bytes = json.dumps(metadata, indent=2).encode("utf-8")

    copied = 0
    seen: set[str] = set()
    with (
        zipfile.ZipFile(source_jar, "r") as src_zf,
        zipfile.ZipFile(dest_jar, "w", compression=zipfile.ZIP_DEFLATED) as dst_zf,
    ):
        dst_zf.writestr("fabric.mod.json", metadata_bytes)
        for info in src_zf.infolist():
            if info.is_dir():
                continue
            name = info.filename
            if not predicate(name) or name in seen:
                continue
            seen.add(name)
            dst_zf.writestr(name, src_zf.read(info))
            copied += 1

    if copied == 0:
        raise RuntimeError(f"Fixture jar {mod_id} copied 0 class files from {source_jar}")
    return copied


def run_process(
    cmd: list[str],
    *,
    cwd: Path | None = None,
    timeout: int = 90,
) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            cmd,
            cwd=cwd,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        partial = ""
        if exc.stdout:
            if isinstance(exc.stdout, bytes):
                partial = exc.stdout.decode("utf-8", errors="replace")
            else:
                partial = exc.stdout
        if partial:
            safe_print(partial)
        raise RuntimeError(f"Command timed out after {timeout}s: {cmd[0]}") from exc


def find_forbidden_markers(text: str, source_label: str) -> list[str]:
    hits: list[str] = []
    for label, pattern in FORBIDDEN_OUTPUT_PATTERNS:
        match = pattern.search(text)
        if match is not None:
            hits.append(f"{source_label} contains {label}: {match.group(0)!r}")
    return hits


def exported_class_path(exported_root: Path, binary_name: str) -> Path:
    parts = binary_name.split(".")
    return exported_root.joinpath(*parts[:-1], f"{parts[-1]}.class")


def verify_exported_classes(javap_exe: Path, exported_root: Path) -> None:
    if not exported_root.is_dir():
        raise RuntimeError(f"Exported mixin class directory does not exist: {exported_root}")

    failures: list[str] = []
    for target, expected_count in TARGETS:
        class_file = exported_class_path(exported_root, target)
        if not class_file.is_file():
            msg = f"{target}: missing exported class file {class_file}"
            safe_print(f"FAIL {msg}")
            failures.append(msg)
            continue

        proc = run_process(
            [str(javap_exe), "-p", "-c", str(class_file)],
            timeout=JAVAP_TIMEOUT_SECONDS,
        )
        if proc.returncode != 0:
            msg = f"{target}: javap exited with code {proc.returncode}"
            safe_print(f"FAIL {msg}")
            if proc.stdout:
                safe_print(proc.stdout)
            failures.append(msg)
            continue

        distinct_calls: dict[str, str] = {}
        for line in proc.stdout.splitlines():
            match = INJECTED_CALL_RE.search(line)
            if match is not None:
                matched = match.group(0)
                distinct_calls.setdefault(matched.casefold(), matched)

        actual_count = len(distinct_calls)
        if actual_count != expected_count:
            msg = f"{target}: expected {expected_count} distinct $battlesync$ call(s), got {actual_count}"
            safe_print(f"FAIL {msg}")
            for call in sorted(distinct_calls.values()):
                safe_print(f"  - {call}")
            failures.append(msg)
        else:
            safe_print(f"PASS {target}: {actual_count}/{expected_count} distinct $battlesync$ call(s)")

    if failures:
        raise RuntimeError("Bytecode verification failed:\n" + "\n".join(failures))


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run isolated Fabric KnotClient mixin verification for BattleSync observer."
    )
    parser.add_argument("--bin", required=True, type=Path, help="JDK bin directory")
    parser.add_argument(
        "--libraries",
        required=True,
        type=Path,
        help="Path to Minecraft libraries directory",
    )
    parser.add_argument(
        "--game",
        required=True,
        type=Path,
        help="Path to Minecraft version/game folder containing a single jar and mods/",
    )
    parser.add_argument("--observer", required=True, type=Path, help="Path to observer jar")
    parser.add_argument(
        "--export",
        required=True,
        type=Path,
        help="New destination directory to copy exported .mixin.out/class after success",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()

    bin_dir = args.bin.expanduser().resolve()
    libraries_dir = args.libraries.expanduser().resolve()
    game_dir = args.game.expanduser().resolve()
    observer_jar = args.observer.expanduser().resolve()
    export_dir = args.export.expanduser().resolve()

    if not bin_dir.is_dir():
        raise RuntimeError(f"--bin is not a directory: {bin_dir}")
    if not libraries_dir.is_dir():
        raise RuntimeError(f"--libraries is not a directory: {libraries_dir}")
    if not game_dir.is_dir():
        raise RuntimeError(f"--game is not a directory: {game_dir}")
    if not observer_jar.is_file():
        raise RuntimeError(f"--observer is not a file: {observer_jar}")
    ensure_absent(export_dir, "--export")

    javac_exe = resolve_jdk_tool(bin_dir, "javac")
    java_exe = resolve_jdk_tool(bin_dir, "java")
    javap_exe = resolve_jdk_tool(bin_dir, "javap")

    load_probe_src = Path(__file__).resolve().parent / "LoadProbe.java"
    if not load_probe_src.is_file():
        raise RuntimeError(f"LoadProbe source not found: {load_probe_src}")

    game_mods_dir = game_dir / "mods"
    if not game_mods_dir.is_dir():
        raise RuntimeError(f"Game mods directory not found: {game_mods_dir}")

    fabric_loader_jar = find_single(
        sorted(p for p in libraries_dir.rglob(FABRIC_LOADER_JAR) if p.is_file()),
        FABRIC_LOADER_JAR,
    )
    game_jar = find_single(
        sorted(p for p in game_dir.glob("*.jar") if p.is_file()),
        "game jar under --game",
    )
    library_jars = sorted(p for p in libraries_dir.rglob("*.jar") if p.is_file())
    if not library_jars:
        raise RuntimeError(f"No library jars found under {libraries_dir}")

    kotlin_jar = find_single(
        sorted(p for p in game_mods_dir.glob("*fabric-language-kotlin*.jar") if p.is_file()),
        "fabric-language-kotlin jar under game/mods",
    )
    cobblemon_jar = find_single(
        sorted(p for p in game_mods_dir.glob("*Cobblemon-fabric-1.8.4*.jar") if p.is_file()),
        "Cobblemon-fabric-1.8.4 jar under game/mods",
    )
    san_jar = game_mods_dir / SAN_MOD_JAR
    if not san_jar.is_file():
        raise RuntimeError(f"Required mod jar not found: {san_jar}")

    classpath = os.pathsep.join(str(p) for p in (*library_jars, game_jar))
    target_arg = ",".join(target for target, _ in TARGETS)

    with tempfile.TemporaryDirectory(prefix="observer_knot_lab_") as tmp_root:
        tmp_path = Path(tmp_root)
        probe_classes_dir = tmp_path / "probe_classes"
        probe_classes_dir.mkdir(parents=True, exist_ok=True)
        lab_dir = tmp_path / "lab"
        mods_dir = lab_dir / "mods"
        mods_dir.mkdir(parents=True, exist_ok=True)

        compile_proc = run_process(
            [
                str(javac_exe),
                "-proc:none",
                "-encoding",
                "UTF-8",
                "-cp",
                str(fabric_loader_jar),
                "-d",
                str(probe_classes_dir),
                str(load_probe_src),
            ],
            timeout=60,
        )
        if compile_proc.returncode != 0:
            if compile_proc.stdout:
                safe_print(compile_proc.stdout)
            raise RuntimeError(f"Failed to compile {load_probe_src} (exit {compile_proc.returncode})")

        build_lab_jar(probe_classes_dir, mods_dir / "lab.jar")
        shutil.copy2(observer_jar, mods_dir / observer_jar.name)
        shutil.copy2(kotlin_jar, mods_dir / kotlin_jar.name)

        cobblemon_count = build_fixture_jar(
            cobblemon_jar,
            mods_dir / "fixture-cobblemon.jar",
            is_cobblemon_class,
            mod_id="cobblemon",
            version="1.8.4+1.21.1",
        )
        san_count = build_fixture_jar(
            san_jar,
            mods_dir / "fixture-test_san.jar",
            is_direct_irisflare_class,
            mod_id="test_san",
            version="1.0.6",
        )
        safe_print(
            f"Prepared fixture jars: cobblemon={cobblemon_count} classes, test_san={san_count} classes"
        )

        knot_cmd = [
            str(java_exe),
            "-Xmx1g",
            "-Djava.awt.headless=true",
            "-Dmixin.debug.export=true",
            f"-Dlab.targets={target_arg}",
            "-cp",
            classpath,
            "net.fabricmc.loader.impl.launch.knot.KnotClient",
        ]
        knot_proc = run_process(knot_cmd, cwd=lab_dir, timeout=KNOT_TIMEOUT_SECONDS)
        output = knot_proc.stdout or ""
        safe_print(output)

        errors: list[str] = []
        if knot_proc.returncode != 0:
            errors.append(f"KnotClient exited with code {knot_proc.returncode}")
        if READY_MARKER not in output:
            errors.append(f"Missing {READY_MARKER} in KnotClient output")
        errors.extend(find_forbidden_markers(output, "KnotClient output"))

        latest_log = lab_dir / "logs" / "latest.log"
        if latest_log.is_file():
            log_text = latest_log.read_text(encoding="utf-8", errors="replace")
            errors.extend(find_forbidden_markers(log_text, "logs/latest.log"))

        if errors:
            raise RuntimeError("KnotClient verification failed:\n" + "\n".join(errors))

        exported_root = lab_dir / ".mixin.out" / "class"
        verify_exported_classes(javap_exe, exported_root)

        ensure_absent(export_dir, "--export")
        shutil.copytree(exported_root, export_dir)
        safe_print(f"Exported verified classes to {export_dir}")

    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        safe_print(f"ERROR: {exc}")
        raise SystemExit(1)
