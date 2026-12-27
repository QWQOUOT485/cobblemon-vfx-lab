"""Offline build. Requires the unmodified SAN 1.0.6 jar, JDK 21 and ASM 9.9."""
from fixture import fixtures
import argparse
from decimal import Decimal
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

root = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument("original", type=Path)
parser.add_argument("asm", type=Path)
parser.add_argument("--bin", type=Path, help="JDK bin directory")
parser.add_argument("--preview", action="store_true", help="Render contact sheet inputs and side/top MP4 with imageio-ffmpeg")
args = parser.parse_args()
source = args.original.resolve()
asm = args.asm.resolve()
pack = root.parent / "Wide/release/Mega Eclipse Wide Radiance.zip"
output = root / "san-cobblemon招式技能-Inferno.jar"
expected = "8d3ffa371171e16f01f6c1cef0a805e5d47de9b29a2456f9e6e64810e2deac02"
flamethrower = "resourcepacks/iris_moves/data/cobblemon/action_effects/moves/flamethrower.json"
OLD_PAUSES = (0.349, 0.349, 0.299, 3.049)
NEW_PAUSES = (0.349, 1.249, 0.249, 2.199)
EXPECTED_RELEASE = Decimal("1.847")
EXPECTED_TOTAL = Decimal("4.046")
if hashlib.sha256(source.read_bytes()).hexdigest() != expected or source == output:
    raise SystemExit("Expected a separate, unmodified SAN 1.0.6 input")
os.chdir(root)

def _reject_json_constant(token):
    raise ValueError(f"Invalid JSON constant: {token}")

