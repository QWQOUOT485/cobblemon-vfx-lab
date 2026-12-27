import json
import math
import re
import sys
import zipfile

SPECIES_RE = re.compile(r"^data/cobblemon/species/generation[^/]+/([^/]+)\.json$")
POSER_RE = re.compile(r"^assets/cobblemon/bedrock/pokemon/posers/\d{4}_([^/]+)/([^/]+)\.json$")

MULTS = (0.75, 1.0, 1.5, 2.0)
FOVS = (30.0, 70.0, 110.0)
ASPECTS = (4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0)
TOL = 1e-12


def clamp(x: float, lo: float, hi: float) -> float:
    return lo if x < lo else (hi if x > hi else x)


def pos_num(v: object) -> float | None:
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return None
    f = float(v)
    return f if math.isfinite(f) and f > 0.0 else None


def read_json_obj(zf: zipfile.ZipFile, name: str) -> dict | None:
    try:
        with zf.open(name) as fh:
            data = json.load(fh)
    except (json.JSONDecodeError, UnicodeDecodeError, ValueError):
        return None
    return data if isinstance(data, dict) else None


def safe_distance(span: float, h: float, w: float, tan_v: float, aspect: float) -> float:
    return max(span * 1.63 * max(1.0, 1.777 / aspect), h * 1.46 + w * 0.23) * 0.70 / tan_v


def req_yaw0(h: float, w: float, tan_v: float, aspect: float) -> float:
    return w * 0.5 + max(h * 0.5 / tan_v, w * 0.5 / (tan_v * aspect)) / 0.8


def req_diag(h: float, w: float, tan_v: float, aspect: float) -> float:
    r = w / math.sqrt(2)
    depth = math.hypot(r, h / 2)
    vertical = min(depth, h / 2 + math.sin(0.41) * r)
    guard = depth + max(vertical, r / aspect) / (0.80 * tan_v)
    return guard


def verify_corners(d: float, h: float, w: float, tan_v: float, aspect: float) -> float:
    half_w = w / 2
    half_h = h / 2
    corners = tuple(
        (x, y, z)
        for x in (-half_w, half_w)
        for y in (-half_h, half_h)
        for z in (-half_w, half_w)
    )
    peak = 0.0
    for yaw in (0.0, math.pi / 8, math.pi / 4):
        cy, sy = math.cos(yaw), math.sin(yaw)
        for pitch in (-0.04, 0.11, 0.26, 0.41):
            cp, sp = math.cos(pitch), math.sin(pitch)
            for x, y, z in corners:
                x1 = x * cy + z * sy
                z1 = -x * sy + z * cy
                y2 = y * cp - z1 * sp
                z2 = y * sp + z1 * cp
                depth = d - z2
                assert depth > 0.0, f"non-positive depth {depth}"
                ratio = max(
                    abs(x1) / (depth * tan_v * aspect),
                    abs(y2) / (depth * tan_v),
                )
                assert ratio <= 0.8 + 1e-8, f"normalized coord {ratio} exceeds 0.8"
                peak = max(peak, ratio)
    return peak


def fmt_case(label: str, entry: tuple) -> str:
    ratio, deficit, stem, mult, fov, aspect, dist, req, h, w, span = entry
    status = "VIOLATION" if dist < req else "PASS"
    return (
        f"{label} worst case [{status}]: stem={stem} mult={mult:g} fov={fov:g} "
        f"aspect={aspect:.4f} D={dist:.6f} req={req:.6f} ratio={ratio:.6f} "
        f"deficit={deficit:.6f} h={h:.6f} w={w:.6f} span={span:.6f}"
    )


