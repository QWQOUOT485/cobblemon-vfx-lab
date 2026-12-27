import json
import os
import shutil
import subprocess
import sys
import tempfile
import uuid
import zipfile
from pathlib import Path, PurePosixPath


def q(s: str) -> str:
    return '"' + s.replace("\\", "/").replace('"', '\\"') + '"'


def is_win64(s: str) -> bool:
    t = s.lower()
    if "natives-" not in t:
        return True
    return "windows" in t and not any(b in t for b in ("arm64", "aarch64", "x86", "windows-32"))


def rules_ok(lib: dict) -> bool:
    rules = lib.get("rules")
    if not rules:
        return True
    ok = False
    for r in rules:
        o = r.get("os")
        if not o or (
            o.get("name", "windows") == "windows"
            and o.get("arch", "x64") in ("x64", "amd64", "x86_64")
        ):
            ok = r.get("action") == "allow"
    return ok


def maven_rel(coord: str, cls: str | None = None) -> str:
    base, _, ext = coord.partition("@")
    ext = ext or "jar"
    g, a, v, *rest = base.split(":")
    c = cls if cls is not None else (rest[0] if rest else "")
    return f"{g.replace('.', '/')}/{a}/{v}/{a}-{v}{f'-{c}' if c else ''}.{ext}"


def locate(libs_dir: Path, rel: str) -> Path | None:
    p = libs_dir / rel
    if p.is_file():
        return p
    if "org/spongepowered/mixin" in rel:
        alt = libs_dir / rel.replace("org/spongepowered/mixin", "net/fabricmc/sponge-mixin")
        if alt.is_file():
            return alt
    return None


def add_uniq(out: list[Path], seen: set[str], p: Path) -> None:
    rp = p.resolve()
    k = str(rp).lower()
    if k not in seen:
        seen.add(k)
        out.append(rp)


def resolve_libs(meta: dict, libs_dir: Path) -> tuple[list[Path], list[Path]]:
    out, nats, seen, nseen = [], [], set(), set()
    for lib in meta.get("libraries", []):
        if not rules_ok(lib):
            continue
        dl = lib.get("downloads") or {}
        name = lib.get("name", "")
        rel = (dl.get("artifact") or {}).get("path") or (maven_rel(name) if name else "")
        if rel and is_win64(rel) and is_win64(name):
            if p := locate(libs_dir, rel):
                add_uniq(out, seen, p)
                if "natives-" in rel.lower() or "natives-" in name.lower():
                    add_uniq(nats, nseen, p)
        nat = lib.get("natives")
        if isinstance(nat, dict) and (key := nat.get("windows")):
            key = key.replace("${arch}", "64")
            crel = ((dl.get("classifiers") or {}).get(key) or {}).get("path") or (
                maven_rel(name, key) if name else ""
            )
            if crel and is_win64(crel) and (cp := locate(libs_dir, crel)):
                add_uniq(out, seen, cp)
                add_uniq(nats, nseen, cp)
    for marker in ("fabric-loader", "sponge-mixin"):
        if not any(marker in p.as_posix().lower() for p in out):
            found = sorted(p for p in libs_dir.glob(f"net/fabricmc/{marker}/**/*.jar") if p.is_file())
            if found:
                add_uniq(out, seen, found[-1])
    return out, nats


def extract_kotlin(mods_dir: Path, dst: Path) -> list[Path]:
    out: list[Path] = []
    for mod in sorted(mods_dir.glob("*fabric-language-kotlin*.jar")):
        with zipfile.ZipFile(mod) as zf:
            for n in sorted(zf.namelist()):
                bn = PurePosixPath(n).name
                if n.startswith("META-INF/jars/") and bn.lower().endswith(".jar") and "kotlin-stdlib" in bn.lower():
                    p = dst / bn
                    p.write_bytes(zf.read(n))
                    out.append(p)
    return out


