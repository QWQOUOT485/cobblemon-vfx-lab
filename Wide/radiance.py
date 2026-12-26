import math
from PIL import Image, ImageChops, ImageDraw

TAU = 2.0 * math.pi
WHITE = (255, 253, 246, 255)
PALE_GOLD = (255, 236, 178, 255)
WARM_GOLD = (236, 188, 110, 255)
ROSE = (255, 174, 206, 255)
HOT_PINK = (248, 88, 166, 255)
VIOLET = (128, 52, 150, 255)
DARK_VIOLET = (64, 22, 86, 255)
_MASKS = {}


def _mask(size, min_r, max_r):
    key = (size, min_r, max_r)
    m = _MASKS.get(key)
    if m is not None:
        return m
    w, h = size
    cx, cy = (w - 1) * 0.5, (h - 1) * 0.5
    r0, r1 = min_r * min_r, max_r * max_r
    buf = bytearray(w * h)
    for y in range(h):
        dy2 = (y - cy) ** 2
        row = y * w
        for x in range(w):
            d2 = (x - cx) ** 2 + dy2
            if r0 <= d2 <= r1:
                buf[row + x] = 255
    m = Image.frombytes("L", (w, h), bytes(buf))
    _MASKS[key] = m
    return m


def _star4(d, x, y, rx, ry, rot, col):
    if rx < 1.0 or ry < 1.0:
        return
    cr, sr = math.cos(rot), math.sin(rot)
    wx, wy = max(0.85, rx * 0.28), max(0.85, ry * 0.28)
    pts = (
        (rx, 0.0), (wx, wy), (0.0, ry), (-wx, wy),
        (-rx, 0.0), (-wx, -wy), (0.0, -ry), (wx, -wy),
    )
    d.polygon([(round(x + lx * cr - ly * sr), round(y + lx * sr + ly * cr)) for lx, ly in pts], fill=col)


def _ribbon(d, spine, w0, w1, col, ox=0.0, oy=0.0):
    n = len(spine)
    if n < 2 or max(w0, w1) < 0.35:
        return
    left, right = [], []
    for i, (x, y) in enumerate(spine):
        u = i / (n - 1)
        x0, y0 = spine[max(0, i - 1)]
        x1, y1 = spine[min(n - 1, i + 1)]
        tx, ty = x1 - x0, y1 - y0
        tl = math.hypot(tx, ty) or 1.0
        nx, ny = -ty / tl, tx / tl
        hw = w0 + (w1 - w0) * (u ** 0.85)
        px, py = x + ox, y + oy
        left.append((round(px + nx * hw), round(py + ny * hw)))
        right.append((round(px - nx * hw), round(py - ny * hw)))
    d.polygon(left + right[::-1], fill=col)


def _lozenge(d, cx, cy, r, a, lr, lw, col, oy=0.0):
    if lr < 1.0 or lw < 0.8:
        return
    ca, sa = math.cos(a), math.sin(a)
    bx, by = cx + r * ca, cy + r * sa + oy
    pts = (
        (round(bx + lr * ca), round(by + lr * sa)),
        (round(bx - lw * sa), round(by + lw * ca)),
        (round(bx - lr * ca), round(by - lr * sa)),
        (round(bx + lw * sa), round(by - lw * ca)),
    )
    d.polygon(pts, fill=col)


