import math

IVORY = (255, 252, 242, 255)
GOLD = ((255, 232, 178, 255), (244, 206, 134, 255), (224, 172, 114, 255))
BLUSH = ((255, 224, 234, 255), (246, 174, 198, 255), (214, 132, 166, 255))
CFG = {
    "gather": (1.0, 0.00, 2.0, (0.0, 2.08, 4.32), (0.60, 0.46, 0.38)),
    "seal":   (1.0, 0.35, 1.4, (0.0, 2.22, 4.18), (0.54, 0.42, 0.34)),
    "halo":   (-1.0, 0.85, -2.0, (0.0, 2.38, 4.62), (0.58, 0.42, 0.34)),
    "shock":  (1.0, 1.15, 1.6, (0.0, 1.96, 4.28), (0.56, 0.44, 0.36)),
    "wisps":  (1.0, 0.55, 2.0, (0.0, 2.18, 4.45), (0.64, 0.50, 0.42)),
}
SLOTS = (0.05, 2.12, 4.30, 0.42, 2.48, 4.66)
TAU = 2.0 * math.pi


def _adiff(a, b):
    return (a - b + math.pi) % TAU - math.pi


def polish(im, name, frame, count):
    if name == "impact":
        return im
    w, h = im.size
    px = im.load()
    cx, cy = (w - 1) * 0.5, (h - 1) * 0.5
    hard_r = 38.0 if name == "gather" else (36.0 if name == "wisps" else 0.0)
    orig, vis = bytearray(w * h), 0
    for y in range(h):
        row = y * w
        for x in range(w):
            if px[x, y][3] > 0:
                orig[row + x] = 1
                vis += 1
    if vis < 32:
        return im
    B = 72
    sec_out, sec_in, sec_cnt, sec_pt = [0.0] * B, [999.0] * B, [0] * B, [None] * B
    rs, edges = [], []
    for y in range(h):
        row, dy = y * w, y - cy
        for x in range(w):
            if not orig[row + x]:
                continue
            dx = x - cx
            r = math.hypot(dx, dy)
            if r < hard_r:
                continue
            rs.append(r)
            ang = math.atan2(dy, dx)
            b = int(((ang + math.pi) / TAU) * B) % B
            sec_cnt[b] += 1
            sec_out[b] = max(sec_out[b], r)
            sec_in[b] = min(sec_in[b], r)
            c = px[x, y]
            sc = r * 2.0 + (c[0] + c[1] + c[2]) * 0.01
            if sec_pt[b] is None or sc > sec_pt[b][0]:
                sec_pt[b] = (sc, x, y, r, ang)
            ox, oy, bnr = -1, -1, -1.0
            for mx, my in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                if 1 <= mx < w - 1 and 1 <= my < h - 1 and not orig[my * w + mx]:
                    nr = math.hypot(mx - cx, my - cy)
                    if nr > bnr:
                        bnr, ox, oy = nr, mx, my
            if ox >= 0:
                edges.append((x, y, r, ang, ox, oy, bnr))
    if len(rs) < 18:
        return im
    rs.sort()
    r_in, r_med = rs[int(len(rs) * 0.06)], rs[len(rs) // 2]
    min_r = hard_r if hard_r > 0.0 else max(4.0, r_in - 0.5)
    max_r = min(cx, cy) - 1.0
    lo, target, hi = max(8, int(vis * 0.12)), max(10, int(vis * 0.165)), max(12, int(vis * 0.215))
    added, n_add = bytearray(w * h), 0

    def put(x, y, col, force=False, cap=hi):
        nonlocal n_add
        ix, iy = int(round(x)), int(round(y))
        if ix < 1 or ix >= w - 1 or iy < 1 or iy >= h - 1:
            return False
        idx = iy * w + ix
        if orig[idx] or math.hypot(ix - cx, iy - cy) < min_r:
            return False
        if added[idx]:
            if force:
                px[ix, iy] = col
            return True
        if n_add >= cap:
            return False
        added[idx], n_add, px[ix, iy] = 1, n_add + 1, col
        return True

    def gild(x, y, col, k):
        r0, g0, b0, a0 = px[x, y]
        if a0:
            u = 1.0 - k
            px[x, y] = (int(r0 * u + col[0] * k), int(g0 * u + col[1] * k), int(b0 * u + col[2] * k), a0)

    def arc_rad(a):
        b0 = int(((a + math.pi) / TAU) * B) % B
        for d in (0, 1, -1, 2, -2):
            bb = (b0 + d) % B
            if sec_cnt[bb]:
                return sec_out[bb], sec_in[bb], sec_pt[bb]
        return 0.0, 0.0, None

    t = (frame % max(count, 1)) / float(max(count, 1))
    spin, p0, rate, groups, gw = CFG.get(name, CFG["halo"])
    base = p0 + rate * math.pi * t
    pop = [b for b in range(B) if sec_cnt[b]]
    ng = min(6, 3 + int(target > 40) + int(target > 130) + int(target > 300 and math.sin(TAU * t + 0.5) > -0.2))
    gcap, gpos = (int(target * 0.65) if target >= 50 else hi), []
    for k in range(ng):
        ga = base + SLOTS[k] + spin * 0.14 * math.sin(TAU * t + k * 1.7)
        pt, bd = None, 99.0
        for bb in pop:
            cp = sec_pt[bb]
            da = abs(_adiff(cp[4], ga))
            if da < bd and all((cp[1] - qx) ** 2 + (cp[2] - qy) ** 2 >= 81.0 for qx, qy in gpos):
                bd, pt = da, cp
        if pt is None:
            continue
        rg = min(max_r - 2.0, max(min_r + 1.5, pt[3] + (1.4 if k % 2 == 0 else 0.8)))
        gx, gy = cx + math.cos(pt[4]) * rg, cy + math.sin(pt[4]) * rg
        pulse = 0.5 + 0.5 * math.sin(TAU * (t + k * 0.19))
        arm = 2 if (target < 48 or pulse < 0.42) else (4 if (target > 340 and k < 2 and pulse > 0.72) else 3)
        if n_add + 4 * arm + 1 > hi:
            arm = 1
        if n_add + 5 > hi:
            break
        gpos.append((pt[1], pt[2]))
        pal = BLUSH if k % 3 == 2 else GOLD
        ix, iy = int(round(gx)), int(round(gy))
        if 1 <= ix < w - 1 and 1 <= iy < h - 1 and orig[iy * w + ix]:
            gild(ix, iy, IVORY, 0.92)
        else:
            put(ix, iy, IVORY, True, hi)
        for d in range(1, arm + 1):
            sc = pal[min(d - 1, 2)]
            for dx, dy in ((d, 0), (-d, 0), (0, d), (0, -d)):
                put(gx + dx, gy + dy, sc, True, hi)
        tlen = 3 if target < 40 else (5 if target < 130 else (7 if target < 320 else 9))
        for s in range(1, tlen + 1):
            if s > tlen * 0.65 and s % 2 == 1:
                continue
            tc = GOLD[0] if s <= 2 else (GOLD[1] if s <= tlen * 0.6 else (BLUSH[1] if k % 3 == 2 else GOLD[2]))
            if name == "wisps":
                tx, ty = gx - spin * s * 0.42 + 0.35 * math.sin(s * 0.9 + k), gy - s * 0.92
            else:
                ta = pt[4] - spin * (s * 1.15 / max(rg, 12.0))
                tr = max(min_r + 0.5, rg - s * (0.22 if name in ("seal", "shock") else 0.06))
                tx, ty = cx + math.cos(ta) * tr, cy + math.sin(ta) * tr
            put(tx, ty, tc, cap=gcap)
    rim_cap, rim_th = int(target * 0.72), (0.62 if target < 80 else (0.48 if target < 220 else 0.30))
    for x, y, r, ang, ox, oy, nr in edges:
        bw, sda = 0.0, 0.0
        for goff, g_w in zip(groups, gw):
            da = _adiff(ang, base + goff)
            if abs(da) < g_w and 1.0 - abs(da) / g_w > bw:
                bw, sda = 1.0 - abs(da) / g_w, da / g_w
        if bw > 0.0:
            pal = GOLD if (sda * spin) >= 0.0 else BLUSH
            col = pal[0] if bw > 0.58 else pal[1]
            gild(x, y, col, 0.32 + 0.48 * bw)
            if bw > rim_th and n_add < rim_cap and (nr >= r or name == "gather"):
                put(ox, oy, col, cap=rim_cap)

    def ripple(mul, dr, dash, bbias, inner, cap):
        for gi, (goff, g_w) in enumerate(zip(groups, gw)):
            span = g_w * mul
            steps = max(4, int(2.0 * span * max(r_med, 14.0)))
            for i in range(steps + 1):
                u = -1.0 + 2.0 * i / steps
                if (abs(u) > 0.74 and i % 2) or (dash and (i + gi * 2) % dash == 0):
                    continue
                a = base + goff + u * span
                ro, ri, _ = arc_rad(a)
                if ro <= 0.0:
                    continue
                sw = math.sin((u + 1.0) * 0.5 * math.pi)
                rr = (ri - dr - 0.35 * sw) if inner else (ro + dr + 0.55 * sw)
                if not inner and rr > max_r:
                    rr = ri - 1.6
                if rr < min_r + 0.5 or rr > max_r:
                    continue
                lead = (u * spin) > (0.25 if bbias else -0.1)
                pal = GOLD if lead else BLUSH
                col = pal[2] if abs(u) > 0.72 else (pal[0] if sw > 0.65 else pal[1])
                put(cx + math.cos(a) * rr, cy + math.sin(a) * rr, col, cap=cap)

    if name == "wisps":
        wlen = 4 + (2 if target > 120 else 0)
        used = []
        for bb in pop:
            pt = sec_pt[bb]
            if any((pt[1] - qx) ** 2 + (pt[2] - qy) ** 2 < 49.0 for qx, qy in used):
                continue
            if any(abs(_adiff(pt[4], base + g)) < w0 for g, w0 in zip(groups, gw)) or n_add < lo:
                used.append((pt[1], pt[2]))
                pal = GOLD if len(used) % 2 else BLUSH
                for s in range(1, wlen + 1):
                    if s == wlen and len(used) % 3 == 0:
                        continue
                    put(pt[1] - spin * s * 0.35 + 0.3 * math.sin(s), pt[2] - s * 0.9, pal[min(s // 2, 2)], cap=target)
    else:
        ripple(0.95, 1.8, 0, False, False, target)
        if n_add < target and target >= 45:
            ripple(0.78, 3.6, 3, True, False, target)
        if name == "gather" or n_add < lo:
            ripple(0.72, 1.8, 4, True, True, target)
    nf = 3 if target < 60 else (5 if target < 220 else 7)
    for ci, goff in enumerate(groups):
        ca = base + goff - spin * (0.16 + 0.14 * ci)
        ro, _, _ = arc_rad(ca)
        if ro <= 0.0:
            continue
        for fi in range(nf):
            ph = math.sin(TAU * (t * 2.0 + ci * 0.33 + fi * 0.21))
            if ph < -0.1:
                continue
            fa = ca + (fi - nf * 0.5) * 0.095 + 0.04 * math.sin(fi * 2.3 + ci)
            fr = min(max_r, max(min_r + 0.6, ro + 2.3 + ((fi * 1.37 + ci * 0.9) % 3.8)))
            fx, fy = cx + math.cos(fa) * fr, cy + math.sin(fa) * fr
            fc = (IVORY if ph > 0.72 else GOLD[0]) if (fi + ci) % 2 == 0 else (BLUSH[0] if ph > 0.65 else BLUSH[1])
            put(fx, fy, fc, cap=hi)
            if ph > 0.62 and n_add < hi:
                put(fx + (fi % 2), fy - (1 - fi % 2), GOLD[1] if (fi + ci) % 2 == 0 else BLUSH[2], cap=hi)
    if n_add < lo and name != "wisps":
        ripple(1.18, 2.7, 2, True, False, lo + 8)
        if n_add < lo:
            ripple(1.05, 4.9, 3, False, False, lo + 8)
    return im