def extract_natives(nats: list[Path], nat_dir: Path) -> None:
    nat_dir.mkdir(parents=True, exist_ok=True)
    for j in nats:
        with zipfile.ZipFile(j) as zf:
            for n in zf.namelist():
                if n.lower().endswith(".dll") and not n.startswith("META-INF/"):
                    (nat_dir / PurePosixPath(n).name).write_bytes(zf.read(n))


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit("Usage: build.py <versiondir> <jdkbin>")
    vdir, jdk = Path(sys.argv[1]), Path(sys.argv[2])
    if not vdir.is_absolute() or not jdk.is_absolute():
        sys.exit("versiondir and jdkbin must be absolute paths")
    vdir, jdk = vdir.resolve(), jdk.resolve()
    sdir, root = Path(__file__).resolve().parent, vdir.parent.parent
    meta = json.loads((vdir / f"{vdir.name}.json").read_text(encoding="utf-8-sig"))
    vjar = vdir / f"{vdir.name}.jar"
    if not vjar.is_file():
        sys.exit(f"Missing {vjar}")
    javac = jdk / ("javac.exe" if (jdk / "javac.exe").is_file() else "javac")
    java = jdk / ("java.exe" if (jdk / "java.exe").is_file() else "java")
    libs, nats = resolve_libs(meta, root / "libraries")
    srcs = sorted((sdir / "src").rglob("*.java"))
    mods_dir = vdir / "mods"
    remapped = sorted(vdir.glob(".fabric/remappedJars/**/client-intermediary.jar"))
    cobble = sorted(mods_dir.glob("*Cobblemon-fabric-1.8.4*.jar"))
    if not srcs or not remapped or not cobble:
        sys.exit("Missing src/*.java, client-intermediary.jar, or Cobblemon 1.8.4 jar")
    reqs = ("fabric.mod.json", "pearl.mixins.json")
    for r in reqs:
        if not (sdir / r).is_file():
            sys.exit(f"Missing {r}")
    out_jar = sdir / "local" / "pearl-cinema-dev.jar"
    out_jar.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="pearl_build_") as td:
        tdir = Path(td)
        classes = tdir / "classes"
        classes.mkdir()
        kt = extract_kotlin(mods_dir, tdir)
        shutil.copyfile(cobble[0], tdir / 'cobble.jar')
        cobble = [tdir / 'cobble.jar']
        comp_cp, seen = [], set()
        for p in (*libs, *remapped, *cobble, *kt):
            add_uniq(comp_cp, seen, p)
        cp_str = os.pathsep.join(str(p) for p in comp_cp)
        subprocess.run(
            [str(javac), "--release", "21", "-encoding", "UTF-8", "-proc:none", "-cp", cp_str, "-d", str(classes), *(str(p) for p in srcs)],
            cwd=sdir, check=True,
        )
        subprocess.run(
            [str(java), "-ea", "-cp", f"{classes}{os.pathsep}{cp_str}", "com.cobblemonvfx.cinema.DirectorTest"],
            cwd=sdir, check=True,
        )
        subprocess.run([str(java), "-ea", "-cp", str(classes), "com.cobblemonvfx.cinema.CueTest"],check=True)
        fd, tmp_name = tempfile.mkstemp(dir=out_jar.parent, suffix=".jar")
        os.close(fd)
        tmp_jar = Path(tmp_name)
        try:
            with zipfile.ZipFile(tmp_jar, "w", zipfile.ZIP_DEFLATED) as zf:
                for f in sorted(classes.rglob("*")):
                    if f.is_file() and not f.stem.endswith("Test") and not f.stem.startswith("DirectorTest$"):
                        zf.write(f, f.relative_to(classes).as_posix())
                for r in reqs:
                    zf.write(sdir / r, r)
            os.replace(tmp_jar, out_jar)
        except BaseException:
            tmp_jar.unlink(missing_ok=True)
            raise
    lab = sdir / "local" / "lab"
    nat_dir, home_dir = lab / "natives", lab / "home"
    home_dir.mkdir(parents=True, exist_ok=True)
    extract_natives(nats, nat_dir)
    lcp, lseen = [], set()
    for p in (*libs, vjar):
        add_uniq(lcp, lseen, p)
    uid = str(uuid.uuid3(uuid.NAMESPACE_OID, "OfflinePlayer:PearlLab"))
    args = [
        "-Xmx5G", "-Dpearl.trace=true",
        f"-Djava.library.path={nat_dir.as_posix()}",
        f"-Duser.home={home_dir.as_posix()}",
        "-cp", os.pathsep.join(p.as_posix() for p in lcp),
        "net.fabricmc.loader.impl.launch.knot.KnotClient",
        "--username", "PearlLab", "--accessToken", "0", "--uuid", uid,
        "--version", "1.21.1",
        "--assetsDir", (root / "assets").as_posix(), "--assetIndex", "17",
        "--width", "960", "--height", "540",
        "--gameDir", lab.as_posix(),
    ]
    (lab / "launch.args").write_text("\n".join(q(a) for a in args) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()