def _gather(d, cx, cy, frame, count):
    t = (frame % count) / float(count)
    surge = 0.5 - 0.5 * math.cos(TAU * t)
    base_a = 0.45 - TAU * (t - 0.085 * math.sin(TAU * t))
    comets = (
        (base_a, 45.6 + 0.8 * math.sin(TAU * t + 0.4), 1.55 + 0.45 * surge, 1.00, 10.2 + 1.2 * surge, 5.9, True),
        (base_a + math.pi + 0.34, 45.0 - 0.7 * math.cos(TAU * t), 1.15 + 0.35 * surge, 0.78, 8.2 + 0.9 * surge, 5.2, False),
    )
    for ha, hr, span, ws, rx, ry, pri in comets:
        spine = []
        for i in range(16):
            s = i / 15.0
            a = ha + s * span
            rr = hr + (1.5 if pri else -1.1) * math.sin(s * math.pi) - (0.75 if pri else 1.2) * s
            spine.append((cx + rr * math.cos(a), cy + rr * math.sin(a)))
        _ribbon(d, spine, 3.3 * ws, 0.45, DARK_VIOLET, 0.0, 1.3)
        _ribbon(d, spine, 2.5 * ws, 0.30, ROSE if pri else HOT_PINK, 0.0, 0.35)
        _ribbon(d, spine[3:14], 1.5 * ws, 0.25, HOT_PINK if pri else ROSE, 0.0, 0.8)
        _ribbon(d, spine[:12], 1.75 * ws, 0.25, PALE_GOLD)
        _ribbon(d, spine[:6], 1.0 * ws, 0.20, WHITE)
        hx, hy = spine[0]
        rot = ha + math.pi * 0.5
        _star4(d, hx, hy + 1.1, rx + 1.2, ry + 1.1, rot, DARK_VIOLET)
        _star4(d, hx, hy, rx, ry, rot, PALE_GOLD if pri else ROSE)
        _star4(d, hx, hy, rx * 0.66, ry * 0.66, rot, WHITE)
    glints = ((0, 0.42, 2.1, 0.00, False), (0, 0.94, -2.5, 0.31, True), (0, 1.48, 1.3, 0.64, False),
              (1, 0.48, -2.0, 0.19, True), (1, 1.06, 2.3, 0.53, False))
    for pi, lag, roff, ph, rose in glints:
        pulse = 0.5 + 0.5 * math.sin(TAU * (t * 2.0 + ph))
        if pulse < 0.20:
            continue
        ga = comets[pi][0] + lag + 0.08 * surge
        gr = max(41.0, min(51.5, comets[pi][1] + roff))
        gx, gy = cx + gr * math.cos(ga), cy + gr * math.sin(ga)
        sz = 1.8 + 1.8 * pulse
        _star4(d, gx, gy + 0.9, sz + 0.8, sz + 0.8, 0.0, DARK_VIOLET)
        _star4(d, gx, gy, sz, sz, 0.0, HOT_PINK if rose else PALE_GOLD)
        _star4(d, gx, gy, sz * 0.48, sz * 0.48, 0.0, WHITE)


def _seal(d, cx, cy, frame, count):
    t = frame / float(max(count - 1, 1))
    if t > 0.95:
        return
    for i in range(6):
        st = i * 0.032
        a0 = -math.pi * 0.5 + i * (TAU / 6.0) + 0.20 * t
        ta = a0 + math.pi / 6.0
        for ts, te, r0, r1, col in (
            (st + 0.01, 0.68, 27.5, 34.5, PALE_GOLD if i % 2 == 0 else HOT_PINK),
            (st + 0.13, 0.88, 45.5, 54.5, HOT_PINK if i % 2 == 0 else PALE_GOLD),
        ):
            if ts < t < te:
                u = (t - ts) / (te - ts)
                grow = min(1.0, u / 0.28)
                drift = max(0.0, (u - 0.68) / 0.32)
                ra = r0 + 6.0 * drift
                rb = min(60.5, ra + (r1 - r0) * grow * (1.0 - 0.55 * drift))
                if rb - ra >= 1.8:
                    pts = [(cx + ra * math.cos(ta), cy + ra * math.sin(ta)),
                           (cx + rb * math.cos(ta), cy + rb * math.sin(ta))]
                    _ribbon(d, pts, 1.6, 1.3, DARK_VIOLET, 0.0, 1.0)
                    _ribbon(d, pts, 1.0, 0.8, col)
                    _lozenge(d, cx, cy, rb, ta, 1.6, 1.1, WHITE)
        u = (t - st) / (0.88 - st)
        if u <= 0.0 or u >= 1.0:
            continue
        a = a0
        if u < 0.36:
            ease = 1.0 - (1.0 - u / 0.36) ** 2
            r, sc, brk = 26.5 + 24.5 * ease, 0.45 + 0.55 * ease, 0.0
        elif u <= 0.72:
            r, sc, brk = 51.0 + 1.4 * math.sin((u - 0.36) * 8.0), 1.0, 0.0
        else:
            brk = (u - 0.72) / 0.28
            r, sc = 51.0 + 8.5 * (brk ** 1.4), max(0.0, 1.0 - 0.92 * brk)
            a += 0.11 * brk * (1.0 if i % 2 == 0 else -1.0)
        lr, lw = 6.8 * sc, 3.6 * sc
        gold = i % 2 == 0
        _lozenge(d, cx, cy, r, a, lr + 1.1, lw + 1.0, DARK_VIOLET, 1.2)
        _lozenge(d, cx, cy, r, a, lr, lw, WARM_GOLD if gold else VIOLET)
        _lozenge(d, cx, cy, r + 0.4, a, lr * 0.74, lw * 0.70, PALE_GOLD if gold else HOT_PINK)
        _lozenge(d, cx, cy, r + 0.6, a, lr * 0.40, lw * 0.34, WHITE if gold else PALE_GOLD)
        if brk > 0.12 and r + lr + 2.5 <= 60.5:
            _lozenge(d, cx, cy, r + lr + 2.2 * brk, a, 2.0 * (1.0 - brk), 1.2 * (1.0 - brk), WHITE)


