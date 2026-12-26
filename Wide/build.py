from __future__ import annotations

import argparse
import io
import json
import math
import subprocess
from collections import deque
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from PIL import Image, ImageChops, ImageDraw

SIZE = 128
HALF = SIZE / 2.0
ROOT = Path(__file__).resolve().parent
ASSETS = "assets/cobblemon"
PARTICLES = ASSETS + "/bedrock/particles"
TEXTURES = ASSETS + "/textures/particle/mega_eclipse"
ROOT_PARTICLE = PARTICLES + "/mega_evolution.particle.json"
EFFECT_DATA = "data/mega_showdown/mega_showdown/effect/mega_evolution.json"
MEGA_ICON_PATH = ASSETS + "/textures/particle/mega_icon.png"
MEGA_SILHOUETTE_PATH = ASSETS + "/textures/particle/mega_icon_silhouette.png"
PACK_NAME = "Mega Eclipse Wide Radiance.zip"

LEGACY_SCALE = "math.clamp(q.entity_size / 1.5, 0.75, 1.8)"
SCALE = "math.max(1, q.entity_size)"
NAMESPACE = "cobblemon:mega_eclipse_"

# Dark-violet / magenta & champagne-gold unlit cel palette
DEEP_INK = "#130624"
DARK_VIOLET = "#310E5E"
ROYAL_MAGENTA = "#8F1FA6"
BRIGHT_MAGENTA = "#E44AD4"
CHAMPAGNE_DEEP = "#C89B54"
CHAMPAGNE_GOLD = "#F2D694"
CHAMPAGNE_LIGHT = "#FFF3D2"
IMPACT_INK = "#060608"
IMPACT_WHITE = "#FFFFFF"

PALETTE = (
    DEEP_INK,
    DARK_VIOLET,
    ROYAL_MAGENTA,
    BRIGHT_MAGENTA,
    CHAMPAGNE_DEEP,
    CHAMPAGNE_GOLD,
    CHAMPAGNE_LIGHT,
)

# Previous Deluxe 6-layer specs (kept for Before vs Wide comparison and inner gather preservation)
LEGACY_LAYERS = [
    ("seal", 0.20, 2.80, 0.06, 1.78, 1.78, "emitter_xz_plane", 20),
    ("gather", 4.15, 2.09, 1.08, 1.82, 1.82, "rotate_xyz", 24),
    ("halo", 5.20, 1.04, 0.10, 2.04, 2.04, "emitter_xz_plane", 16),
    ("impact", 6.25, 0.10, 1.08, 2.02, 1.86, "rotate_xyz", 2),
    ("shock", 6.35, 0.80, 0.09, 2.56, 2.56, "emitter_xz_plane", 16),
    ("wisps", 6.45, 0.95, 1.22, 2.16, 2.04, "rotate_xyz", 16),
]

# 6 primary unlit cutout flipbook layers (3 low ground emitter_xz_plane + 3 billboard rotate_xyz):
# Enlarged exterior scale (uncapped math.max(1, q.entity_size)) except preserved close inner gather.
# (name, start, duration, center_y, half_x, half_y, facing_mode, frames)
LAYERS = [
    ("seal", 0.20, 2.80, 0.06, 2.70, 2.70, "emitter_xz_plane", 20),
    ("gather", 4.15, 2.09, 1.08, 1.82, 1.82, "rotate_xyz", 24),
    ("halo", 5.20, 1.04, 0.08, 2.85, 2.85, "emitter_xz_plane", 16),
    ("impact", 6.25, 0.10, 1.0, 2.85, 2.85, "rotate_xyz", 2),
    ("shock", 6.35, 0.80, 0.07, 3.20, 3.20, "emitter_xz_plane", 16),
    ("wisps", 6.45, 0.95, 1.0, 2.65, 2.65, "rotate_xyz", 16),
]

# 2 NEW independently named outer billboard emitters reusing the existing 'gather' flipbook PNG
# (no duplicate PNGs), centered at [0, 1, 0] with uncapped math.max(1, q.entity_size) scale.
# (name, start, duration, center_y, half_x, half_y, facing_mode, frames, texture_name)
OUTER_EMITTERS = [
    ("gather_outer1", 1.05, 3.05, 1.0, 2.65, 2.65, "rotate_xyz", 24, "gather"),
    ("gather_outer2", 4.05, 2.19, 1.0, 2.65, 2.65, "rotate_xyz", 24, "gather"),
]

ALL_EMITTERS = [(*layer, layer[0]) for layer in LAYERS] + OUTER_EMITTERS

# Explicit local offsets ONLY for stock dense explosion events around 6.00-6.20
# to keep 6.25-6.35 monochrome impact (apply_after=6.30) crisp and create split local recovery.
STOCK_LOCAL_OFFSETS: dict[str, tuple[float, float, str]] = {
    "event_bursttrail": (6.00, 6.35, "release burst spiral right out of 6.30-6.35 white snap"),
    "event_burst2": (6.00, 6.35, "clear 1000 white spheres from 6.25-6.30 ink frame; burst at 6.35"),
    "event_scythe1": (6.20, 6.45, "split local recovery wave 1: kinetic scythe slash + shock"),
    "event_scythe2": (6.20, 6.45, "split local recovery wave 1: kinetic scythe slash + shock"),
    "event_scythe3": (6.20, 6.45, "split local recovery wave 1: kinetic scythe slash + shock"),
    "event_dust": (6.20, 6.45, "split local recovery wave 1: ground dust kickout"),
    "event_sparkleburst": (6.20, 6.55, "split local recovery wave 2: radiant post-swap bloom"),
    "event_disc": (6.20, 6.55, "split local recovery wave 2: golden aura disc tier 0"),
    "event_disc1": (6.20, 6.55, "split local recovery wave 2: golden aura disc tier 1"),
    "event_disc2": (6.20, 6.55, "split local recovery wave 2: golden aura disc tier 2"),
    "event_disc3": (6.20, 6.55, "split local recovery wave 2: golden aura disc tier 3"),
    "event_disc4": (6.20, 6.55, "split local recovery wave 2: golden aura disc tier 4"),
    "event_endtrail": (6.20, 6.55, "split local recovery wave 2: rainbow ascending endtrail"),
}


def _hex_rgba(color: str, alpha: int = 255) -> tuple[int, int, int, int]:
    c = color.lstrip("#")
    if len(c) == 8:
        return (int(c[2:4], 16), int(c[4:6], 16), int(c[6:8], 16), int(c[0:2], 16))
    return (int(c[0:2], 16), int(c[2:4], 16), int(c[4:6], 16), alpha)


def _clamp(v: float, lo: float, hi: float) -> float:
    return lo if v < lo else (hi if v > hi else v)


def _polar(r: float, deg: float, cx: float = HALF, cy: float = HALF) -> tuple[float, float]:
    rad = math.radians(deg)
    return (cx + r * math.cos(rad), cy + r * math.sin(rad))


def build_maps() -> tuple[Image.Image, Image.Image, list[list[float]]]:
    """Build crisp angular/crystalline shard dissolve map, flow distort map, and sector grid."""
    dissolve = Image.new("L", (SIZE, SIZE))
    distort = Image.new("RGB", (SIZE, SIZE))
    sector_angle = [[0.0] * SIZE for _ in range(SIZE)]
    dpix = dissolve.load()
    fpix = distort.load()
    for y in range(SIZE):
        dy = y - HALF
        for x in range(SIZE):
            dx = x - HALF
            u = x * math.tau / SIZE
            v = y * math.tau / SIZE
            rad = math.hypot(dx, dy) / HALF
            ang_rad = math.atan2(dy, dx)
            ang = math.degrees(ang_rad) % 360.0
            sector_angle[y][x] = ang

            # Non-orthogonal faceted crystal shard planes + radial fracture streaks (zero grid plaid / zero goo)
            p1 = abs(((dx * 0.095 + dy * 0.031) % 2.0) - 1.0)
            p2 = abs(((dx * -0.044 + dy * 0.118) % 2.0) - 1.0)
            p3 = abs(((dx * 0.068 - dy * 0.079 + rad * 1.4) % 2.0) - 1.0)
            radial_cut = abs((((ang / 360.0) * 11.0 + rad * 1.15) % 2.0) - 1.0)
            raw = 0.30 * p1 + 0.28 * p2 + 0.24 * p3 + 0.18 * radial_cut
            # Slight faceted quantization so erosion carves crisp polygonal chips
            faceted = math.floor(raw * 12.0) / 12.0 * 0.45 + raw * 0.55
            dpix[x, y] = int(_clamp(255.0 * faceted, 0, 255))

            fx = int(_clamp(128 + 96 * math.sin(2 * v + 0.7 * math.cos(u)), 0, 255))
            fy = int(_clamp(128 + 96 * math.cos(2 * u - 0.7 * math.sin(v)), 0, 255))
            fz = int(_clamp(128 + 64 * math.sin(u + v), 0, 255))
            fpix[x, y] = (fx, fy, fz)
    return dissolve, distort, sector_angle


DISSOLVE, DISTORT, SECTOR_ANGLES = build_maps()


def faceted_arc(
    draw: ImageDraw.ImageDraw,
    radius: float,
    start_deg: float,
    span_deg: float,
    thickness: float,
    colors: tuple[str, str, str],
    *,
    flare: float = 0.0,
    facet_deg: float = 11.0,
    skew: float = 0.42,
    notch_u: float | None = None,
    crosshatch: str | None = None,
    hatch_range: tuple[float, float] = (0.22, 0.58),
    hatch_step: int = 5,
    inner_rim: str | None = None,
    cx: float = HALF,
    cy: float = HALF,
) -> None:
    """Draw a broad angular faceted arc with shadow core, mid bevel, razor lip, and optional hatch block."""
    if span_deg <= 2.5 or thickness <= 0.8:
        return
    steps = max(4, math.ceil(span_deg / facet_deg))
    outer, mid, lip_in, inner, inner_edge = [], [], [], [], []
    hatch_outer, hatch_inner = [], []
    body_col, mid_col, lip_col = colors
    h_lo, h_hi = hatch_range

    for i in range(steps + 1):
        u = i / steps
        if u <= skew:
            env = (u / max(skew, 1e-4)) ** 0.48
        else:
            env = ((1.0 - u) / max(1.0 - skew, 1e-4)) ** 0.66
        if notch_u is not None and abs(u - notch_u) < 0.08:
            env *= 0.62
        w = thickness * max(0.08, env)
        facet_bump = ((i % 2) * 2 - 1) * min(1.3, thickness * 0.08)
        r = radius + flare * (u - 0.5) + facet_bump
        rad = math.radians(start_deg + span_deg * u)
        ca, sa = math.cos(rad), math.sin(rad)
        p_out = (cx + (r + w * 0.46) * ca, cy + (r + w * 0.46) * sa)
        p_lip = (cx + (r + w * 0.28) * ca, cy + (r + w * 0.28) * sa)
        p_mid = (cx + (r + w * 0.02) * ca, cy + (r + w * 0.02) * sa)
        p_in = (cx + (r - w * 0.54) * ca, cy + (r - w * 0.54) * sa)
        p_in_rim = (cx + (r - w * 0.40) * ca, cy + (r - w * 0.40) * sa)
        outer.append(p_out)
        lip_in.append(p_lip)
        mid.append(p_mid)
        inner.append(p_in)
        inner_edge.append(p_in_rim)
        if h_lo <= u <= h_hi:
            hatch_outer.append(p_mid)
            hatch_inner.append(p_in)

    draw.polygon(outer + inner[::-1], fill=body_col)

    # Optional crisp localized graphic crosshatch section inside the broad shadow body
    if crosshatch is not None and thickness >= 5.0 and len(hatch_outer) >= 2:
        arc_mask = Image.new("L", (SIZE, SIZE), 0)
        ImageDraw.Draw(arc_mask).polygon(hatch_outer + hatch_inner[::-1], fill=255)
        if crosshatch == "CUTOUT":
            base_im = draw._image
            cut_mask = Image.new("L", (SIZE, SIZE), 0)
            cdraw = ImageDraw.Draw(cut_mask)
            for k in range(-SIZE, SIZE * 2, hatch_step):
                cdraw.line([(k, 0), (k - SIZE, SIZE)], fill=255, width=1)
            cut_mask = ImageChops.multiply(cut_mask, arc_mask)
            inv_cut = cut_mask.point(lambda v: 0 if v > 128 else 255)
            base_im.putalpha(ImageChops.multiply(base_im.getchannel("A"), inv_cut))
        else:
            hatch_layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
            hdraw = ImageDraw.Draw(hatch_layer)
            hcol = _hex_rgba(crosshatch)
            for k in range(-SIZE, SIZE * 2, hatch_step):
                hdraw.line([(k, 0), (k - SIZE, SIZE)], fill=hcol, width=1)
            hatch_layer.putalpha(ImageChops.multiply(hatch_layer.getchannel("A"), arc_mask))
            draw._image.alpha_composite(hatch_layer)

    # Mid bevel, razor leading lip, and optional crisp inner rim stroke
    draw.polygon(outer + mid[::-1], fill=mid_col)
    draw.polygon(outer + lip_in[::-1], fill=lip_col)
    if inner_rim is not None:
        draw.polygon(inner_edge + inner[::-1], fill=inner_rim)


def faceted_diamond(
    draw: ImageDraw.ImageDraw,
    r: float,
    angle_deg: float,
    length: float,
    width: float,
    fill: str,
    edge: str | None = None,
    cx: float = HALF,
    cy: float = HALF,
) -> None:
    """Draw a sharp asymmetric faceted kite/diamond accent pointing radially."""
    rad = math.radians(angle_deg)
    ca, sa = math.cos(rad), math.sin(rad)
    px, py = -sa, ca
    p_in = (cx + (r - length * 0.38) * ca, cy + (r - length * 0.38) * sa)
    p_out = (cx + (r + length * 0.62) * ca, cy + (r + length * 0.62) * sa)
    p_l = (cx + r * ca + width * px, cy + r * sa + width * py)
    p_r = (cx + r * ca - width * px, cy + r * sa - width * py)
    draw.polygon([p_in, p_l, p_out, p_r], fill=fill)
    if edge is not None:
        draw.polygon([p_l, p_out, (cx + (r + length * 0.10) * ca, cy + (r + length * 0.10) * sa)], fill=edge)