def _no_duplicate_keys(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError(f"Duplicate JSON key: {key!r}")
        obj[key] = value
    return obj

def _exact_pause(value, label):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise SystemExit(f"Expected numeric pause at {label}, got {value!r}")
    return Decimal(str(value))

def patch_flamethrower(raw):
    try:
        data = json.loads(
            raw.decode("utf-8"),
            parse_constant=_reject_json_constant,
            object_pairs_hook=_no_duplicate_keys,
        )
    except (UnicodeDecodeError, json.JSONDecodeError, ValueError) as exc:
        raise SystemExit(f"Invalid flamethrower.json: {exc}") from exc
    if not isinstance(data, dict):
        raise SystemExit("Expected JSON object at root of flamethrower.json")
    timeline = data.get("timeline")
    if not isinstance(timeline, list) or len(timeline) < 5:
        raise SystemExit("Expected timeline list with at least 5 entries in flamethrower.json")

    add_holds = timeline[0]
    if not isinstance(add_holds, dict) or add_holds.get("type") != "add_holds":
        raise SystemExit("Expected timeline[0] to be type 'add_holds'")
    if not isinstance(add_holds.get("holds"), list) or add_holds["holds"] != ["effects"]:
        raise SystemExit(f"Expected timeline[0].holds == ['effects'], got {add_holds.get('holds')!r}")
    add_holds["holds"] = ["effects", "recoil"]

    old_pauses = []
    new_pauses = []
    for idx, (old_val, new_val) in enumerate(zip(OLD_PAUSES, NEW_PAUSES), start=1):
        entry = timeline[idx]
        if not isinstance(entry, dict) or entry.get("type") != "parallel":
            raise SystemExit(f"Expected timeline[{idx}] to be type 'parallel'")
        keyframes = entry.get("keyframes")
        if not isinstance(keyframes, list) or not all(isinstance(kf, dict) for kf in keyframes):
            raise SystemExit(f"Expected timeline[{idx}].keyframes to be a list of objects")
        pauses = [kf for kf in keyframes if kf.get("type") == "pause"]
        if len(pauses) != 1:
            raise SystemExit(f"Expected exactly 1 'pause' keyframe in timeline[{idx}], got {len(pauses)}")
        pause_kf = pauses[0]
        if "pause" not in pause_kf:
            raise SystemExit(f"Missing 'pause' field in timeline[{idx}] pause keyframe")
        actual = _exact_pause(pause_kf["pause"], f"timeline[{idx}]")
        if actual != Decimal(str(old_val)):
            raise SystemExit(f"Expected pause {old_val} in timeline[{idx}], got {pause_kf['pause']!r}")
        old_pauses.append(actual)
        pause_kf["pause"] = new_val
        new_pauses.append(Decimal(str(new_val)))

    if sum(old_pauses) != EXPECTED_TOTAL or sum(new_pauses) != EXPECTED_TOTAL:
        raise SystemExit("Pause total mismatch in flamethrower.json")
    if sum(new_pauses[:3]) != EXPECTED_RELEASE:
        raise SystemExit("Pause release time mismatch in flamethrower.json")

    removes = [kf for kf in timeline[4]["keyframes"] if kf.get("type") == "remove_holds"]
    if len(removes) != 1:
        raise SystemExit(f"Expected exactly 1 'remove_holds' keyframe in timeline[4], got {len(removes)}")
    remove_kf = removes[0]
    if not isinstance(remove_kf.get("holds"), list) or remove_kf["holds"] != ["effects"]:
        raise SystemExit(f"Expected timeline[4] remove_holds.holds == ['effects'], got {remove_kf.get('holds')!r}")
    remove_kf["holds"] = ["effects", "recoil"]

    return (json.dumps(data, indent=2, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")

def jdk(cmd, *params, capture=False):
    exe = args.bin / cmd if args.bin else cmd
    return subprocess.run([exe, *params], check=True, stdout=subprocess.PIPE if capture else None).stdout

for folder in ("out", "test", "inspect"):
    Path(folder).mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(dir=root) as work:
    base = Path(work) / "base.jar"
    base.write_bytes(source.read_bytes())
    patched = ("Iris$Shot","Iris$Brush","Pulse")
    with zipfile.ZipFile(base) as z:
        for name in patched:
            z.extract("irisflare/"+name+".class","inspect")
    jdk("javac", "--release", "21", "-cp", asm, "-d", "test", "Patch.java")
    jdk("java", "-cp", f"test{os.pathsep}{asm}", "Patch")
    doubles = Path(work)/"doubles"
    jdk("javac","--release","21","-d",doubles,*fixtures(work))
    jdk("javac", "--release", "21", "-cp", os.pathsep.join(map(str,["out",base,doubles])), "-d", "out",
        "Nozzle.java","LivePose.java","Inferno.java")
    jar = Path(work) / "candidate.jar"
    with zipfile.ZipFile(base) as z, zipfile.ZipFile(pack) as mega, zipfile.ZipFile(jar,"w") as out:
        patched_entries = {"irisflare/"+n+".class" for n in patched}
        flamethrower_seen = False
        for entry in z.infolist():
            if entry.filename in patched_entries:
                continue
            if entry.filename == flamethrower:
                if flamethrower_seen:
                    raise SystemExit(f"Duplicate entry in base jar: {flamethrower}")
                flamethrower_seen = True
                out.writestr(entry, patch_flamethrower(z.read(entry)))
            else:
                out.writestr(entry, z.read(entry))
        if not flamethrower_seen:
            raise SystemExit(f"Missing entry in base jar: {flamethrower}")
        for entry in mega.infolist():
            if entry.filename.startswith("assets/") and not entry.is_dir():
                out.writestr(entry, mega.read(entry))
        for cls in (*patched,"Inferno","Emitter","Nozzle","LivePose"):
            name = f"irisflare/{cls}.class"
            out.write(Path("out")/name,name)
    subprocess.run([sys.executable,"verify.py",base,pack,jar],check=True)
    jdk("javac","--release","21","-cp",f"{jar}{os.pathsep}{doubles}","-d","test","Review.java","Check.java","SyncCheck.java")
    def run(path, cls, *params, capture=False):
        return jdk("java","-Xmx512m","-Xverify:all","-Djava.awt.headless=true","-cp",
                   f"test{os.pathsep}{path}{os.pathsep}{doubles}",f"irisflare.{cls}",*params,capture=capture)
    if run(base,"Check","other",capture=True) != run(jar,"Check","other",capture=True):
        raise SystemExit("Unexpected change to other moves")
    run(jar,"Check")
    run(jar,"SyncCheck")
    if args.preview:
        import imageio_ffmpeg
        run(jar,"Review","wire")
        run(jar,"Review")
        ff = imageio_ffmpeg.get_ffmpeg_exe()
        subprocess.run([ff,"-loglevel","error","-y","-framerate","60","-i","review/f%03d.png",
                        "-c:v","libx264","-pix_fmt","yuv420p","-crf","15","-movflags","+faststart","review/Inferno.mp4"],check=True)
    if output.exists():
        with zipfile.ZipFile(jar) as a, zipfile.ZipFile(output) as b:
            files = lambda z: {n for n in z.namelist() if not n.endswith("/")}
            if files(a)==files(b) and all(a.read(n)==b.read(n) for n in files(a)):
                print("All payloads match existing build")
                sys.exit(0)
    jar.replace(output)
print(output)