def _halo(d, cx, cy, frame, count):
    t = frame / float(max(count - 1, 1))
    onset = 0.38 + 0.62 * min(1.0, t / 0.18)
    end_f = 1.0 if t < 0.84 else max(0.0, (1.0 - t) / 0.16)
    if end_f <= 0.02:
        return
    inward = (0.5 - 0.5 * math.cos(TAU * 2.0 * t)) ** 1.4
    pull = 5.2 * inward + 3.2 * t
    rot = -0.42 * t

    def crown(rb, rlen, a, sp, col, oy=0.0):
        pts = (
            (rb, a - 0.21 * sp), (rb + rlen * 0.62, a - 0.14 * sp),
            (rb + rlen * 0.28, a - 0.07 * sp), (rb + rlen, a),
            (rb + rlen * 0.28, a + 0.07 * sp), (rb + rlen * 0.62, a + 0.14 * sp),
            (rb, a + 0.21 * sp), (rb - 1.4, a),
        )
        d.polygon([(round(cx + rr * math.cos(aa)), round(cy + rr * math.sin(aa) + oy)) for rr, aa in pts], fill=col)

    for i in range(8):
        a = -math.pi * 0.5 + i * (TAU / 8.0) + rot
        if i % 2 == 0:
            rb = 47.0 - pull
            rl = (13.4 - 1.4 * inward) * onset * end_f
            crown(rb - 0.7, rl + 1.2, a, 1.08, DARK_VIOLET, 1.3)
            crown(rb, rl, a, 1.00, WARM_GOLD)
            crown(rb + 1.0, rl * 0.80, a, 0.78, PALE_GOLD)
            _lozenge(d, cx, cy, rb + rl * 0.48, a, rl * 0.44, 1.45, WHITE if inward > 0.35 else PALE_GOLD)
            _lozenge(d, cx, cy, rb + 2.0, a, 2.2 * end_f, 1.7 * end_f, HOT_PINK)
            _lozenge(d, cx, cy, rb + 2.0, a, 1.0 * end_f, 0.9 * end_f, WHITE)
        else:
            rb = 48.8 - pull * 0.85
            rl = (9.2 - 1.0 * inward) * onset * end_f
            _lozenge(d, cx, cy, rb + rl * 0.48, a, rl * 0.56 + 1.0, 2.8 * end_f + 0.9, DARK_VIOLET, 1.2)
            _lozenge(d, cx, cy, rb + rl * 0.48, a, rl * 0.54, 2.5 * end_f, WARM_GOLD)
            _lozenge(d, cx, cy, rb + rl * 0.50, a, rl * 0.38, 1.5 * end_f, PALE_GOLD)
            if rb + rl + 2.2 <= 60.5:
                _lozenge(d, cx, cy, rb + rl + 1.8, a, 1.7 * end_f, 1.5 * end_f, HOT_PINK)
                _lozenge(d, cx, cy, rb + rl + 1.8, a, 0.9 * end_f, 0.9 * end_f, WHITE)


def _shock(d, cx, cy, frame, count):
    t = frame / float(max(count - 1, 1))
    if 0.12 <= t <= 0.96:
        u = (t - 0.12) / 0.84
        r_echo = 25.0 + 35.5 * (1.0 - (1.0 - u) ** 2.1)
        sweep_a = -0.7 + 1.35 * TAU * u
        erode = max(0.0, (u - 0.46) / 0.54)
        thick = max(0.65, 2.25 * (1.0 - 0.65 * erode))
        segs = ((0.05, 0.72), (1.02, 0.58), (1.88, 0.80), (2.96, 0.62), (3.85, 0.76), (4.92, 0.55))
        for si, (a0, span) in enumerate(segs):
            es = min(1.0, erode * (1.0 + 0.20 * (si % 3)))
            if 1.0 - 0.86 * es < 0.14:
                continue
            sa0 = a0 + 0.24 * u + span * 0.56 * es
            sa1 = a0 + 0.24 * u + span * (1.0 - 0.30 * es)
            mid = (sa0 + sa1) * 0.5
            sw = max(0.0, 1.0 - abs((mid - sweep_a + math.pi) % TAU - math.pi) / 1.15)
            spine = [(cx + r_echo * math.cos(sa1 + (sa0 - sa1) * i / 7.0),
                      cy + r_echo * math.sin(sa1 + (sa0 - sa1) * i / 7.0)) for i in range(8)]
            _ribbon(d, spine, thick + 0.8, thick * 0.45, DARK_VIOLET, 0.0, 1.1)
            col = WHITE if sw > 0.68 else (PALE_GOLD if sw > 0.25 else HOT_PINK)
            _ribbon(d, spine, thick, thick * 0.35, col)
            if sw > 0.40:
                _ribbon(d, spine[:5], thick * 0.55, 0.25, WHITE)
    cohorts = (
        (0.00, 0.56, 26.0, 60.5, (0.30, 1.85, 3.45, 5.05), PALE_GOLD, WHITE, 8.2),
        (0.16, 0.64, 25.0, 60.0, (0.98, 2.55, 4.18, 5.72), HOT_PINK, PALE_GOLD, 6.6),
        (0.30, 0.64, 26.0, 58.0, (1.45, 3.05, 4.65, 6.12), ROSE, PALE_GOLD, 5.2),
    )
    for t0, dur, r0, r1, angs, c_body, c_tip, mlen in cohorts:
        for k, ang in enumerate(angs):
            su = (t - (t0 + k * 0.025)) / dur
            if su <= 0.0 or su >= 1.0:
                continue
            rt = r0 + (r1 - r0) * (1.0 - (1.0 - su) ** 1.7)
            slen = mlen * math.sin(su * math.pi) * (1.0 - 0.35 * su)
            if slen < 1.5:
                continue
            rb = max(23.5, rt - slen)
            ca, sa = math.cos(ang), math.sin(ang)
            pts = [(cx + rt * ca, cy + rt * sa), (cx + rb * ca, cy + rb * sa)]
            _ribbon(d, pts, 1.75, 0.35, DARK_VIOLET, 0.0, 1.0)
            _ribbon(d, pts, 1.25, 0.20, c_body)
            mid_r = rt - slen * 0.45
            _ribbon(d, [pts[0], (cx + mid_r * ca, cy + mid_r * sa)], 0.85, 0.20, c_tip)