def faceted_chevron(
    draw: ImageDraw.ImageDraw,
    r: float,
    angle_deg: float,
    span_deg: float,
    depth: float,
    fill: str,
    lip: str,
) -> None:
    """Draw an angular compass chevron bracket along a ring."""
    a0 = angle_deg - span_deg * 0.5
    a1 = angle_deg
    a2 = angle_deg + span_deg * 0.5
    pts = [
        _polar(r - depth * 0.35, a0),
        _polar(r + depth * 0.65, a1),
        _polar(r - depth * 0.35, a2),
        _polar(r - depth * 0.80, a2 - 1.5),
        _polar(r + depth * 0.12, a1),
        _polar(r - depth * 0.80, a0 + 1.5),
    ]
    draw.polygon(pts, fill=fill)
    lip_pts = [
        _polar(r - depth * 0.35, a0),
        _polar(r + depth * 0.65, a1),
        _polar(r - depth * 0.35, a2),
        _polar(r + depth * 0.35, a1),
    ]
    draw.polygon(lip_pts, fill=lip)


def apply_sector_erosion(
    image: Image.Image,
    strength: float,
    *,
    num_sectors: int = 8,
    phase_deg: float = 0.0,
    shift_x: int = 0,
    shift_y: int = 0,
    sector_biases: tuple[float, ...] = (0.0, 0.24, -0.14, 0.31, -0.06, 0.28, -0.18, 0.16),
) -> None:
    """Apply hard-cutout per-sector erosion so each angular wedge fractures independently."""
    if strength <= 0.0:
        # Still guarantee strict binary cutout alpha (0 or 255)
        image.putalpha(image.getchannel("A").point(lambda a: 255 if a >= 128 else 0))
        return
    erode_map = ImageChops.offset(DISSOLVE, shift_x, shift_y)
    epix = erode_map.load()
    alpha = image.getchannel("A")
    apix = alpha.load()
    out_a = Image.new("L", (SIZE, SIZE), 0)
    opix = out_a.load()
    sec_w = 360.0 / num_sectors
    n_bias = len(sector_biases)
    for y in range(SIZE):
        ang_row = SECTOR_ANGLES[y]
        for x in range(SIZE):
            if apix[x, y] < 128:
                continue
            sec_idx = int(((ang_row[x] + phase_deg) % 360.0) / sec_w) % n_bias
            # Sector-specific cutout threshold gives crisp asymmetric breakup
            local_thresh = 255.0 * _clamp(strength + sector_biases[sec_idx] * strength, 0.0, 1.02)
            if epix[x, y] > local_thresh:
                opix[x, y] = 255
    image.putalpha(out_a)


def enforce_hollow_center(image: Image.Image, min_radius: float) -> None:
    """Guarantee an open center hole so the Pokemon silhouette is never covered."""
    alpha = image.getchannel("A")
    apix = alpha.load()
    r2 = min_radius * min_radius
    for y in range(SIZE):
        dy = y - HALF
        for x in range(SIZE):
            dx = x - HALF
            if dx * dx + dy * dy <= r2:
                apix[x, y] = 0
    image.putalpha(alpha.point(lambda a: 255 if a >= 128 else 0))


def tile(name: str, frame: int, count: int, *, legacy: bool = False) -> Image.Image:
    image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    t = frame / max(1, count - 1)

    if name == "impact":
        # 2-frame high-tension anime monochrome snap synced to 0.05s ticks:
        # Frame 0 (6.25-6.30s): INK BLACK primary + crisp white razor rim & localized crosshatch
        # Frame 1 (6.30-6.35s, exact apply_after=6.30): INVERSE WHITE primary + crisp black ink fractures
        primary, accent = (IMPACT_INK, IMPACT_WHITE) if frame == 0 else (IMPACT_WHITE, IMPACT_INK)
        expand = 4.5 * frame
        rot = -8.0 * frame

        # Bold sweeping asymmetrical faceted impact crescents wrapping the hollow core
        arcs = (
            (45.5 + expand, 100 + rot, 84, 17.5, 0.36, 7.0, True),
            (46.0 + expand, 280 + rot, 82, 18.0, 0.40, 7.5, True),
            (41.5 + expand, 12 + rot, 54, 9.8, 0.50, 4.0, False),
            (42.0 + expand, 194 + rot, 56, 10.2, 0.46, 4.5, False),
            (53.5 + expand, 66 + rot, 34, 6.2, 0.36, 3.0, False),
            (53.5 + expand, 246 + rot, 36, 6.4, 0.36, 3.0, False),
        )
        for rad, start, span, thick, skew, flare, hatched in arcs:
            faceted_arc(
                draw,
                rad,
                start,
                span,
                thick,
                (primary, primary, accent),
                flare=flare,
                facet_deg=8.5,
                skew=skew,
                notch_u=0.64 if hatched else None,
                crosshatch=accent if hatched else None,
                hatch_range=(0.24, 0.56),
                hatch_step=5,
                inner_rim=accent if hatched else None,
            )

        # High-tension asymmetrical radial shock-needles bursting off the primary diagonal
        spikes = (
            (132, 27, 63, 6.4),
            (146, 31, 63, 3.4),
            (116, 33, 60, 3.0),
            (162, 35, 59, 2.4),
            (312, 27, 63, 6.6),
            (326, 31, 63, 3.6),
            (296, 33, 60, 3.0),
            (342, 35, 59, 2.4),
            (38, 35, 59, 3.1),
            (72, 39, 57, 2.3),
            (218, 35, 59, 3.2),
            (252, 39, 57, 2.3),
        )
        for ang, inner_r, outer_r, w in spikes:
            theta = math.radians(ang + 4.5 * frame)
            c, s = math.cos(theta), math.sin(theta)

            def pt(r_val: float, off: float) -> tuple[float, float]:
                return (HALF + r_val * c - off * s, HALF + r_val * s + off * c)

            r0 = inner_r + 3.2 * frame
            r1 = min(63.2, outer_r + 0.5 * frame)
            draw.polygon(
                [pt(r0, 0), pt(r0 + 11, w), pt(r1, 0), pt(r0 + 13, -w * 0.85)],
                fill=primary,
            )
            # Crisp thin razor contrast edge so black pops at night & white pops in daylight
            draw.polygon(
                [pt(r0 + 4, 0), pt(r0 + 11, w * 0.28), pt(r1 - 1.0, 0)],
                fill=accent,
            )

        # Sharp faceted tension diamonds anchoring the impact corners
        for ang in (139 + rot, 319 + rot, 44 + rot, 224 + rot):
            faceted_diamond(draw, 54.5 + 2.5 * frame, ang, 11.5, 3.0, primary, accent)

        enforce_hollow_center(image, 26.5 if frame == 0 else 28.5)
        return image

    if name == "seal":
        # Act 1 luxury ground ritual seal: broad dark-violet/magenta ring + champagne-gold crown
        reveal = _clamp(t / 0.16, 0.0, 1.0)
        rot_outer = -44.0 * t
        rot_inner = 58.0 * t
        if legacy:
            radius_outer = 47.0 + 4.0 * math.sin(math.pi * t)
            radius_inner = 34.5 + 2.5 * t
        else:
            radius_outer = 48.5 + 3.5 * math.sin(math.pi * t)
            radius_inner = 37.5 + 2.0 * t

        outer_specs = (
            (14, 92, 13.8, True, 0.38),
            (114, 62, 8.8, False, 0.45),
            (190, 96, 14.2, True, 0.36),
            (294, 60, 8.6, False, 0.48),
        )
        for idx, (ang, span, thick, hatched, skew) in enumerate(outer_specs):
            local_rev = _clamp((t - idx * 0.025) / 0.15, 0.0, 1.0)
            if local_rev <= 0.0:
                continue
            faceted_arc(
                draw,
                radius_outer,
                ang + rot_outer,
                span * local_rev,
                thick * (0.48 + 0.52 * reveal),
                (DEEP_INK, ROYAL_MAGENTA if hatched else DARK_VIOLET, CHAMPAGNE_LIGHT if hatched else CHAMPAGNE_GOLD),
                flare=4.0 if hatched else 1.8,
                facet_deg=10.0,
                skew=skew,
                notch_u=0.58 if hatched else None,
                crosshatch="CUTOUT" if hatched else None,
                hatch_range=(0.24, 0.54),
                hatch_step=5,
                inner_rim=CHAMPAGNE_DEEP if hatched else BRIGHT_MAGENTA,
            )

        inner_specs = (
            (48, 82, 7.6, (DARK_VIOLET, CHAMPAGNE_DEEP, CHAMPAGNE_LIGHT)),
            (224, 86, 7.8, (ROYAL_MAGENTA, CHAMPAGNE_DEEP, CHAMPAGNE_GOLD)),
            (148, 38, 5.2, (ROYAL_MAGENTA, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT)),
            (328, 38, 5.2, (ROYAL_MAGENTA, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT)),
        )
        for ang, span, thick, cols in inner_specs:
            faceted_arc(
                draw,
                radius_inner,
                ang + rot_inner,
                span * reveal,
                thick * (0.55 + 0.45 * reveal),
                cols,
                flare=-2.2,
                facet_deg=9.5,
                skew=0.40,
            )

        for idx, ang in enumerate((60, 150, 240, 330)):
            if reveal > 0.20:
                faceted_chevron(
                    draw,
                    radius_outer + 6.5,
                    ang + rot_outer,
                    21.0 if idx % 2 == 0 else 15.0,
                    8.5 if idx % 2 == 0 else 6.0,
                    DARK_VIOLET if idx % 2 == 0 else ROYAL_MAGENTA,
                    CHAMPAGNE_LIGHT if idx % 2 == 0 else CHAMPAGNE_GOLD,
                )
        for ang in (16, 196, 106, 286):
            faceted_diamond(draw, radius_inner - 5.5, ang + rot_inner, 10.5, 3.0, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT)

        erosion_strength = _clamp((t - 0.68) / 0.32, 0.0, 0.90)
        apply_sector_erosion(
            image,
            erosion_strength,
            num_sectors=8,
            phase_deg=-rot_outer,
            shift_x=round(22 * t),
            shift_y=-round(38 * t),
        )
        return image

    if name == "gather":
        # High-tension inward convergence around the opaque sphere (outer r~45-56/64 -> 1.86-2.32*S at 2.65x)
        accel = t * t
        rot = 18.0 + 136.0 * (0.40 * t + 0.60 * accel)
        if legacy:
            radius = 53.5 - 16.5 * (0.35 * t + 0.65 * accel)
            thick_scale = 0.62 + 0.62 * t
            blades = (
                (106, 82, 14.2, True, (DEEP_INK, ROYAL_MAGENTA, CHAMPAGNE_LIGHT), 0.34, 5.0),
                (288, 78, 13.6, True, (DEEP_INK, DARK_VIOLET, CHAMPAGNE_GOLD), 0.38, 5.2),
                (18, 56, 8.8, False, (DARK_VIOLET, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT), 0.48, -4.0),
                (200, 60, 9.2, False, (ROYAL_MAGENTA, BRIGHT_MAGENTA, CHAMPAGNE_GOLD), 0.44, -4.0),
                (64, 38, 6.2, False, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), 0.40, -5.5),
                (246, 38, 6.2, False, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), 0.40, -5.5),
            )
        else:
            radius = 55.5 - 9.0 * (0.35 * t + 0.65 * accel)
            thick_scale = 0.66 + 0.36 * t
            blades = (
                (106, 84, 13.8, True, (DEEP_INK, ROYAL_MAGENTA, CHAMPAGNE_LIGHT), 0.34, 3.2),
                (288, 80, 13.4, True, (DEEP_INK, DARK_VIOLET, CHAMPAGNE_GOLD), 0.38, 3.4),
                (18, 58, 8.8, False, (DARK_VIOLET, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT), 0.48, -2.8),
                (200, 62, 9.2, False, (ROYAL_MAGENTA, BRIGHT_MAGENTA, CHAMPAGNE_GOLD), 0.44, -2.8),
                (64, 42, 6.4, False, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), 0.40, -3.2),
                (246, 42, 6.4, False, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), 0.40, -3.2),
            )
        for idx, (ang, span, thick, hatched, cols, skew, flare) in enumerate(blades):
            flow = DISTORT.getpixel(((17 * idx + round(44 * t)) % SIZE, (31 * idx + round(52 * t)) % SIZE))
            r_off = (flow[0] - 128) / (52.0 if legacy else 68.0)
            a_off = (flow[1] - 128) / 34.0
            if legacy:
                r_band = radius + (4.2 if idx >= 4 else 0.0) + r_off
            else:
                r_band = min(57.2, radius + (2.2 if idx >= 4 else 0.0) + r_off)
            faceted_arc(
                draw,
                r_band,
                ang + rot + a_off,
                span * (0.72 + 0.38 * t),
                thick * thick_scale,
                cols,
                flare=flare * (1.0 + 0.5 * t if legacy else 1.0 + 0.25 * t),
                facet_deg=9.5,
                skew=skew,
                notch_u=0.60 if hatched else None,
                crosshatch=CHAMPAGNE_GOLD if (hatched and t > 0.68) else ("CUTOUT" if hatched else None),
                hatch_range=(0.24, 0.54),
                hatch_step=5,
                inner_rim=BRIGHT_MAGENTA if hatched else None,
            )

        if t > 0.38:
            pinch = (t - 0.38) / 0.62
            for ang in (135, 315, 45, 225, 152, 332):
                r_dart = (58.0 - 20.5 * pinch) if legacy else (57.5 - 10.5 * pinch)
                faceted_diamond(
                    draw,
                    r_dart,
                    ang + rot * 0.35,
                    9.5 + 6.5 * pinch,
                    2.5 + 1.3 * pinch,
                    CHAMPAGNE_GOLD if ang in (135, 315) else BRIGHT_MAGENTA,
                    CHAMPAGNE_LIGHT,
                )

        if t < 0.14:
            apply_sector_erosion(image, (0.14 - t) * (3.6 if legacy else 3.0), num_sectors=6, phase_deg=rot)
        elif not legacy and t > 0.86:
            # Asymmetric per-sector fracture tail (no abrupt whole-group fade during 4.05-4.10 handoff)
            apply_sector_erosion(
                image,
                (t - 0.86) * 2.8,
                num_sectors=8,
                phase_deg=-rot * 0.6,
                shift_x=round(18 * t),
                shift_y=-round(24 * t),
            )
        else:
            apply_sector_erosion(image, 0.0)
        enforce_hollow_center(image, 26.0 if legacy else 36.0)
        return image

    if name == "halo":
        # Act 2 ground crown tightening alongside stock sphere3 & outward_godray (5.20-6.24s)
        accel = t * t
        if legacy:
            r_outer = 56.5 - 19.0 * accel
            r_inner = 41.0 - 11.0 * accel
        else:
            r_outer = 56.0 - 13.0 * accel
            r_inner = 44.0 - 7.0 * accel
        rot = -65.0 * (0.4 * t + 0.6 * accel)

        for i in range(4):
            base_ang = 24 + 90 * i + rot
            dominant = i % 2 == 0
            faceted_arc(
                draw,
                r_outer,
                base_ang,
                64.0 if dominant else 46.0,
                12.6 if dominant else 8.4,
                (DEEP_INK, CHAMPAGNE_DEEP, CHAMPAGNE_LIGHT) if dominant else (DARK_VIOLET, ROYAL_MAGENTA, CHAMPAGNE_GOLD),
                flare=5.0 if dominant else -2.5,
                facet_deg=9.0,
                skew=0.35,
                crosshatch="CUTOUT" if dominant else None,
                hatch_range=(0.24, 0.55),
                hatch_step=5,
                inner_rim=CHAMPAGNE_GOLD if dominant else BRIGHT_MAGENTA,
            )
            faceted_chevron(
                draw,
                r_inner,
                base_ang + 44.0,
                25.0 if dominant else 18.0,
                8.8 if dominant else 6.4,
                ROYAL_MAGENTA if dominant else DARK_VIOLET,
                CHAMPAGNE_LIGHT,
            )
        for i in range(6):
            ang = 12 + i * 60 - rot * 0.7
            faceted_diamond(draw, r_inner - 3.5, ang, 11.0, 2.8, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT)

        apply_sector_erosion(image, (0.14 - t) * 2.8 if t < 0.14 else 0.0, num_sectors=8, phase_deg=rot)
        return image

    if name == "shock":
        # Grand expanding faceted ground-ring right out of 6.35s!
        ease_out = 1.0 - (1.0 - t) ** 2.2
        if legacy:
            r_main = 22.0 + 35.0 * ease_out
            r_inner = 15.0 + 26.5 * ease_out
        else:
            r_main = 26.0 + 31.0 * ease_out
            r_inner = 18.0 + 25.0 * ease_out
        rot = 36.0 * ease_out
        thick = 16.2 * (1.0 - 0.44 * t)
        span_mult = 1.0 - 0.34 * t

        ring_specs = (
            (104, 98, 1.15, True, (DEEP_INK, ROYAL_MAGENTA, CHAMPAGNE_LIGHT)),
            (284, 96, 1.15, True, (DEEP_INK, DARK_VIOLET, CHAMPAGNE_GOLD)),
            (14, 74, 0.88, False, (DARK_VIOLET, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT)),
            (194, 76, 0.88, False, (ROYAL_MAGENTA, BRIGHT_MAGENTA, CHAMPAGNE_GOLD)),
        )
        for idx, (ang, span, weight, hatched, cols) in enumerate(ring_specs):
            flow = DISTORT.getpixel(((23 * idx + round(58 * t)) % SIZE, (19 * idx + round(47 * t)) % SIZE))
            r_j = (flow[0] - 128) / 48.0
            faceted_arc(
                draw,
                r_main + r_j,
                ang + rot,
                span * span_mult,
                thick * weight,
                cols,
                flare=5.8 * (1.0 - 0.35 * t),
                facet_deg=9.5,
                skew=0.38,
                notch_u=0.56 if hatched else None,
                crosshatch="CUTOUT" if (hatched and t < 0.62) else None,
                hatch_range=(0.24, 0.54),
                hatch_step=5,
                inner_rim=CHAMPAGNE_GOLD if hatched else BRIGHT_MAGENTA,
            )

        if t < 0.82:
            for ang in (46, 166, 286):
                faceted_arc(
                    draw,
                    r_inner,
                    ang - rot * 0.8,
                    54.0 * (1.0 - 0.48 * t),
                    6.8 * (1.0 - 0.45 * t),
                    (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT),
                    flare=2.5,
                    facet_deg=10.5,
                    skew=0.45,
                )

        for i in range(6):
            ang = 128 + i * 60 + rot * 1.15
            r_shard = min(61.5, r_main + 6.0 + 4.5 * t)
            faceted_diamond(
                draw,
                r_shard,
                ang,
                (12.5 if i % 2 == 0 else 9.0) * (1.0 - 0.34 * t),
                (3.6 if i % 2 == 0 else 2.6) * (1.0 - 0.30 * t),
                CHAMPAGNE_GOLD if i % 2 == 0 else BRIGHT_MAGENTA,
                CHAMPAGNE_LIGHT,
            )

        # Per-sector cutout erosion ramps after bold initial ring surge
        erosion = _clamp((t - 0.32) / 0.66, 0.0, 0.92)
        apply_sector_erosion(
            image,
            erosion * erosion * 0.88 + 0.14 * erosion,
            num_sectors=8,
            phase_deg=rot + 18.0,
            shift_x=round(18 * t),
            shift_y=-round(54 * t),
            sector_biases=(0.02, 0.32, -0.16, 0.26, -0.10, 0.34, -0.20, 0.14),
        )
        return image

    # name == "wisps": Separate airborne faceted wisps (split local recovery, 6.45-7.40s)
    ease = 1.0 - (1.0 - t) ** 1.85
    drift_y = (-9.5 if legacy else -5.5) * ease

    if legacy:
        wisp_specs = (
            (122, 34, 54, 42, 11.4, 0.00, 0.98, (DEEP_INK, ROYAL_MAGENTA, CHAMPAGNE_LIGHT), True),
            (306, 35, 55, 40, 11.0, 0.02, 0.95, (DEEP_INK, DARK_VIOLET, CHAMPAGNE_GOLD), True),
            (26, 33, 52, 32, 8.2, 0.04, 0.90, (ROYAL_MAGENTA, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT), False),
            (210, 34, 53, 34, 8.4, 0.03, 0.92, (DARK_VIOLET, BRIGHT_MAGENTA, CHAMPAGNE_GOLD), False),
            (74, 37, 57, 26, 6.6, 0.08, 0.84, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), False),
            (254, 37, 56, 28, 6.8, 0.06, 0.86, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), False),
            (164, 38, 56, 24, 6.2, 0.10, 0.78, (DEEP_INK, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT), False),
            (348, 38, 57, 25, 6.2, 0.11, 0.80, (DARK_VIOLET, CHAMPAGNE_DEEP, CHAMPAGNE_GOLD), False),
        )
    else:
        wisp_specs = (
            (122, 41, 56, 42, 11.4, 0.00, 0.98, (DEEP_INK, ROYAL_MAGENTA, CHAMPAGNE_LIGHT), True),
            (306, 42, 56, 40, 11.0, 0.02, 0.95, (DEEP_INK, DARK_VIOLET, CHAMPAGNE_GOLD), True),
            (26, 40, 54, 32, 8.2, 0.04, 0.90, (ROYAL_MAGENTA, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT), False),
            (210, 41, 55, 34, 8.4, 0.03, 0.92, (DARK_VIOLET, BRIGHT_MAGENTA, CHAMPAGNE_GOLD), False),
            (74, 43, 57, 26, 6.6, 0.08, 0.84, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), False),
            (254, 43, 57, 28, 6.8, 0.06, 0.86, (CHAMPAGNE_DEEP, CHAMPAGNE_GOLD, CHAMPAGNE_LIGHT), False),
            (164, 44, 57, 24, 6.2, 0.10, 0.78, (DEEP_INK, BRIGHT_MAGENTA, CHAMPAGNE_LIGHT), False),
            (348, 44, 57, 25, 6.2, 0.11, 0.80, (DARK_VIOLET, CHAMPAGNE_DEEP, CHAMPAGNE_GOLD), False),
        )
    for idx, (ang, r0, r1, span, thick, delay, end, cols, hatched) in enumerate(wisp_specs):
        if t < delay or t > end:
            continue
        u = (t - delay) / max(1e-4, end - delay)
        ue = 1.0 - (1.0 - u) ** 1.65
        r = r0 + (r1 - r0) * ue
        spin_dir = 1.0 if idx % 2 == 0 else -0.85
        cur_ang = ang + spin_dir * (24.0 * ue + 5.0 * idx)
        cur_span = span * (1.0 - 0.45 * u)
        cur_thick = thick * (1.0 - 0.38 * u)
        cy_local = _clamp(HALF + drift_y * (0.45 + 0.55 * (idx % 3) / 2.0), 36.0, 92.0)
        faceted_arc(
            draw,
            r,
            cur_ang,
            cur_span,
            cur_thick,
            cols,
            flare=4.0 * spin_dir,
            facet_deg=8.5,
            skew=0.35,
            crosshatch="CUTOUT" if (hatched and u < 0.58) else None,
            hatch_range=(0.24, 0.56),
            hatch_step=5,
            inner_rim=CHAMPAGNE_GOLD if hatched else None,
            cx=HALF,
            cy=cy_local,
        )
        if u > 0.10:
            spark_ang = cur_ang - spin_dir * (10.0 + 12.0 * u)
            faceted_diamond(
                draw,
                min(59.0, r + 4.0 * u),
                spark_ang,
                8.8 * (1.0 - 0.38 * u),
                2.8 * (1.0 - 0.34 * u),
                CHAMPAGNE_GOLD if idx % 2 == 0 else BRIGHT_MAGENTA,
                CHAMPAGNE_LIGHT,
                cx=HALF,
                cy=cy_local,
            )

    erosion = _clamp((t - 0.36) / 0.60, 0.0, 0.90)
    apply_sector_erosion(
        image,
        erosion * 0.90,
        num_sectors=8,
        phase_deg=-35.0 * t,
        shift_x=-round(26 * t),
        shift_y=-round(44 * t),
        sector_biases=(-0.14, 0.28, -0.05, 0.34, -0.18, 0.22, 0.08, 0.30),
    )
    enforce_hollow_center(image, 26.0 if legacy else 34.0)
    return image