def main() -> int:
    if len(sys.argv) != 2:
        print("Usage: python3 audit_framing.py <cobblemon-1.8.4.jar>", file=sys.stderr)
        return 2

    jar_path = sys.argv[1]
    species_map: dict[str, list[str]] = {}
    poser_map: dict[str, list[str]] = {}

    matched = 0
    skipped = 0
    skip_reasons = {
        "ambiguous_species": 0,
        "unmatched_poser": 0,
        "ambiguous_poser": 0,
        "invalid_json": 0,
        "invalid_fields": 0,
    }

    if not __debug__:
        raise RuntimeError("Run without -O so the projection checks are active.")
    corner_peak = 0.0
    total_cases = 0
    base_viol = 0
    base_viol_species: set[str] = set()
    prop_viol_yaw0 = 0
    prop_viol_yaw0_species: set[str] = set()
    prop_viol_diag = 0
    prop_viol_diag_species: set[str] = set()
    worst_base: tuple | None = None

    with zipfile.ZipFile(jar_path, "r") as zf:
        for info in zf.infolist():
            if info.is_dir():
                continue
            name = info.filename
            m = SPECIES_RE.match(name)
            if m:
                species_map.setdefault(m.group(1), []).append(name)
                continue
            m = POSER_RE.match(name)
            if m and m.group(1) == m.group(2):
                poser_map.setdefault(m.group(1), []).append(name)

        total_species = sum(len(v) for v in species_map.values())

        for stem in sorted(species_map):
            spaths = species_map[stem]
            if len(spaths) != 1:
                skipped += len(spaths)
                skip_reasons["ambiguous_species"] += len(spaths)
                continue

            ppaths = poser_map.get(stem, [])
            if len(ppaths) == 0:
                skipped += 1
                skip_reasons["unmatched_poser"] += 1
                continue
            if len(ppaths) > 1:
                skipped += 1
                skip_reasons["ambiguous_poser"] += 1
                continue

            sdata = read_json_obj(zf, spaths[0])
            pdata = read_json_obj(zf, ppaths[0])
            if sdata is None or pdata is None:
                skipped += 1
                skip_reasons["invalid_json"] += 1
                continue

            hitbox = sdata.get("hitbox")
            width = pos_num(hitbox.get("width")) if isinstance(hitbox, dict) else None
            height = pos_num(hitbox.get("height")) if isinstance(hitbox, dict) else None
            base_scale = pos_num(sdata.get("baseScale"))
            profile_scale = pos_num(pdata.get("profileScale"))
            if width is None or height is None or base_scale is None or profile_scale is None:
                skipped += 1
                skip_reasons["invalid_fields"] += 1
                continue

            matched += 1
            d_grid: dict[tuple[float, float, float], float] = {}
            p_grid: dict[tuple[float, float, float], float] = {}

            for mult in MULTS:
                h = height * base_scale * mult
                w = width * base_scale * mult
                span = base_scale * mult / clamp(profile_scale, 0.06, 8.0)
                for fov in FOVS:
                    tan_v = math.tan(math.radians(fov) * 0.5)
                    for aspect in ASPECTS:
                        d = safe_distance(span, h, w, tan_v, aspect)
                        r0 = req_yaw0(h, w, tan_v, aspect)
                        rd = req_diag(h, w, tan_v, aspect)
                        dp = max(d, rd)
                        corner_peak = max(corner_peak, verify_corners(dp, h, w, tan_v, aspect))

                        assert math.isfinite(d) and d > 0.0, f"non-finite/non-positive D for {stem}"
                        assert math.isfinite(dp) and dp > 0.0, f"non-finite/non-positive D_prop for {stem}"

                        d_grid[(mult, fov, aspect)] = d
                        p_grid[(mult, fov, aspect)] = dp
                        total_cases += 1

                        if d < r0:
                            base_viol += 1
                            base_viol_species.add(stem)
                        ratio0 = d / r0
                        if worst_base is None or ratio0 < worst_base[0]:
                            worst_base = (ratio0, r0 - d, stem, mult, fov, aspect, d, r0, h, w, span)

                        if dp < r0:
                            prop_viol_yaw0 += 1
                            prop_viol_yaw0_species.add(stem)
                        if dp < rd:
                            prop_viol_diag += 1
                            prop_viol_diag_species.add(stem)

            for fov in FOVS:
                for aspect in ASPECTS:
                    d1 = d_grid[(1.0, fov, aspect)]
                    p1 = p_grid[(1.0, fov, aspect)]
                    for mult in MULTS:
                        assert math.isclose(
                            d_grid[(mult, fov, aspect)], d1 * mult, rel_tol=TOL, abs_tol=TOL
                        ), f"D not linear with scale for {stem}"
                        assert math.isclose(
                            p_grid[(mult, fov, aspect)], p1 * mult, rel_tol=TOL, abs_tol=TOL
                        ), f"D_prop not linear with scale for {stem}"

            for mult in MULTS:
                for aspect in ASPECTS:
                    for i in range(len(FOVS) - 1):
                        dn, dw = d_grid[(mult, FOVS[i], aspect)], d_grid[(mult, FOVS[i + 1], aspect)]
                        pn, pw = p_grid[(mult, FOVS[i], aspect)], p_grid[(mult, FOVS[i + 1], aspect)]
                        assert dn + TOL * max(1.0, dw) >= dw, f"D decreased with narrower FOV for {stem}"
                        assert pn + TOL * max(1.0, pw) >= pw, f"D_prop decreased with narrower FOV for {stem}"
                for fov in FOVS:
                    for i in range(len(ASPECTS) - 1):
                        dn, dw = d_grid[(mult, fov, ASPECTS[i])], d_grid[(mult, fov, ASPECTS[i + 1])]
                        pn, pw = p_grid[(mult, fov, ASPECTS[i])], p_grid[(mult, fov, ASPECTS[i + 1])]
                        assert dn + TOL * max(1.0, dw) >= dw, f"D decreased with narrower aspect for {stem}"
                        assert pn + TOL * max(1.0, pw) >= pw, f"D_prop decreased with narrower aspect for {stem}"

    assert matched + skipped == total_species

    print("NUMERIC SWEEP ONLY: Shot.Bounds.safeDistance approximation; no rendered guarantee. No asset exports.")
    print(f"JAR: {jar_path}")
    print(f"Species counts: total_species={total_species} matched={matched} skipped={skipped}")
    print(
        "Skip breakdown: "
        f"ambiguous_species={skip_reasons['ambiguous_species']} "
        f"unmatched_poser={skip_reasons['unmatched_poser']} "
        f"ambiguous_poser={skip_reasons['ambiguous_poser']} "
        f"invalid_json={skip_reasons['invalid_json']} "
        f"invalid_fields={skip_reasons['invalid_fields']}"
    )

    if matched == 0 or worst_base is None:
        print("No matched species with valid fields; sweep aborted.")
        return 1

    print(
        f"Sweep grid: mults={MULTS} fovs={FOVS} aspects=({', '.join(f'{a:.4f}' for a in ASPECTS)}) "
        f"total_cases={total_cases}"
    )
    print("Assertions: PASSED (finite positive, linear with scale, non-decreasing for narrower FOV and aspect).")
    print(
        f"Baseline (D vs yaw-0 AABB): violations={base_viol}/{total_cases} "
        f"unique_species={len(base_viol_species)}"
    )
    print(fmt_case("Baseline", worst_base))
    print(
        f"Dev2 (max(D, req_diag) vs yaw-0 AABB): violations={prop_viol_yaw0}/{total_cases} "
        f"unique_species={len(prop_viol_yaw0_species)}"
    )
    print(
        f"Dev2 (max(D, req_diag) vs diagonal bound): violations={prop_viol_diag}/{total_cases} "
        f"unique_species={len(prop_viol_diag_species)}"
    )
    print(f"Projected corners={total_cases * 96}, max normalized extent={corner_peak:.6f}, limit=0.80")
    return int(prop_viol_yaw0 != 0 or prop_viol_diag != 0)


if __name__ == "__main__":
    raise SystemExit(main())