def _wisps(d, cx, cy, frame, count):
    t = frame / float(max(count - 1, 1))
    stars = (
        (0.00, 0.72, 44.5, +0.82, -1.02, True),
        (0.05, 0.74, 45.5, math.pi - 0.78, math.pi + 1.06, False),
        (0.13, 0.72, 50.5, +0.66, -1.14, False),
        (0.18, 0.72, 51.0, math.pi - 0.68, math.pi + 1.12, True),
        (0.26, 0.68, 46.5, +0.50, -0.96, True),
        (0.30, 0.66, 47.5, math.pi - 0.52, math.pi + 0.98, False),
    )
    for t0, dur, r0, a0, a1, gold in stars:
        u = (t - t0) / dur
        if u <= 0.0 or u >= 1.0:
            continue
        thin = math.sin(u * math.pi) * (1.0 - 0.42 * u)
        span = 0.44 * (0.45 + 0.55 * math.sin(u * math.pi))
        q_end = max(0.0, u - span)
        spine = []
        for i in range(12):
            q = u + (q_end - u) * (i / 11.0)
            qa = a0 + (a1 - a0) * (1.0 - (1.0 - q) ** 1.45)
            qr = r0 + 8.5 * (q ** 1.6) + 1.6 * math.sin(q * math.pi)
            spine.append((cx + qr * math.cos(qa), cy + qr * math.sin(qa)))
        w = 2.6 * thin
        _ribbon(d, spine, w + 0.9, 0.35, DARK_VIOLET, 0.0, 1.2)
        _ribbon(d, spine, w, 0.25, WARM_GOLD if gold else HOT_PINK)
        _ribbon(d, spine[:9], w * 0.72, 0.20, PALE_GOLD if gold else ROSE)
        _ribbon(d, spine[:5], w * 0.42, 0.15, WHITE)
        if thin > 0.20:
            hx, hy = spine[0]
            hs = 1.6 + 3.4 * thin
            _star4(d, hx, hy + 0.9, hs + 0.9, hs * 0.8 + 0.8, 0.0, DARK_VIOLET)
            _star4(d, hx, hy, hs, hs * 0.8, 0.0, PALE_GOLD if gold else ROSE)
            _star4(d, hx, hy, hs * 0.50, hs * 0.46, 0.0, WHITE)


_LAYERS = {
    "gather": (_gather, 39.0),
    "seal": (_seal, 23.0),
    "halo": (_halo, 23.0),
    "shock": (_shock, 23.0),
    "wisps": (_wisps, 39.0),
}


def enrich(im, name, frame, count):
    if name == "impact" or name not in _LAYERS:
        return im
    fn, min_r = _LAYERS[name]
    w, h = im.size
    cx, cy = (w - 1) * 0.5, (h - 1) * 0.5
    ov = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(ov, "RGBA")
    fn(d, cx, cy, frame, max(int(count), 1))
    mask = _mask((w, h), min_r, 62.0)
    free = im.getchannel("A").point(lambda a: 0 if a > 0 else 255)
    alpha = ImageChops.darker(ImageChops.darker(ov.getchannel("A"), mask), free)
    ov.putalpha(alpha.point(lambda a: 255 if a >= 128 else 0))
    im.alpha_composite(ov)
    return im