def pack_tiles(tiles: list[Image.Image]) -> Image.Image:
    atlas = Image.new("RGBA", (SIZE * len(tiles), SIZE), (0, 0, 0, 0))
    for index, frame in enumerate(tiles):
        atlas.paste(frame, (index * SIZE, 0))
    return atlas


def particle_json(emitter: tuple) -> dict:
    if len(emitter) == 9:
        name, _, duration, y, half_x, half_y, mode, frames, tex_name = emitter
    else:
        name, _, duration, y, half_x, half_y, mode, frames = emitter
        tex_name = name
    fps = 20 if name == "impact" else round(frames / duration, 4)
    is_inner_gather = name == "gather"
    scale_expr = LEGACY_SCALE if is_inner_gather else SCALE
    if is_inner_gather:
        offset_vec: list = [0, f"{y} * {LEGACY_SCALE}", 0]
    elif abs(y - 1.0) < 1e-9:
        offset_vec = [0, 1, 0]
    else:
        offset_vec = [0, y, 0]
    return {
        "format_version": "1.10.0",
        "particle_effect": {
            "description": {
                "identifier": NAMESPACE + name,
                "basic_render_parameters": {
                    "material": "particles_alpha",
                    "texture": "textures/particles/mega_eclipse/" + tex_name,
                },
            },
            "components": {
                "minecraft:emitter_local_space": {"position": True, "rotation": False},
                "minecraft:emitter_rate_instant": {"num_particles": 1},
                "minecraft:emitter_lifetime_once": {"active_time": duration},
                "minecraft:emitter_shape_point": {"offset": offset_vec},
                "minecraft:particle_lifetime_expression": {"max_lifetime": duration},
                "minecraft:particle_initial_speed": 0,
                "minecraft:particle_motion_dynamic": {},
                "minecraft:particle_appearance_billboard": {
                    "size": [f"{half_x} * {scale_expr}", f"{half_y} * {scale_expr}"],
                    "facing_camera_mode": "emitter_transform_xz" if mode == "emitter_xz_plane" else mode,
                    "uv": {
                        "texture_width": SIZE * frames,
                        "texture_height": SIZE,
                        "flipbook": {
                            "base_UV": [0, 0],
                            "size_UV": [SIZE, SIZE],
                            "step_UV": [SIZE, 0],
                            "max_frame": frames,
                            "frames_per_second": fps,
                            "loop": False,
                        },
                    },
                },
            },
        },
    }


def _as_list(value: str | list[str]) -> list[str]:
    return [value] if isinstance(value, str) else list(value)


def build_additive_root(stock_root: dict) -> tuple[dict, list[dict]]:
    """Build true-additive root JSON from stock root, preserving all original keys & bindings."""
    root = json.loads(json.dumps(stock_root))
    effect = root["particle_effect"]
    events_dict = effect["events"]
    lifetime_events = effect["components"]["minecraft:emitter_lifetime_events"]
    orig_timeline = lifetime_events["timeline"]

    schedule: dict[float, list[str]] = {}
    timing_log: list[dict] = []

    def add_event(ts: float, ev_key: str) -> None:
        key_t = round(ts, 2)
        bucket = schedule.setdefault(key_t, [])
        if ev_key not in bucket:
            bucket.append(ev_key)

    # Preserve EVERY scheduled stock event, applying only explicit small local offsets in 6.0-6.2
    for ts_str, raw_val in orig_timeline.items():
        orig_t = round(float(ts_str), 2)
        for ev_key in _as_list(raw_val):
            if ev_key in STOCK_LOCAL_OFFSETS:
                expected_old, new_t, reason = STOCK_LOCAL_OFFSETS[ev_key]
                assert abs(orig_t - expected_old) < 1e-6, (
                    f"Stock event {ev_key} expected at {expected_old:.2f}, found at {orig_t:.2f}"
                )
                add_event(new_t, ev_key)
                timing_log.append(
                    {
                        "event": ev_key,
                        "kind": "stock_shifted",
                        "old_time": orig_t,
                        "new_time": new_t,
                        "delta": round(new_t - orig_t, 2),
                        "reason": reason,
                    }
                )
            else:
                add_event(orig_t, ev_key)
                timing_log.append(
                    {
                        "event": ev_key,
                        "kind": "stock_preserved",
                        "old_time": orig_t,
                        "new_time": orig_t,
                        "delta": 0.0,
                        "reason": "original timing preserved",
                    }
                )

    # Add the 6 primary layers + 2 new outer gather emitters without altering any stock key
    outer_names = {e[0] for e in OUTER_EMITTERS}
    for name, start, duration, _, _, _, mode, frames, tex_name in ALL_EMITTERS:
        ev_key = "event_eclipse_" + name
        assert ev_key not in events_dict, f"Unexpected collision with stock event key {ev_key}"
        if name in outer_names:
            assert round(start, 2) not in schedule, f"Outer emitter {ev_key} collides with timeline key {start:.2f}"
        events_dict[ev_key] = {
            "particle_effect": {
                "effect": NAMESPACE + name,
                "type": "emitter_bound",
            }
        }
        add_event(start, ev_key)
        role_note = f"NEW outer ring reusing {tex_name}.png" if name in outer_names else (
            "preserved close inner gather" if name == "gather" else f"enlarged unlit cutout plane ({mode})"
        )
        timing_log.append(
            {
                "event": ev_key,
                "kind": "eclipse_added",
                "old_time": None,
                "new_time": round(start, 2),
                "end_time": round(start + duration, 2),
                "mode": mode,
                "frames": frames,
                "delta": None,
                "reason": f"{role_note} ({frames}f, {duration:.2f}s)",
            }
        )

    new_timeline: dict[str, str | list[str]] = {}
    for ts in sorted(schedule):
        items = schedule[ts]
        new_timeline[f"{ts:.2f}"] = items[0] if len(items) == 1 else items
    lifetime_events["timeline"] = new_timeline
    return root, timing_log


