import hashlib, json, sys, zipfile, zlib
from pathlib import Path

ANIM = "assets/cobblemon/bedrock/generic/animations/evolution.animation.json"
PART = "assets/cobblemon/bedrock/particles/evo_particles.particle.json"
TARGETS = (("anim", ANIM), ("part", PART))
KEY_EVENTS = ("event_implode", "event_smokeburst", "event_evo_wide_impact")
ZIP_ERRS = (OSError, RuntimeError, ValueError, zipfile.BadZipFile, zlib.error)


def match_target(p: str) -> tuple[str, str] | None:
    norm = p.replace("\\", "/")
    return next(((k, norm) for k, t in TARGETS if norm == t or norm.endswith("/" + t)), None)


def jfmt(v: object) -> str:
    return json.dumps(v, ensure_ascii=False, sort_keys=True)


def show_anim(data: dict) -> None:
    anims = data.get("animations")
    anim = anims.get("animation.evolution.evolution") if isinstance(anims, dict) else None
    if not isinstance(anim, dict):
        print("  animation.evolution.evolution: MISSING")
        return
    for k in ("animation_length", "particle_effects", "sound_effects"):
        print(f"  {k}: {jfmt(anim[k]) if k in anim else 'MISSING'}")


def show_part(data: dict) -> None:
    pe = data.get("particle_effect") if isinstance(data.get("particle_effect"), dict) else {}
    comps = pe.get("components") if isinstance(pe.get("components"), dict) else {}
    life = comps.get("minecraft:emitter_lifetime_events")
    tl = life.get("timeline") if isinstance(life, dict) else None
    ev_def = pe.get("events") if isinstance(pe.get("events"), dict) else {}
    v4d = {k for k in ev_def if isinstance(k, str) and k.startswith("event_evo_wide_dust_")}
    found: set[str] = set()
    if isinstance(tl, dict):
        for tk, val in tl.items():
            strs = [x for x in (val if isinstance(val, list) else [val]) if isinstance(x, str)]
            v4d.update(s for s in strs if s.startswith("event_evo_wide_dust_"))
            if hit := [e for e in KEY_EVENTS if e in strs]:
                found.update(hit)
                print(f"  timeline[{tk}] ({', '.join(hit)}): {jfmt(val)}")
    else:
        print("  timeline: MISSING")
    miss = [e for e in KEY_EVENTS if e not in found]
    print(f"  missing_events: {', '.join(miss) if miss else 'none'}")
    print(f"  v4_dust_events: {jfmt(sorted(v4d))}")


def handle(kind: str, cont: str, inner: str, raw: bytes, counts: dict[str, int]) -> int:
    try:
        data = json.loads(raw.decode("utf-8-sig"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        print(f"ERROR json {cont} :: {inner}: {exc}", file=sys.stderr)
        return 1
    if not isinstance(data, dict):
        print(f"ERROR json {cont} :: {inner}: root is not object", file=sys.stderr)
        return 1
    counts[kind] += 1
    print(f"[{kind}] container={cont} | path={inner} | sha256={hashlib.sha256(raw).hexdigest()[:12]}")
    (show_anim if kind == "anim" else show_part)(data)
    return 0


def main() -> int:
    for s in (sys.stdout, sys.stderr):
        if hasattr(s, "reconfigure"): s.reconfigure(encoding="utf-8", errors="replace")
    if len(sys.argv) != 2 or not (root := Path(sys.argv[1])).is_dir():
        print("Usage: audit_sources.py <minecraft_version_dir>", file=sys.stderr)
        return 2
    counts, errors, zips = {"anim": 0, "part": 0}, 0, set()
    scan = ((root / "mods", False, ".jar"), (root / "resourcepacks", False, ".zip"), (root / "global_packs/required_resources", True, ".zip"))
    for d, rec, ext in scan:
        if d.is_dir(): zips.update(p for p in (d.rglob("*") if rec else d.iterdir()) if p.is_file() and p.suffix.lower() == ext)
    for zp in sorted(zips):
        rel = zp.relative_to(root).as_posix()
        try:
            with zipfile.ZipFile(zp, "r") as zf:
                for info in zf.infolist():
                    if not info.is_dir() and (m := match_target(info.filename)):
                        try:
                            errors += handle(m[0], rel, m[1], zf.read(info), counts)
                        except ZIP_ERRS as exc:
                            print(f"ERROR zip-entry {rel} :: {info.filename}: {exc}", file=sys.stderr)
                            errors += 1
        except ZIP_ERRS as exc:
            print(f"ERROR zip {rel}: {exc}", file=sys.stderr)
            errors += 1
    for pd in (root / "resourcepacks", root / "global_packs/required_resources"):
        for fp in (sorted(p for p in pd.rglob("*") if p.is_file()) if pd.is_dir() else ()):
            if m := match_target(fp.relative_to(pd).as_posix()):
                target = ANIM if m[0] == "anim" else PART
                rel = fp.relative_to(root).as_posix()
                cont = rel[: -len(target)].rstrip("/") or pd.relative_to(root).as_posix()
                try:
                    errors += handle(m[0], cont, target, fp.read_bytes(), counts)
                except OSError as exc:
                    print(f"ERROR file {rel}: {exc}", file=sys.stderr)
                    errors += 1
    print(f"Summary: evolution.animation.json={counts['anim']}, evo_particles.particle.json={counts['part']}, errors={errors}")
    missing = [t for k, t in TARGETS if not counts[k]]
    if missing: print(f"ERROR missing resource(s): {', '.join(missing)}", file=sys.stderr)
    return 1 if errors or missing else 0


if __name__ == "__main__":
    raise SystemExit(main())