def export_pack(jar: Path, frames: dict[str, list[Image.Image]]) -> tuple[Path, dict, list[dict]]:
    with ZipFile(jar) as source:
        stock_root = json.loads(source.read(ROOT_PARTICLE))

    deluxe_root, timing_log = build_additive_root(stock_root)
    pack_path = ROOT / PACK_NAME
    with ZipFile(pack_path, "w", ZIP_DEFLATED) as pack:
        pack.writestr(
            "pack.mcmeta",
            json.dumps(
                {
                    "pack": {
                        "pack_format": 34,
                        "description": "Mega Eclipse Wide Radiance | Twin comets & golden shockwaves",
                    }
                },
                indent=2,
            ),
        )
        pack.writestr(ROOT_PARTICLE, json.dumps(deluxe_root, indent=2))
        for emitter in ALL_EMITTERS:
            name = emitter[0]
            pack.writestr(
                PARTICLES + f"/mega_eclipse_{name}.particle.json",
                json.dumps(particle_json(emitter), indent=2),
            )
        # Export ONLY the 6 unique flipbook PNGs (outer emitters reuse gather.png with zero duplicates)
        for layer in LAYERS:
            name = layer[0]
            buf = io.BytesIO()
            pack_tiles(frames[name]).save(buf, format="PNG")
            pack.writestr(TEXTURES + f"/{name}.png", buf.getvalue())
    return pack_path, deluxe_root, timing_log


# ---------------------------------------------------------------------------
# Stage 1: Four-channel texture study + 6-plane quad wireframe
# ---------------------------------------------------------------------------

def channel_sheet(frames: dict[str, list[Image.Image]]) -> Path:
    width, height = 960, 586
    sheet = Image.new("RGB", (width, height), "#151120")
    draw = ImageDraw.Draw(sheet)
    draw.text(
        (20, 12),
        "STAGE 1  /  FOUR-CHANNEL CUTOUT STUDY (DARK-VIOLET / MAGENTA / CHAMPAGNE-GOLD) & 8-EMITTER WIREFRAME",
        fill="#FFF3D2",
    )

    # Study frame from shock (mid-eroded faceted arc showing champagne-gold, magenta, crosshatch, cutout)
    diffuse = frames["shock"][6]
    mask = diffuse.getchannel("A")
    slots = [
        ("1. Diffuse / Palette (shock f6)", diffuse),
        ("2. Mask / Binary Cutout (0|255)", mask),
        ("3. Dissolve / Crystalline Sector", DISSOLVE),
        ("4. Distort / Angular Flow Baked", DISTORT),
    ]
    for idx, (label, panel) in enumerate(slots):
        x = 24 + idx * 232
        y = 42
        draw.rectangle((x - 2, y - 2, x + SIZE + 1, y + SIZE + 1), outline="#483668", fill="#0C0914")
        if panel.mode == "RGBA":
            # Subtle checkerboard behind diffuse to clearly prove cutout transparency
            for cy in range(0, SIZE, 16):
                for cx in range(0, SIZE, 16):
                    c = "#201930" if ((cx // 16 + cy // 16) % 2 == 0) else "#161124"
                    draw.rectangle((x + cx, y + cy, x + cx + 15, y + cy + 15), fill=c)
            sheet.paste(panel, (x, y), panel)
        else:
            sheet.paste(panel.convert("RGB"), (x, y))
        draw.text((x, y + SIZE + 8), label, fill="#E5D8F5")

    draw.line((20, 206, width - 20, 206), fill="#35284D", width=1)
    draw.text(
        (20, 216),
        "QUAD WIREFRAME  /  8 EMITTERS REUSING 6 FLIPBOOKS (UNCAPPED max(1,q.entity_size) OUTER + PRESERVED INNER)",
        fill="#F2D694",
    )

    outer_names = {e[0] for e in OUTER_EMITTERS}
    for idx, (name, start, dur, y_off, hx, hy, mode, fcount, tex_name) in enumerate(ALL_EMITTERS):
        col = idx % 4
        row = idx // 4
        x = 24 + col * 232
        y = 246 + row * 154
        is_ground = mode == "emitter_xz_plane"
        if is_ground:
            corners = [(x + 8, y + 54), (x + 56, y + 18), (x + 156, y + 18), (x + 108, y + 54)]
            wire_col = CHAMPAGNE_GOLD
            plane_tag = "XZ GROUND"
        else:
            corners = [(x + 28, y + 4), (x + 136, y + 4), (x + 136, y + 70), (x + 28, y + 70)]
            if name == "impact":
                wire_col = IMPACT_WHITE
                plane_tag = "B&W IMPACT"
            elif name in outer_names:
                wire_col = CHAMPAGNE_LIGHT
                plane_tag = "NEW OUTER"
            elif name == "gather":
                wire_col = "#A78BFA"
                plane_tag = "INNER KEPT"
            else:
                wire_col = BRIGHT_MAGENTA
                plane_tag = "BILLBOARD"
        draw.polygon(corners, fill="#1E1730")
        draw.line(corners + [corners[0], corners[2]], fill=wire_col, width=2)
        scale_tag = "legacy" if name == "gather" else "max(1,sz)"
        tex_tag = f" [tex:{tex_name}]" if tex_name != name else ""
        draw.text((x + 4, y + 76), f"{idx + 1}. {name.upper()}{tex_tag}", fill="#FFFFFF")
        draw.text((x + 4, y + 92), f"{start:.2f}-{start + dur:.2f}s ({fcount}f)", fill="#D9C7EE")
        draw.text((x + 4, y + 108), f"{plane_tag}  y={y_off:.2f}", fill="#B89FD4")
        draw.text((x + 4, y + 124), f"{hx:.2f}x{hy:.2f} * {scale_tag}", fill="#9C84BA")

    draw.text(
        (20, 558),
        "6 unique flipbook PNGs reused across 8 emitters (0 duplicates); hard 0/255 cutout; 0 stock child overrides.",
        fill="#D6C9E5",
    )
    out = ROOT / "01-assets.png"
    sheet.save(out)
    return out


# ---------------------------------------------------------------------------
# Stage 2 & 3: Offline preview (explicit stock approximation + actual flipbooks)
# ---------------------------------------------------------------------------

def load_stock_icons(jar: Path) -> tuple[list[Image.Image], Image.Image]:
    """Load actual stock mega_icon.png (10x 20x20 flipbook) and mega_icon_silhouette.png."""
    with ZipFile(jar) as zf:
        icon_sheet = Image.open(io.BytesIO(zf.read(MEGA_ICON_PATH))).convert("RGBA")
        sil_img = Image.open(io.BytesIO(zf.read(MEGA_SILHOUETTE_PATH))).convert("RGBA")
    icon_frames = [icon_sheet.crop((0, i * 20, 20, (i + 1) * 20)) for i in range(10)]
    return icon_frames, sil_img


def _event_start_map(deluxe_root: dict) -> dict[str, float]:
    out: dict[str, float] = {}
    lte = deluxe_root["particle_effect"]["components"]["minecraft:emitter_lifetime_events"]
    if "creation_event" in lte:
        for ev in _as_list(lte["creation_event"]):
            out[ev] = 0.0
    for ts_str, raw in lte["timeline"].items():
        ts = float(ts_str)
        for ev in _as_list(raw):
            out[ev] = ts
    return out


def _hash01(seed: int) -> float:
    x = (seed * 1103515245 + 12345) & 0x7FFFFFFF
    return (x % 10000) / 10000.0


def _lerp_rgb(c0: tuple[int, int, int], c1: tuple[int, int, int], u: float) -> tuple[int, int, int]:
    u = _clamp(u, 0.0, 1.0)
    return (
        int(c0[0] + (c1[0] - c0[0]) * u),
        int(c0[1] + (c1[1] - c0[1]) * u),
        int(c0[2] + (c1[2] - c0[2]) * u),
    )


def _approx_stock_particles(
    time: float,
    starts: dict[str, float],
) -> tuple[list[tuple], list[tuple], list[tuple]]:
    """Deterministic lightweight approximation of stock Mega Showdown emitters.

    Returns (back_particles, front_particles, rays) where particles are
    (z, wx, wy, wx_screen_unused, radius_blocks, rgba, shape).
    """
    back: list[tuple] = []
    front: list[tuple] = []
    rays: list[tuple] = []

    def push(wx: float, wy: float, wz: float, r_blk: float, rgba: tuple[int, int, int, int], shape: str = "orb") -> None:
        item = (wz, wx, wy, r_blk, rgba, shape)
        if wz < 0.0:
            back.append(item)
        else:
            front.append(item)

    # 1. event_buildup (0.00, active 1.65, life 0.8): inward pink orbs
    t0 = starts.get("event_buildup", 0.0)
    if t0 <= time < t0 + 2.45:
        for i in range(42):
            spawn = t0 + (i / 42.0) * 1.65
            age = time - spawn
            if 0.0 <= age < 0.8:
                u = age / 0.8
                rad = 2.0 * (1.0 - 0.88 * (u ** 1.45))
                th = _hash01(i * 17 + 1) * math.tau
                ph = (_hash01(i * 31 + 2) - 0.5) * math.pi
                wx = rad * math.cos(ph) * math.cos(th)
                wy = 1.0 + rad * math.sin(ph) * 0.85
                wz = rad * math.cos(ph) * math.sin(th)
                rgb = _lerp_rgb((249, 201, 250), (241, 93, 255), u)
                alpha = int(210 * math.sin(math.pi * u))
                push(wx, wy, wz, 0.055 * (1.0 - 0.4 * u), (*rgb, alpha))

    # 2. event_sphere1 (1.00, active 2.0, life 2.0) & 5. event_sphere2 (4.00, active 1.9, life 0.5):
    # Rendered by _draw_opaque_shell() AFTER added billboards to accurately simulate opaque center occlusion!

    # 3. event_trail (1.00, looping, life 2.0): spiraling magenta/white orb trails
    t0 = starts.get("event_trail", 1.0)
    if t0 <= time < 7.85:
        for i in range(36):
            cycle_t = (time - t0 + i * 0.14) % 2.0
            u = cycle_t / 2.0
            if time - t0 < cycle_t:
                continue
            r2 = _hash01(i * 41 + 3)
            theta = math.radians(-cycle_t * 360.0 + r2 * 180.0)
            phi = math.radians(-90.0 + cycle_t * 90.0)
            wx = math.cos(theta) * math.cos(phi) * 1.62
            wy = math.sin(phi) * 1.62 + 1.05
            wz = math.sin(theta) * math.cos(phi) * 1.62
            rgb = _lerp_rgb((255, 255, 255), (255, 11, 233), u)
            alpha = int(140 * math.sin(math.pi * u))
            push(wx, wy, wz, 0.075 * math.sin(math.pi * u), (*rgb, alpha))

    # 4. event_inward_godray (1.10, active 1.0, life 1.0): golden shrinking rays
    t0 = starts.get("event_inward_godray", 1.1)
    if t0 <= time < t0 + 2.0:
        for i in range(16):
            spawn = t0 + (i / 16.0) * 1.0
            age = time - spawn
            if 0.0 <= age < 1.0:
                u = age
                ang = _hash01(i * 53 + 9) * math.tau + age * 0.4
                length = 2.6 * (1.0 - u)
                alpha = int(155 * math.sin(math.pi * u))
                rays.append((ang, length, (254, 255, 210, alpha), 3))

    # 5. event_sphere2 handled by solid opaque _draw_opaque_shell() for true outer-camera occlusion.

    # 6. event_sphere3 (5.20, instant 100, life 0.9): golden expanding orb sphere
    t0 = starts.get("event_sphere3", 5.2)
    if t0 <= time < t0 + 0.9:
        age = time - t0
        u = age / 0.9
        for i in range(44):
            a1 = _hash01(i * 43 + 5) * math.tau
            a2 = _hash01(i * 47 + 6) * math.tau + math.radians(age * 25.0)
            wx = math.sin(a1) * math.sin(a2) * 1.22
            wy = math.cos(a1) * 1.22 + 1.05
            wz = math.sin(a1) * math.cos(a2) * 1.22
            rgb = _lerp_rgb((241, 211, 138), (255, 192, 49), u)
            alpha = int(175 * (1.0 - 0.35 * u))
            push(wx, wy, wz, 0.095 * (0.3 + 0.7 * u), (*rgb, alpha))

    # 7. event_outward_godray (5.20, active 0.45, life 1.0): outward golden lightning shafts
    t0 = starts.get("event_outward_godray", 5.2)
    if t0 <= time < t0 + 1.45:
        for i in range(14):
            spawn = t0 + (i / 14.0) * 0.45
            age = time - spawn
            if 0.0 <= age < 1.0:
                u = age
                ang = _hash01(i * 61 + 4) * math.tau - age * 0.35
                length = 1.4 + 1.5 * u
                # Fade cleanly so rays are whisper-soft during 6.25-6.35
                fade = math.sin(math.pi * u) * (0.45 if 6.24 <= time <= 6.36 else 1.0)
                alpha = int(165 * fade)
                rays.append((ang, length, (255, 245, 155, alpha), 3))

    # 8. event_burst2 (shifted -> 6.35, instant, life 0.30): rapid outward white spheres
    t0 = starts.get("event_burst2", 6.35)
    if t0 <= time < t0 + 0.30:
        age = time - t0
        u = age / 0.30
        for i in range(72):
            th = _hash01(i * 67 + 1) * math.tau
            ph = (_hash01(i * 71 + 2) - 0.5) * math.pi
            rad = 0.85 + 2.4 * (u ** 0.85)
            wx = rad * math.cos(ph) * math.cos(th)
            wy = 1.05 + rad * math.sin(ph) * 0.85
            wz = rad * math.cos(ph) * math.sin(th)
            alpha = int(215 * (1.0 - u))
            push(wx, wy, wz, 0.11 * (1.0 - 0.4 * u), (255, 255, 255, alpha))

    # 9. event_bursttrail (shifted -> 6.35, life 1.0): 6-strand upward magenta spirals
    t0 = starts.get("event_bursttrail", 6.35)
    if t0 <= time < t0 + 1.40:
        for i in range(36):
            spawn = t0 + (i / 36.0) * 0.65
            age = time - spawn
            if 0.0 <= age < 1.0:
                u = age
                strand = (i % 6) * 60.0
                ang = math.radians(-60.0 * age + strand)
                rad = 1.55 * math.sin(math.radians(age * 180.0))
                wx = math.cos(ang) * rad
                wy = age * 2.45 + 0.15
                wz = math.sin(ang) * rad
                rgb = _lerp_rgb((243, 185, 250), (255, 11, 233), u)
                alpha = int(175 * math.sin(math.pi * u))
                push(wx, wy, wz, 0.085 * math.sin(math.pi * u), (*rgb, alpha))

    # 10. event_scythe1..3 (shifted -> 6.45, instant, life ~1.25): 3 tilted pink/white slash bursts
    scythe_planes = (
        ("event_scythe1", (0.0, 1.0, 0.0)),
        ("event_scythe2", (0.707, 0.707, 0.0)),
        ("event_scythe3", (0.97, 0.24, 0.0)),
    )
    for ev_key, normal in scythe_planes:
        t0 = starts.get(ev_key, 6.45)
        if t0 <= time < t0 + 1.35:
            age = time - t0
            # Build orthonormal basis (u_vec, v_vec) perpendicular to plane_normal
            nx, ny, nz = normal
            if abs(ny) < 0.9:
                ux, uy, uz = 0.0, 1.0, 0.0
            else:
                ux, uy, uz = 1.0, 0.0, 0.0
            # cross(n, u)
            vx, vy, vz = ny * uz - nz * uy, nz * ux - nx * uz, nx * uy - ny * ux
            vl = math.hypot(vx, vy, vz)
            vx, vy, vz = vx / vl, vy / vl, vz / vl
            wx_b, wy_b, wz_b = vy * nz - vz * ny, vz * nx - vx * nz, vx * ny - vy * nx
            for i in range(22):
                life = 0.9 + 0.45 * _hash01(i * 13 + len(ev_key))
                if age >= life:
                    continue
                u = age / life
                th = (i / 22.0) * math.tau + _hash01(i * 7 + 3) * 0.25
                # Fast initial burst slowed by drag=4
                dist = 1.15 + 2.35 * (1.0 - math.exp(-4.0 * age))
                dx = (math.cos(th) * vx + math.sin(th) * wx_b) * dist
                dy = (math.cos(th) * vy + math.sin(th) * wy_b) * dist
                dz = (math.cos(th) * vz + math.sin(th) * wz_b) * dist
                rgb = _lerp_rgb((255, 255, 255), (210, 110, 255), u)
                alpha = int(225 * (1.0 - u))
                push(dx, 1.05 + dy, dz, 0.095 * (1.0 - 0.35 * u), (*rgb, alpha), "star")

    # 11. event_dust (shifted -> 6.45, active 0.5, life 0.8): warm ground smoke puffs
    t0 = starts.get("event_dust", 6.45)
    if t0 <= time < t0 + 1.35:
        for i in range(18):
            spawn = t0 + (i / 18.0) * 0.5
            age = time - spawn
            life = 0.55 + 0.35 * _hash01(i * 73 + 2)
            if 0.0 <= age < life:
                u = age / life
                th = _hash01(i * 79 + 5) * math.tau
                rad = 0.95 + 1.45 * u
                wx = math.cos(th) * rad
                wy = 0.18 + 0.55 * (u * u)
                wz = math.sin(th) * rad
                alpha = int(140 * (1.0 - u))
                push(wx, wy, wz, 0.16 * (0.7 + 0.5 * u), (165, 154, 131, alpha))

    # 12. event_sparkleburst (shifted -> 6.55, instant, life ~1.3): spherical bright stars
    t0 = starts.get("event_sparkleburst", 6.55)
    if t0 <= time < t0 + 1.45:
        age = time - t0
        for i in range(30):
            life = 0.9 + 0.55 * _hash01(i * 83 + 1)
            if age >= life:
                continue
            u = age / life
            th = _hash01(i * 89 + 2) * math.tau
            ph = (_hash01(i * 97 + 3) - 0.5) * math.pi
            dist = 1.4 + 2.2 * (1.0 - math.exp(-3.8 * age))
            wx = math.cos(ph) * math.cos(th) * dist
            wy = 1.05 + math.sin(ph) * dist * 0.85
            wz = math.cos(ph) * math.sin(th) * dist
            rgb = _lerp_rgb((255, 252, 210), (240, 155, 255), u)
            alpha = int(230 * (1.0 - u))
            push(wx, wy, wz, 0.095, (*rgb, alpha), "star")

    # 13. event_disc..disc4 (shifted -> 6.55, active 1.0, life 1.0): 5 stacked golden sparkle rings
    disc_tiers = (
        ("event_disc", 1.0, 0.10),
        ("event_disc1", 1.4, 0.60),
        ("event_disc2", 1.8, 1.20),
        ("event_disc3", 1.4, 1.80),
        ("event_disc4", 1.0, 2.30),
    )
    for tier_idx, (ev_key, rad, h_y) in enumerate(disc_tiers):
        t0 = starts.get(ev_key, 6.55)
        if t0 <= time < t0 + 2.0:
            for i in range(14):
                spawn = t0 + (i / 14.0) * 1.0
                age = time - spawn
                if 0.0 <= age < 1.0:
                    u = age
                    ang = math.radians(age * -45.0 + _hash01(i * 37 + tier_idx * 101) * 360.0)
                    wx = math.cos(ang) * rad
                    wz = math.sin(ang) * rad
                    alpha = int(220 * math.sin(math.pi * u))
                    push(wx, h_y, wz, 0.075, (255, 210, 28, alpha), "star")

    # 14. event_endtrail (shifted -> 6.55, life 1.0): rising pastel rainbow sparkles
    t0 = starts.get("event_endtrail", 6.55)
    if t0 <= time < t0 + 1.55:
        rainbow = ((247, 242, 124), (101, 244, 171), (76, 214, 233), (193, 90, 248), (248, 145, 194))
        for i in range(28):
            spawn = t0 + (i / 28.0) * 0.65
            age = time - spawn
            if 0.0 <= age < 1.0:
                u = age
                ang = math.radians(-125.0 * age + (i % 12) * 30.0)
                rad = 0.85 * math.sin(math.radians(age * 145.0)) + 0.35
                wx = math.cos(ang) * rad
                wy = 0.25 + age * 1.45
                wz = math.sin(ang) * rad
                c_idx = min(len(rainbow) - 2, int(u * (len(rainbow) - 1)))
                frac = u * (len(rainbow) - 1) - c_idx
                rgb = _lerp_rgb(rainbow[c_idx], rainbow[c_idx + 1], frac)
                alpha = int(185 * math.sin(math.pi * u))
                push(wx, wy, wz, 0.068, (*rgb, alpha), "star")

    back.sort(key=lambda item: item[0])
    front.sort(key=lambda item: item[0])
    return back, front, rays


def _draw_stock_group(
    overlay: ImageDraw.ImageDraw,
    particles: list[tuple],
    cx: int,
    cy: int,
    scale: float,
    compression: float,
) -> None:
    for wz, wx, wy, r_blk, rgba, shape in particles:
        if rgba[3] <= 4:
            continue
        sx = cx + wx * scale
        sy = cy - wy * scale + wz * scale * compression * 0.55
        pr = max(1.5, r_blk * scale)
        if shape == "star":
            pts = [
                (sx, sy - pr * 1.45),
                (sx + pr * 0.42, sy - pr * 0.42),
                (sx + pr * 1.45, sy),
                (sx + pr * 0.42, sy + pr * 0.42),
                (sx, sy + pr * 1.45),
                (sx - pr * 0.42, sy + pr * 0.42),
                (sx - pr * 1.45, sy),
                (sx - pr * 0.42, sy - pr * 0.42),
            ]
            overlay.polygon(pts, fill=rgba)
        else:
            overlay.ellipse((sx - pr, sy - pr, sx + pr, sy + pr), fill=rgba)


def _draw_stock_icon(
    canvas: Image.Image,
    time: float,
    starts: dict[str, float],
    icon_frames: list[Image.Image],
    sil_img: Image.Image,
    cx: int,
    cy: int,
    scale: float,
) -> None:
    """Composite actual stock mega_icon.png flipbook + mega_icon_silhouette.png at 7.60s+."""
    t0 = starts.get("event_icon", 7.60)
    age = time - t0
    if not (0.0 <= age < 1.0):
        return
    # Stock mega_evolution_icon_silhouette (0.0-0.30s pulsing halo)
    if age < 0.30:
        u_s = age / 0.30
        s_px = max(8, round(1.35 * u_s * scale))
        s_tile = sil_img.resize((s_px, s_px), Image.Resampling.NEAREST)
        a_scale = (92 / 255.0) * (1.0 - u_s)
        s_tile.putalpha(s_tile.getchannel("A").point(lambda a: int(a * a_scale)))
        y_base = max(62, round(cy - 1.98 * scale))
        canvas.alpha_composite(s_tile, (cx - s_px // 2, y_base - s_px // 2))

    # Stock mega_evolution_icon (linear acceleration upward, 10 frames stretched to 1.0s)
    f_idx = min(9, int(age * 10))
    size_curve = min(1.0, age / 0.125)
    # Fade out smoothly after 0.29..0.66 just like stock gradient
    if age <= 0.29:
        fade = 1.0
    elif age >= 0.66:
        fade = 0.0
    else:
        fade = 1.0 - (age - 0.29) / (0.66 - 0.29)
    if fade <= 0.01:
        return
    px = max(6, round(1.28 * size_curve * scale))
    tile_im = icon_frames[f_idx].resize((px, px), Image.Resampling.NEAREST)
    if fade < 0.999:
        tile_im.putalpha(tile_im.getchannel("A").point(lambda a: int(a * fade)))
    wy = 1.92 + 0.34 * age * age
    py = max(26 + px // 2, round(cy - wy * scale))
    canvas.alpha_composite(tile_im, (cx - px // 2, py - px // 2))


def _draw_opaque_shell(
    canvas: Image.Image,
    time: float,
    starts: dict[str, float],
    cx: int,
    cy: int,
    scale: float,
) -> None:
    """Draw solid opaque pink (sphere1) then dark-purple (sphere2) occluding sphere at [0, 1, 0].

    Drawn AFTER added billboards during gather periods (1.00 <= time < 6.25) to match real outer
    camera line-of-sight occlusion of the stock r=(1.2+0.3)*max(1,q.entity_size) = 1.50*S shell.
    """
    t1 = starts.get("event_sphere1", 1.0)
    t2 = starts.get("event_sphere2", 4.0)
    if not (t1 <= time < 6.25 - 1e-8):
        return

    # Full stock shell outer radius = 1.2 + 0.3 = 1.50 * max(1, q.entity_size), centered at [0, 1, 0]
    if time < t1 + 0.18:
        rad_factor = 0.45 + 0.55 * ((time - t1) / 0.18)
    elif time >= 6.18:
        rad_factor = 0.35 + 0.65 * (1.0 - (time - 6.18) / 0.07)
    else:
        rad_factor = 1.0

    # Smooth transition from solid pink sphere1 (1.00..4.00) to solid dark-purple sphere2 (4.00..6.24)
    purple_mix = _clamp((time - t2) / 0.18, 0.0, 1.0)
    rim_rgb = _lerp_rgb((199, 57, 255), (32, 0, 44), purple_mix)
    body_rgb = _lerp_rgb((234, 83, 239), (57, 0, 80), purple_mix)
    hi_rgb = _lerp_rgb((251, 130, 241), (92, 18, 128), purple_mix)
    core_rgb = _lerp_rgb((255, 186, 252), (124, 34, 168), purple_mix)

    sx = cx
    sy = round(cy - 1.0 * scale)
    r_px = 1.50 * scale * rad_factor

    shell = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    sdraw = ImageDraw.Draw(shell)

    # 100% opaque occluding sphere disk (alpha=255) so nothing inside r=1.50*S leaks through
    sdraw.ellipse((sx - r_px, sy - r_px, sx + r_px, sy + r_px), fill=(*rim_rgb, 255))
    r_body = r_px * 0.94
    sdraw.ellipse(
        (sx - r_body - r_px * 0.03, sy - r_body - r_px * 0.04, sx + r_body - r_px * 0.03, sy + r_body - r_px * 0.04),
        fill=(*body_rgb, 255),
    )
    r_hi = r_px * 0.72
    sdraw.ellipse(
        (sx - r_hi - r_px * 0.11, sy - r_hi - r_px * 0.14, sx + r_hi - r_px * 0.11, sy + r_hi - r_px * 0.14),
        fill=(*hi_rgb, 255),
    )
    r_core = r_px * 0.42
    sdraw.ellipse(
        (sx - r_core - r_px * 0.18, sy - r_core - r_px * 0.22, sx + r_core - r_px * 0.18, sy + r_core - r_px * 0.22),
        fill=(*core_rgb, 255),
    )

    # Dense spinning surface white_ball texture kept strictly inside the 1.50*S outer shell silhouette
    orb_r = max(2.0, 0.24 * scale * rad_factor)
    max_center_r = max(0.0, r_px - orb_r - 0.5)
    spin_speed = 4.2 * (1.0 - purple_mix) + 0.55 * purple_mix
    for i in range(64):
        a1 = _hash01(i * 19 + 7) * math.pi
        a2 = _hash01(i * 23 + 11) * math.tau + time * spin_speed
        ox = math.sin(a1) * math.sin(a2)
        oy = math.cos(a1)
        oz = math.sin(a1) * math.cos(a2)
        if oz < -0.15:
            continue
        px = sx + ox * max_center_r
        py = sy - oy * max_center_r
        shade = 0.35 + 0.65 * _clamp((oz + 0.15) / 1.15, 0.0, 1.0)
        orb_rgb = _lerp_rgb(rim_rgb, core_rgb, shade * (0.75 + 0.25 * _hash01(i * 31 + 3)))
        sdraw.ellipse((px - orb_r, py - orb_r, px + orb_r, py + orb_r), fill=(*orb_rgb, 235))

    canvas.alpha_composite(shell)


def _phase_label(time: float, *, legacy_mode: bool = False) -> str:
    if time < 1.00:
        return "BUILDUP + SEAL"
    if time < 4.00:
        return "SPHERE1 (OPAQUE) + SMALL SEAL (NO OUTER)" if legacy_mode else "SPHERE1 (OPAQUE) + OUTER GATHER1 + SEAL"
    if time < 5.20:
        return "SPHERE2 (OPAQUE) + INNER GATHER (OCCLUDED)" if legacy_mode else "SPHERE2 (OPAQUE) + OUTER GATHER2"
    if time < 6.25:
        return "SPHERE2/3 + INNER GATHER (OCCLUDED) + HALO" if legacy_mode else "SPHERE2/3 + OUTER GATHER2 + HALO"
    if time < 6.30:
        return "IMPACT: INK BLACK"
    if time < 6.35:
        return "IMPACT: INVERSE WHITE (6.30 SWAP)"
    if time < 6.45:
        return "SHOCK RING + BURST2/TRAIL"
    if time < 6.55:
        return "RECOVERY W1: WISPS + SCYTHES + DUST"
    if time < 7.60:
        return "RECOVERY W2: WISPS + 5 DISCS + END"
    if time < 8.60:
        return "STOCK MEGA EMBLEM (ACTUAL PNG)"
    return "POST-EVOLUTION IDLE"


def preview_frame(
    time: float,
    frames: dict[str, list[Image.Image]],
    starts: dict[str, float],
    icon_frames: list[Image.Image],
    sil_img: Image.Image,
    *,
    night: bool = False,
    top: bool = False,
    emitters_spec: list[tuple] | None = None,
    legacy_mode: bool = False,
    hud_prefix: str | None = None,
) -> Image.Image:
    # Zoom fitted (scale=40) so enlarged outer rings (2.65-3.20x), emblem, and ground fit in frame
    w, h, scale = 512, 288, 40.0
    cx, cy = 256, 186 if not top else 182
    sky, ground, grid = ("#141126", "#211C35", "#352D52") if night else ("#9EB0C9", "#879099", "#A2ADB3")
    compression = 0.48 if top else 0.27
    active_emitters = emitters_spec if emitters_spec is not None else ALL_EMITTERS

    canvas = Image.new("RGBA", (w, h), sky)
    draw = ImageDraw.Draw(canvas)
    ground_top = 116 if not top else 24
    draw.rectangle((0, ground_top, w, h), fill=ground)
    for i in range(-12, 13):
        y = cy + i * scale * compression
        if ground_top < y < h:
            draw.line((0, y, w, y), fill=grid)
        x = cx + i * scale
        draw.line((cx + (x - cx) * 0.62, ground_top, cx + (x - cx) * 1.32, h), fill=grid)
    sh_rx = round(56 * scale / 60.0)
    sh_ry = round(11 * scale / 60.0)
    draw.ellipse((cx - sh_rx, cy - sh_ry, cx + sh_rx, cy + sh_ry), fill="#2B243B" if night else "#6F7880")

    # Preview entity_size = 1.0: LEGACY_SCALE = clamp(1/1.5, 0.75, 1.8) = 0.75; STOCK_SCALE = max(1, 1) = 1.0
    legacy_factor = 0.75

    def composite_eclipse(emitter: tuple) -> None:
        if len(emitter) == 9:
            name, start, duration, y_off, sx, sy, mode, count, tex_name = emitter
        else:
            name, start, duration, y_off, sx, sy, mode, count = emitter
            tex_name = name
        age = time - start
        if not (-1e-8 <= age < duration - 1e-8):
            return
        fps = 20.0 if name == "impact" else (count / duration)
        idx = min(count - 1, int(max(0.0, age + 1e-6) * fps))
        panel = frames[tex_name][idx]
        use_legacy = legacy_mode or (name == "gather")
        sz_mult = legacy_factor if use_legacy else 1.0
        y_world = y_off * legacy_factor if use_legacy else y_off
        px = max(2, round(sx * sz_mult * scale * 2.0))
        py = max(2, round(sy * sz_mult * scale * 2.0 * (compression if mode == "emitter_xz_plane" else 1.0)))
        panel = panel.resize((px, py), Image.Resampling.NEAREST)
        canvas.alpha_composite(panel, (cx - px // 2, round(cy - y_world * scale) - py // 2))

    # 1. Ground Eclipse cutout planes (seal, halo, shock)
    for emitter in active_emitters:
        if emitter[6] == "emitter_xz_plane":
            composite_eclipse(emitter)

    # 2. Stock approximated back-layer particles + godrays
    back_p, front_p, rays = _approx_stock_particles(time, starts)
    stock_back = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    sb_draw = ImageDraw.Draw(stock_back)
    for ang, length, rgba, width_px in rays:
        x0, y0 = cx, round(cy - 1.0 * scale)
        x1 = x0 + math.cos(ang) * length * scale * 0.75
        y1 = y0 + math.sin(ang) * length * scale * 0.75
        sb_draw.line((x0, y0, x1, y1), fill=rgba, width=width_px)
    _draw_stock_group(sb_draw, back_p, cx, cy, scale, compression)
    canvas.alpha_composite(stock_back)

    # 3. Pokemon silhouette (scaled to match world blocks; swaps to Mega form at exact apply_after=6.30s)
    changed = time >= 6.30 - 1e-8
    base_poly = [
        (206, 177), (213, 150), (232, 144), (247, 125), (249, 104), (261, 118),
        (274, 108), (271, 134), (303, 147), (320, 134), (328, 150), (306, 181),
        (289, 177), (286, 203), (268, 203), (265, 183), (245, 183), (243, 204),
        (226, 204), (223, 182),
    ]
    if changed:
        base_poly = [
            (196, 172), (188, 136), (218, 142), (236, 118), (233, 84), (255, 104),
            (262, 82), (271, 104), (289, 86), (279, 126), (316, 136), (344, 114),
            (350, 134), (322, 173), (294, 177), (290, 204), (270, 204), (266, 183),
            (244, 183), (241, 204), (222, 204), (218, 181),
        ]
    sil_scale = scale / 60.0
    sil_pts = [(cx + (x - 256) * sil_scale, cy + (y - 204) * sil_scale) for x, y in base_poly]
    sil_fill = "#3A364C" if night else "#4B4C5B"
    sil_outline = "#F2D694" if changed else "#C5B4D8"
    draw.polygon(sil_pts, fill=sil_fill, outline=sil_outline, width=2)

    # 4. Billboard Eclipse cutout planes (gather, gather_outer1/2, impact, wisps)
    # Drawn BEFORE opaque shell so outer-camera occlusion hides anything inside r=1.50*S!
    for emitter in active_emitters:
        if emitter[6] != "emitter_xz_plane":
            composite_eclipse(emitter)

    # 5. Solid opaque pink (sphere1) then dark-purple (sphere2) occluding sphere AFTER billboards
    _draw_opaque_shell(canvas, time, starts, cx, cy, scale)

    # 6. Stock approximated front-layer particles (trails, sphere3 gold orbs, bursts, scythes, discs)
    stock_front = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    _draw_stock_group(ImageDraw.Draw(stock_front), front_p, cx, cy, scale, compression)
    canvas.alpha_composite(stock_front)

    # 7. Actual stock mega_icon.png & mega_icon_silhouette.png emblem at 7.60s+
    _draw_stock_icon(canvas, time, starts, icon_frames, sil_img, cx, cy, scale)

    # HUD bar with explicit offline approximation label
    hud_bg = (16, 12, 28, 195) if night else (238, 242, 248, 205)
    hud_fg = "#F6EEFF" if night else "#161124"
    hud = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    hdraw = ImageDraw.Draw(hud)
    hdraw.rectangle((0, 0, w, 24), fill=hud_bg)
    view_tag = hud_prefix if hud_prefix is not None else ("NIGHT / HIGH" if night else "DAY / LOW")
    hdraw.text((8, 6), f"{view_tag}  {time:05.2f}s  |  {_phase_label(time, legacy_mode=legacy_mode)}", fill=hud_fg)
    hdraw.rectangle((0, h - 18, w, h), fill=hud_bg)
    hdraw.text(
        (8, h - 15),
        "OFFLINE APPROX (solid opaque r=1.50 shell occlusion + approx stock + real mega_icon; not MC)",
        fill="#D6C2EE" if night else "#342849",
    )
    canvas.alpha_composite(hud)
    return canvas.convert("RGB")


def generate_previews(
    jar: Path,
    frames: dict[str, list[Image.Image]],
    deluxe_root: dict,
) -> tuple[Path, Path, Path, Path]:
    icon_frames, sil_img = load_stock_icons(jar)
    starts = _event_start_map(deluxe_root)

    # Stage 2A: Six-keyframe storyboard (3 rows x 2 cols, alternating Day/Low & Night/High)
    picks = [
        (1.85, "01 OPAQUE PINK SPHERE1 + NEW OUTER GATHER1 + SEAL (1.85s)"),
        (5.60, "02 OPAQUE PURPLE SPHERE2 + NEW OUTER GATHER2 + HALO (5.60s)"),
        (6.3167, "03 IMPACT SNAP: ENLARGED INVERSE WHITE AT 6.30 SWAP (6.32s)"),
        (6.48, "04 SPLIT RECOVERY W1: WIDE SHOCK + WISPS + SCYTHES (6.48s)"),
        (6.95, "05 SPLIT RECOVERY W2: ERODED SHARDS + 5 GOLD DISCS (6.95s)"),
        (7.78, "06 CLEAR + ACTUAL STOCK MEGA EMBLEM PNG (7.78s)"),
    ]
    sheet = Image.new("RGB", (1024, 34 + 3 * 314), "#151120")
    sdraw = ImageDraw.Draw(sheet)
    sdraw.text(
        (12, 10),
        "STAGE 2  /  SIX-KEYFRAME STORYBOARD  (SOLID OPAQUE SHELL OCCLUSION + REAL MEGA ICON + WIDE FLIPBOOKS)",
        fill="#FFF3D2",
    )
    for idx, (ts, label) in enumerate(picks):
        x, y = (idx % 2) * 512, 34 + (idx // 2) * 314
        use_night = bool(idx % 2)
        sheet.paste(
            preview_frame(ts, frames, starts, icon_frames, sil_img, night=use_night, top=use_night),
            (x, y),
        )
        sdraw.text((x + 10, y + 293), label, fill="#FFFFFF")
    contact_path = ROOT / "02-contact-sheet.png"
    sheet.save(contact_path)

    # Stage 3: Impact & Split Local Recovery inspection sheet (Day/Low + Night/High + Split Recovery)
    impact_picks = [
        (6.2667, False, False, "DAY / LOW   |   INK BLACK (6.25-6.30s, pre-swap, 2.85*S)"),
        (6.3167, False, False, "DAY / LOW   |   INVERSE WHITE (6.30-6.35s, 6.30 swap)"),
        (6.2667, True, True, "NIGHT / HIGH   |   INK BLACK (6.25-6.30s, pre-swap, 2.85*S)"),
        (6.3167, True, True, "NIGHT / HIGH   |   INVERSE WHITE (6.30-6.35s, 6.30 swap)"),
        (6.40, False, False, "SPLIT RECOVERY 6.40s   |   WIDE SHOCK (3.20*S) + BURST2"),
        (6.65, True, True, "SPLIT RECOVERY 6.65s   |   WIDE WISPS (2.65*S) + 5 DISCS"),
    ]
    impact_sheet = Image.new("RGB", (1024, 34 + 3 * 314), "#151120")
    idraw = ImageDraw.Draw(impact_sheet)
    idraw.text(
        (12, 10),
        "STAGE 3  /  IMPACT SNAP (BLACK 6.25-6.30 -> WHITE 6.30-6.35) & SPLIT LOCAL RECOVERY INSPECTION",
        fill="#FFF3D2",
    )
    for idx, (ts, night_flag, top_flag, label) in enumerate(impact_picks):
        x, y = (idx % 2) * 512, 34 + (idx // 2) * 314
        impact_sheet.paste(
            preview_frame(ts, frames, starts, icon_frames, sil_img, night=night_flag, top=top_flag),
            (x, y),
        )
        idraw.text((x + 10, y + 293), label, fill="#FFFFFF")
    impact_path = ROOT / "03-impact.png"
    impact_sheet.save(impact_path)

    # Side-by-side Before Deluxe vs After Wide comparison PNG at 2.50s & 5.60s against identical opaque shell
    legacy_frames = {
        layer[0]: [tile(layer[0], n, layer[-1], legacy=True) for n in range(layer[-1])]
        for layer in LEGACY_LAYERS
        if layer[0] in ("seal", "gather", "halo")
    }
    comp_sheet = Image.new("RGB", (1024, 34 + 2 * 314), "#151120")
    cdraw = ImageDraw.Draw(comp_sheet)
    cdraw.text(
        (12, 10),
        "BEFORE (DELUXE) vs AFTER (WIDE)  /  IDENTICAL OPAQUE SHELL OCCLUSION (r=1.50*S, q.entity_size=1.0)",
        fill="#FFF3D2",
    )
    comp_rows = [
        (
            2.50,
            "BEFORE DELUXE 2.50s | NO OUTER GATHER + SMALL SEAL (OCCLUDED)",
            "AFTER WIDE 2.50s | NEW OUTER GATHER1 (2.65*S) + SEAL (2.70*S)",
        ),
        (
            5.60,
            "BEFORE DELUXE 5.60s | OLD GATHER 1.82*0.75 (100% OCCLUDED)",
            "AFTER WIDE 5.60s | NEW OUTER GATHER2 (2.65*S) + HALO (2.85*S)",
        ),
    ]
    for r_idx, (ts, left_lbl, right_lbl) in enumerate(comp_rows):
        y = 34 + r_idx * 314
        left_im = preview_frame(
            ts,
            legacy_frames,
            starts,
            icon_frames,
            sil_img,
            night=False,
            top=False,
            emitters_spec=LEGACY_LAYERS,
            legacy_mode=True,
            hud_prefix="BEFORE DELUXE",
        )
        right_im = preview_frame(
            ts,
            frames,
            starts,
            icon_frames,
            sil_img,
            night=False,
            top=False,
            emitters_spec=ALL_EMITTERS,
            legacy_mode=False,
            hud_prefix="AFTER WIDE",
        )
        comp_sheet.paste(left_im, (0, y))
        comp_sheet.paste(right_im, (512, y))
        cdraw.text((10, y + 293), left_lbl, fill="#FFB4C6")
        cdraw.text((522, y + 293), right_lbl, fill="#FFF3D2")
    comparison_path = ROOT / "05-comparison.png"
    comp_sheet.save(comparison_path)

    # Stage 2B: Full silent 60fps 1.0x normal-speed video (9.0s = 540 frames), Day/Low vs Night/High
    import imageio_ffmpeg

    video_path = ROOT / "04-preview.mp4"
    ffmpeg_args = [
        imageio_ffmpeg.get_ffmpeg_exe(),
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgb24",
        "-video_size",
        "1024x288",
        "-framerate",
        "60",
        "-i",
        "-",
        "-an",
        "-codec:v",
        "libx264",
        "-crf",
        "17",
        "-pix_fmt",
        "yuv420p",
        "-movflags",
        "+faststart",
        str(video_path),
    ]
    with subprocess.Popen(ffmpeg_args, stdin=subprocess.PIPE) as proc:
        assert proc.stdin is not None
        for f_num in range(60 * 9):
            ts = f_num / 60.0
            pair = Image.new("RGB", (1024, 288))
            pair.paste(preview_frame(ts, frames, starts, icon_frames, sil_img, night=False, top=False), (0, 0))
            pair.paste(preview_frame(ts, frames, starts, icon_frames, sil_img, night=True, top=True), (512, 0))
            proc.stdin.write(pair.tobytes())
        proc.stdin.close()
        if proc.wait():
            raise RuntimeError("Preview video encoding failed")
    return contact_path, impact_path, video_path, comparison_path


# ---------------------------------------------------------------------------
# Stage 3 Automated Verification Suite
# ---------------------------------------------------------------------------

def _count_connected_components(mask: Image.Image) -> int:
    w, h = mask.size
    pix = mask.load()
    seen = [[False] * w for _ in range(h)]
    count = 0
    for y in range(h):
        for x in range(w):
            if pix[x, y] >= 128 and not seen[y][x]:
                count += 1
                q = deque([(x, y)])
                seen[y][x] = True
                while q:
                    cx, cy = q.popleft()
                    for nx, ny in ((cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)):
                        if 0 <= nx < w and 0 <= ny < h and not seen[ny][nx] and pix[nx, ny] >= 128:
                            seen[ny][nx] = True
                            q.append((nx, ny))
    return count


def _tile_metrics(tile_im: Image.Image, hole_radius: float) -> dict:
    pix = tile_im.load()
    opaque = 0
    hole_opaque = 0
    ink_count = 0
    white_count = 0
    r_sum = 0.0
    non_binary_alpha = 0
    r2_hole = hole_radius * hole_radius
    for y in range(SIZE):
        dy = y - HALF
        for x in range(SIZE):
            dx = x - HALF
            r, g, b, a = pix[x, y]
            if a not in (0, 255):
                non_binary_alpha += 1
            if a == 255:
                opaque += 1
                d2 = dx * dx + dy * dy
                if d2 <= r2_hole:
                    hole_opaque += 1
                r_sum += math.sqrt(d2)
                if r <= 20 and g <= 20 and b <= 20:
                    ink_count += 1
                elif r >= 240 and g >= 240 and b >= 240:
                    white_count += 1
    total = SIZE * SIZE
    return {
        "opaque": opaque,
        "coverage": opaque / total,
        "hole_opaque": hole_opaque,
        "ink_ratio": ink_count / max(1, opaque),
        "white_ratio": white_count / max(1, opaque),
        "mono_ratio": (ink_count + white_count) / max(1, opaque),
        "mean_radius": r_sum / max(1, opaque),
        "non_binary_alpha": non_binary_alpha,
    }


def _eval_molang(expr: float | int | str, entity_size: float) -> float:
    """Safely evaluate exported Bedrock Molang numeric expressions for unit testing."""
    if isinstance(expr, (int, float)):
        return float(expr)

    class _MathNS:
        @staticmethod
        def max(a: float, b: float) -> float:
            return a if a >= b else b

        @staticmethod
        def clamp(v: float, lo: float, hi: float) -> float:
            return _clamp(v, lo, hi)

    class _QueryNS:
        entity_size = 1.0

    q_ns = _QueryNS()
    q_ns.entity_size = float(entity_size)
    return float(eval(expr, {"__builtins__": {}}, {"math": _MathNS, "q": q_ns}))


def _exterior_visibility_stats(
    tile_im: Image.Image,
    hx: float,
    hy: float,
    oy: float,
    mode: str,
    thresh_r: float,
) -> dict:
    """Measure projected outer-camera visibility outside threshold radius (>1.55*max(1,q.entity_size))."""
    pix = tile_im.load()
    opaque = 0
    exterior = 0
    r_sum = 0.0
    for y in range(SIZE):
        v = (HALF - (y + 0.5)) / HALF
        for x in range(SIZE):
            if pix[x, y][3] < 128:
                continue
            opaque += 1
            u = (x + 0.5 - HALF) / HALF
            if mode == "emitter_transform_xz":
                # Ground plane at y=oy: radial world distance + lateral protrusion beyond sphere width
                wx = u * hx
                wz = v * hy
                proj_r = math.hypot(wx, wz)
            else:
                # Billboard facing camera centered at [0, oy, 0] vs opaque sphere at [0, 1.0, 0]
                dx = u * hx
                dy = (oy - 1.0) + v * hy
                proj_r = math.hypot(dx, dy)
            r_sum += proj_r
            if proj_r > thresh_r:
                exterior += 1
    return {
        "opaque": opaque,
        "exterior": exterior,
        "exterior_ratio": exterior / max(1, opaque),
        "mean_world_r": r_sum / max(1, opaque),
    }


def validate_pack(jar: Path, pack_path: Path, video_path: Path, comparison_path: Path) -> dict:
    with ZipFile(jar) as stock_zf, ZipFile(pack_path) as pack_zf:
        stock_names = set(stock_zf.namelist())
        pack_names = set(pack_zf.namelist())

        # 1. Pack format 34
        mcmeta = json.loads(pack_zf.read("pack.mcmeta"))
        assert mcmeta["pack"]["pack_format"] == 34, f"Expected pack_format 34, got {mcmeta}"

        # 2. Original bindings preserved & zero original child files modified
        stock_root = json.loads(stock_zf.read(ROOT_PARTICLE))
        pack_root = json.loads(pack_zf.read(ROOT_PARTICLE))
        effect_meta = json.loads(stock_zf.read(EFFECT_DATA))
        apply_after = float(effect_meta["snowstorm"]["apply_after"])
        assert abs(apply_after - 6.3) < 1e-6, f"Unexpected stock apply_after={apply_after}"

        stock_events = stock_root["particle_effect"]["events"]
        pack_events = pack_root["particle_effect"]["events"]
        for ev_key, binding in stock_events.items():
            assert ev_key in pack_events, f"Missing original event key: {ev_key}"
            assert pack_events[ev_key] == binding, f"Altered original event binding for {ev_key}"

        # Confirm NO original child particle JSON, texture, or data file is modified/overridden
        overridden_non_root = sorted((stock_names & pack_names) - {ROOT_PARTICLE})
        assert not overridden_non_root, f"Original child files must stay untouched; found {overridden_non_root}"

        # Confirm original root components outside timeline are unchanged
        s_comp = stock_root["particle_effect"]["components"]
        p_comp = pack_root["particle_effect"]["components"]
        for comp_key, comp_val in s_comp.items():
            if comp_key == "minecraft:emitter_lifetime_events":
                assert p_comp[comp_key].get("creation_event") == comp_val.get("creation_event")
            else:
                assert p_comp[comp_key] == comp_val, f"Altered root component {comp_key}"

        # 3. Event reachability, no outer timeline key collision, & stock effect existence
        active_time = float(p_comp["minecraft:emitter_lifetime_once"]["active_time"])
        stock_starts = _event_start_map(stock_root)
        pack_starts = _event_start_map(pack_root)
        stock_timeline_keys = set(s_comp["minecraft:emitter_lifetime_events"]["timeline"].keys())

        for ev_key in stock_starts:
            assert ev_key in pack_starts, f"Original scheduled event dropped: {ev_key}"
            assert 0.0 <= pack_starts[ev_key] <= active_time, f"Event out of active_time: {ev_key}"

        # Verify all stock referenced effects exist in fixture
        stock_ids: set[str] = set()
        for fname in stock_names:
            if fname.startswith(PARTICLES + "/") and fname.endswith(".particle.json"):
                doc = json.loads(stock_zf.read(fname))
                stock_ids.add(doc["particle_effect"]["description"]["identifier"])
        for ev_key, binding in stock_events.items():
            eff_id = binding["particle_effect"]["effect"]
            assert eff_id in stock_ids, f"Stock effect {eff_id} not found in fixture"

        # 4. Atlas path mapping (exact 6 unique PNGs, no duplicates), emitter validation & binary alpha
        exported_pngs = sorted(n for n in pack_names if n.startswith(TEXTURES + "/") and n.endswith(".png"))
        expected_pngs = sorted(f"{TEXTURES}/{layer[0]}.png" for layer in LAYERS)
        assert exported_pngs == expected_pngs, f"Expected exact 6 reused flipbook PNGs, got {exported_pngs}"

        atlas_checks: list[dict] = []
        layer_tiles: dict[str, list[Image.Image]] = {}
        emitter_docs: dict[str, dict] = {}
        facing_by_emitter: dict[str, str] = {}
        outer_names = {e[0] for e in OUTER_EMITTERS}

        for name, start, dur, _, _, _, mode, fcount, tex_name in ALL_EMITTERS:
            ev_key = "event_eclipse_" + name
            assert ev_key in pack_events and ev_key in pack_starts, f"Unreachable new event {ev_key}"
            assert abs(pack_starts[ev_key] - start) < 1e-6
            assert 0.0 <= start <= active_time
            if name in outer_names:
                assert f"{start:.2f}" not in stock_timeline_keys, f"Outer event {ev_key} collides with stock key"

            p_json_path = PARTICLES + f"/mega_eclipse_{name}.particle.json"
            assert p_json_path in pack_names, f"Missing {p_json_path}"
            p_doc = json.loads(pack_zf.read(p_json_path))
            emitter_docs[name] = p_doc
            desc = p_doc["particle_effect"]["description"]
            assert desc["identifier"] == NAMESPACE + name
            brp = desc["basic_render_parameters"]
            assert brp["material"] == "particles_alpha", f"{name} must be unlit particles_alpha"
            comps = p_doc["particle_effect"]["components"]
            assert "minecraft:particle_appearance_tinting" not in comps, f"{name} must not use whole-group alpha fade"
            facing = comps["minecraft:particle_appearance_billboard"]["facing_camera_mode"]
            expected_facing = "emitter_transform_xz" if name in {"seal", "halo", "shock"} else "rotate_xyz"
            assert facing == expected_facing, f"{name} facing_camera_mode must be {expected_facing}, got {facing}"
            facing_by_emitter[name] = facing

            legacy_tex = brp["texture"]
            expected_legacy = f"textures/particles/mega_eclipse/{tex_name}"
            assert legacy_tex == expected_legacy, f"Legacy texture ref mismatch: {legacy_tex}"
            stripped = legacy_tex.removeprefix("textures/particles/").removeprefix("textures/particle/")
            sprite_id = f"cobblemon:{stripped}"
            native_png = f"assets/cobblemon/textures/particle/{stripped}.png"
            assert native_png in pack_names, f"Missing native PNG {native_png}"

            if tex_name not in layer_tiles:
                atlas_img = Image.open(io.BytesIO(pack_zf.read(native_png))).convert("RGBA")
                assert atlas_img.size == (SIZE * fcount, SIZE), f"Bad atlas size for {tex_name}: {atlas_img.size}"
                tiles_out = [atlas_img.crop((i * SIZE, 0, (i + 1) * SIZE, SIZE)) for i in range(fcount)]
                for f_i, tile_im in enumerate(tiles_out):
                    a_vals = set(tile_im.getchannel("A").tobytes())
                    assert a_vals <= {0, 255}, f"Non-binary alpha in {tex_name} frame {f_i}: {a_vals}"
                layer_tiles[tex_name] = tiles_out
                atlas_checks.append(
                    {
                        "layer": tex_name,
                        "json_ref": legacy_tex,
                        "sprite": sprite_id,
                        "native_png": native_png,
                        "size": atlas_img.size,
                        "frames": fcount,
                    }
                )

            # Verify center offset & uncapped scale rules
            offset = comps["minecraft:emitter_shape_point"]["offset"]
            size_expr = comps["minecraft:particle_appearance_billboard"]["size"]
            if name in outer_names:
                assert offset == [0, 1, 0], f"{name} must be centered at [0, 1, 0] exactly, got {offset}"
                assert "math.clamp" not in size_expr[0] and "math.max(1, q.entity_size)" in size_expr[0], (
                    f"{name} must use uncapped math.max(1, q.entity_size), got {size_expr}"
                )
            elif name in {"seal", "halo", "shock"}:
                assert isinstance(offset[1], (int, float)) and 0.0 < offset[1] <= 0.12, (
                    f"Ground layer {name} must keep low constant y, got {offset}"
                )
                assert "math.clamp" not in size_expr[0] and "math.max(1, q.entity_size)" in size_expr[0]
            elif name in {"impact", "wisps"}:
                assert offset == [0, 1, 0], f"{name} must be centered at [0, 1, 0], got {offset}"
                assert "math.clamp" not in size_expr[0] and "math.max(1, q.entity_size)" in size_expr[0]
            elif name == "gather":
                assert "math.clamp" in size_expr[0], f"Preserved inner gather should keep legacy scale, got {size_expr}"

        assert {n for n, f in facing_by_emitter.items() if f == "emitter_transform_xz"} == {"seal", "halo", "shock"}

        # Verify outer gather1 (sphere1) and outer gather2 (sphere2) overlap cleanly & finish before 6.25
        g1_start = pack_starts["event_eclipse_gather_outer1"]
        g1_end = g1_start + float(emitter_docs["gather_outer1"]["particle_effect"]["components"]["minecraft:emitter_lifetime_once"]["active_time"])
        g2_start = pack_starts["event_eclipse_gather_outer2"]
        g2_end = g2_start + float(emitter_docs["gather_outer2"]["particle_effect"]["components"]["minecraft:emitter_lifetime_once"]["active_time"])
        assert 1.00 < g1_start <= 1.10 and 4.05 < g1_end <= 4.20, f"gather_outer1 window unexpected: {g1_start}..{g1_end}"
        assert 4.00 < g2_start < g1_end and g2_end < 6.25, f"gather_outer2 overlap/end unexpected: {g2_start}..{g2_end}"

        # 5. Black then white at target (6.25-6.35, snap at 6.30) + clear impact window
        imp_doc = emitter_docs["impact"]
        imp_fb = imp_doc["particle_effect"]["components"]["minecraft:particle_appearance_billboard"]["uv"]["flipbook"]
        assert imp_fb["max_frame"] == 2 and imp_fb["frames_per_second"] == 20 and imp_fb["loop"] is False
        assert abs(pack_starts["event_eclipse_impact"] - 6.25) < 1e-6

        # Confirm pre-impact gather, gather_outer2, halo finish cleanly before 6.25s tick
        for pre_name in ("gather", "gather_outer2", "halo"):
            pre_doc = emitter_docs[pre_name]
            end_t = pack_starts["event_eclipse_" + pre_name] + float(
                pre_doc["particle_effect"]["components"]["minecraft:emitter_lifetime_once"]["active_time"]
            )
            assert end_t < 6.25, f"{pre_name} overlaps 6.25 impact window (ends at {end_t:.2f})"

        # Confirm NO stock event fires inside [6.00, 6.35)
        for ev_key in stock_starts:
            t_ev = pack_starts[ev_key]
            assert not (6.00 <= t_ev < 6.35), f"Stock event {ev_key} fires inside impact window at {t_ev:.2f}"

        # Pixel verification of impact frame 0 (ink black) and frame 1 (inverse white)
        m0 = _tile_metrics(layer_tiles["impact"][0], hole_radius=24.0)
        m1 = _tile_metrics(layer_tiles["impact"][1], hole_radius=26.0)
        assert m0["mono_ratio"] > 0.99 and m1["mono_ratio"] > 0.99, "Impact frames must be strict monochrome"
        assert m0["ink_ratio"] >= 0.65, f"Impact frame 0 must be ink-black dominant, got {m0}"
        assert m1["white_ratio"] >= 0.65, f"Impact frame 1 must be inverse-white dominant, got {m1}"
        assert m0["hole_opaque"] == 0 and m1["hole_opaque"] == 0, "Impact center must stay open for silhouette"
        assert m0["coverage"] < 0.38 and m1["coverage"] < 0.42, "Impact must not be a full-screen flash"
        assert m1["mean_radius"] > m0["mean_radius"], "Impact frame 1 should snap outward from frame 0"

        # 6. Split local recovery verification (expanding ground-ring + separate airborne wisps + staggered stock)
        assert pack_starts["event_eclipse_shock"] == 6.35
        assert pack_starts["event_burst2"] == 6.35 and pack_starts["event_bursttrail"] == 6.35
        assert pack_starts["event_eclipse_wisps"] == 6.45
        for ev in ("event_scythe1", "event_scythe2", "event_scythe3", "event_dust"):
            assert pack_starts[ev] == 6.45
        for ev in ("event_sparkleburst", "event_disc", "event_disc1", "event_disc2", "event_disc3", "event_disc4", "event_endtrail"):
            assert pack_starts[ev] == 6.55
        assert pack_starts["event_icon"] == 7.60

        shock_early = _tile_metrics(layer_tiles["shock"][1], hole_radius=12.0)
        shock_late = _tile_metrics(layer_tiles["shock"][12], hole_radius=12.0)
        assert shock_late["mean_radius"] > shock_early["mean_radius"] + 12.0, "Shock ring must expand outward"
        assert shock_late["opaque"] < shock_early["opaque"], "Shock ring must erode in late frames"

        wisps_mid = layer_tiles["wisps"][6]
        wisps_metrics = _tile_metrics(wisps_mid, hole_radius=24.0)
        wisps_components = _count_connected_components(wisps_mid.getchannel("A"))
        assert wisps_metrics["hole_opaque"] == 0, "Wisps billboard center must stay open for silhouette"
        assert wisps_components >= 6, f"Wisps must be separate disconnected shapes, found {wisps_components}"

        # 7. Exterior visibility unit test across sample q.entity_size in (1, 1.7, 3, 5)
        # Verify actual projected pixel radius > 1.55 * max(1, q.entity_size) against 1.50*S opaque shell!
        sample_sizes = (1.0, 1.7, 3.0, 5.0)
        exterior_report: dict[float, dict] = {}
        old_gather_tile_56 = tile("gather", 16, 24, legacy=True)  # t=5.60s in old Deluxe

        for q_sz in sample_sizes:
            s_max = max(1.0, q_sz)
            thresh_r = 1.55 * s_max
            size_entry: dict[str, dict] = {}

            # Confirm old Deluxe gather at t=5.60s had ZERO exterior pixels beyond 1.55*S
            old_sc = _clamp(q_sz / 1.5, 0.75, 1.8)
            old_vis = _exterior_visibility_stats(
                old_gather_tile_56, 1.82 * old_sc, 1.82 * old_sc, 1.08 * old_sc, "rotate_xyz", thresh_r
            )
            assert old_vis["exterior"] == 0, f"Expected old Deluxe gather occluded at q={q_sz}, got {old_vis}"

            # Check ALL 24 frames of gather_outer1 and gather_outer2 from exported JSON + PNG
            for outer_name in ("gather_outer1", "gather_outer2"):
                comps = emitter_docs[outer_name]["particle_effect"]["components"]
                bb = comps["minecraft:particle_appearance_billboard"]
                hx = _eval_molang(bb["size"][0], q_sz)
                hy = _eval_molang(bb["size"][1], q_sz)
                oy = _eval_molang(comps["minecraft:emitter_shape_point"]["offset"][1], q_sz)
                min_ext_ratio = 1.0
                min_mean_norm = 99.0
                max_mean_norm = 0.0
                for f_i, t_im in enumerate(layer_tiles["gather"]):
                    st = _exterior_visibility_stats(t_im, hx, hy, oy, bb["facing_camera_mode"], thresh_r)
                    assert st["exterior"] >= 450, f"{outer_name} f{f_i} q={q_sz} too few exterior px: {st}"
                    assert st["exterior_ratio"] >= 0.80, f"{outer_name} f{f_i} q={q_sz} ratio < 0.80: {st}"
                    mean_norm = st["mean_world_r"] / s_max
                    assert 1.80 <= mean_norm <= 2.38, (
                        f"{outer_name} f{f_i} q={q_sz} main rim {mean_norm:.2f}*S outside 1.80..2.38*S"
                    )
                    min_ext_ratio = min(min_ext_ratio, st["exterior_ratio"])
                    min_mean_norm = min(min_mean_norm, mean_norm)
                    max_mean_norm = max(max_mean_norm, mean_norm)
                size_entry[outer_name] = {
                    "min_ext_ratio": round(min_ext_ratio, 3),
                    "rim_range_s": (round(min_mean_norm, 2), round(max_mean_norm, 2)),
                }

            # Check enlarged impact, wisps, seal, halo, shock clear > 1.55 * max(1, q.entity_size)
            enlarged_checks = (
                ("impact", (0, 1), 0.72, 400),
                ("wisps", (2, 5, 8), 0.80, 400),
                ("seal", (4, 8, 12), 0.70, 400),
                ("halo", (2, 8, 14), 0.75, 400),
                ("shock", (3, 6, 10), 0.80, 400),
            )
            for ename, check_frames, min_ratio, min_px in enlarged_checks:
                comps = emitter_docs[ename]["particle_effect"]["components"]
                bb = comps["minecraft:particle_appearance_billboard"]
                hx = _eval_molang(bb["size"][0], q_sz)
                hy = _eval_molang(bb["size"][1], q_sz)
                oy = _eval_molang(comps["minecraft:emitter_shape_point"]["offset"][1], q_sz)
                worst_r = 1.0
                mean_r_sample = 0.0
                for fi in check_frames:
                    st = _exterior_visibility_stats(layer_tiles[ename][fi], hx, hy, oy, bb["facing_camera_mode"], thresh_r)
                    assert st["exterior"] >= min_px and st["exterior_ratio"] >= min_ratio, (
                        f"{ename} f{fi} q={q_sz} failed exterior check >1.55*S: {st}"
                    )
                    worst_r = min(worst_r, st["exterior_ratio"])
                    mean_r_sample = st["mean_world_r"] / s_max
                size_entry[ename] = {"min_ext_ratio": round(worst_r, 3), "mean_s": round(mean_r_sample, 2)}

            exterior_report[q_sz] = size_entry

        # 8. Verify video & comparison outputs exist and are non-empty
        assert video_path.exists() and video_path.stat().st_size > 50_000
        assert comparison_path.exists() and comparison_path.stat().st_size > 30_000

    return {
        "pack_format": 34,
        "stock_events_preserved": len(stock_events),
        "stock_events_reachable": len(stock_starts),
        "stock_child_files_overridden": 0,
        "apply_after": apply_after,
        "eclipse_layers": len(LAYERS),
        "eclipse_emitters": len(ALL_EMITTERS),
        "unique_pngs": len(exported_pngs),
        "atlas_checks": atlas_checks,
        "impact_frame0": m0,
        "impact_frame1": m1,
        "shock_expansion": (round(shock_early["mean_radius"], 2), round(shock_late["mean_radius"], 2)),
        "shock_erosion_pixels": (shock_early["opaque"], shock_late["opaque"]),
        "wisps_components_mid": wisps_components,
        "exterior_visibility": exterior_report,
        "video_bytes": video_path.stat().st_size,
        "comparison_bytes": comparison_path.stat().st_size,
    }


def print_report(
    pack_path: Path,
    assets_path: Path,
    contact_path: Path,
    impact_path: Path,
    video_path: Path,
    comparison_path: Path,
    timing_log: list[dict],
    summary: dict,
) -> None:
    print("=== MEGA ECLIPSE WIDE BUILD & VALIDATION REPORT ===")
    print(f"Pack:       {pack_path}")
    print(f"Stage 1:    {assets_path}")
    print(f"Stage 2A:   {contact_path}")
    print(f"Stage 2B:   {video_path} ({summary['video_bytes']} bytes, 60fps 1.0x silent)")
    print(f"Stage 3:    {impact_path}")
    print(f"Compare:    {comparison_path} ({summary['comparison_bytes']} bytes, Before Deluxe vs Wide)")
    print()
    print("--- TIMING CHANGES (STOCK vs WIDE, apply_after = 6.30s) ---")
    print("Unchanged stock events (exact original timing):")
    for row in timing_log:
        if row["kind"] == "stock_preserved":
            print(f"  {row['old_time']:5.2f}s  {row['event']}")
    print("  0.00s  event_buildup (creation_event)")
    print("Locally shifted stock explosion events (6.00-6.20 -> split local recovery after 6.25-6.35 impact):")
    for row in timing_log:
        if row["kind"] == "stock_shifted":
            print(f"  {row['old_time']:5.2f}s -> {row['new_time']:5.2f}s ({row['delta']:+.2f}s)  {row['event']:20s}  [{row['reason']}]")
    print(f"Added Eclipse emitters ({summary['eclipse_emitters']} emitters reusing {summary['unique_pngs']} unique flipbook PNGs):")
    for row in timing_log:
        if row["kind"] == "eclipse_added":
            print(
                f"  {row['new_time']:5.2f}s - {row['end_time']:5.2f}s  {row['event']:28s}  "
                f"mode={row['mode']:16s} frames={row['frames']} [{row['reason']}]"
            )
    print()
    print("--- VALIDATION CHECKS (ALL PASSED) ---")
    print(f"  Pack format:                {summary['pack_format']}")
    print(f"  Original bindings kept:     {summary['stock_events_preserved']}/{summary['stock_events_preserved']}")
    print(f"  Original events reachable:  {summary['stock_events_reachable']}/{summary['stock_events_reachable']}")
    print(f"  Original child overridden:  {summary['stock_child_files_overridden']} (100% byte-for-byte untouched)")
    print(f"  Unique flipbook PNGs:       {summary['unique_pngs']} (0 duplicate PNGs across {summary['eclipse_emitters']} emitters)")
    print("  Atlas path mapping:")
    for item in summary["atlas_checks"]:
        print(
            f"    {item['layer']:7s}: JSON '{item['json_ref']}' -> sprite '{item['sprite']}' "
            f"-> PNG '{item['native_png']}' {item['size']} (binary 0|255 alpha)"
        )
    m0, m1 = summary["impact_frame0"], summary["impact_frame1"]
    print(
        f"  Impact 6.25-6.30 (Ink):     ink={m0['ink_ratio']*100:.1f}%, white={m0['white_ratio']*100:.1f}%, "
        f"cov={m0['coverage']*100:.1f}%, hole_px={m0['hole_opaque']}, mean_r={m0['mean_radius']:.1f}px"
    )
    print(
        f"  Impact 6.30-6.35 (White):   white={m1['white_ratio']*100:.1f}%, ink={m1['ink_ratio']*100:.1f}%, "
        f"cov={m1['coverage']*100:.1f}%, hole_px={m1['hole_opaque']}, mean_r={m1['mean_radius']:.1f}px"
    )
    print(
        f"  Split local recovery:       shock mean_r {summary['shock_expansion'][0]} -> {summary['shock_expansion'][1]}px, "
        f"erosion {summary['shock_erosion_pixels'][0]} -> {summary['shock_erosion_pixels'][1]}px; "
        f"wisps separated components={summary['wisps_components_mid']}"
    )
    print("  Exterior visibility unit test (>1.55 * max(1, q.entity_size) vs 1.50*S opaque shell):")
    for q_sz, info in summary["exterior_visibility"].items():
        g1 = info["gather_outer1"]
        imp = info["impact"]
        wsp = info["wisps"]
        shk = info["shock"]
        print(
            f"    q.entity_size={q_sz:<4g}: outer1/2 rim={g1['rim_range_s'][0]:.2f}-{g1['rim_range_s'][1]:.2f}*S "
            f"(ext>={g1['min_ext_ratio']*100:.0f}%), impact={imp['mean_s']:.2f}*S, "
            f"wisps={wsp['mean_s']:.2f}*S, shock={shk['mean_s']:.2f}*S (old Deluxe gather=0% ext)"
        )


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Mega Eclipse Wide additive resource pack & offline previews.")
    parser.add_argument("jar", type=Path, help="Path to Mega Showdown JAR or stock-vfx.zip fixture")
    args = parser.parse_args()

    frames = {layer[0]: [tile(layer[0], n, layer[-1]) for n in range(layer[-1])] for layer in LAYERS}
    from lustre import polish
    from radiance import enrich
    for name, tiles in frames.items():
        for n, im in enumerate(tiles):
            if name != "impact":
                polish(im, name, n, len(tiles))
                enrich(im, name, n, len(tiles))
    assets_path = channel_sheet(frames)
    pack_path, deluxe_root, timing_log = export_pack(args.jar, frames)
    contact_path, impact_path, video_path, comparison_path = generate_previews(args.jar, frames, deluxe_root)
    summary = validate_pack(args.jar, pack_path, video_path, comparison_path)
    print_report(pack_path, assets_path, contact_path, impact_path, video_path, comparison_path, timing_log, summary)


if __name__ == "__main__":
    main()
