import bisect, sys
from pathlib import Path
from PIL import Image
import imageio_ffmpeg

FPS = 60
OFFSETS = (-9800, -5900, -2300, 0, 200, 1150)

def main():
    if len(sys.argv) != 6:
        raise SystemExit("Usage: review.py framesdir startMs peakMs endMs outdir")
    fdir, out_dir = Path(sys.argv[1]), Path(sys.argv[5])
    start, peak, end = map(float, sys.argv[2:5])
    if end < start:
        raise SystemExit("endMs < startMs")
    out_dir.mkdir(parents=True, exist_ok=True)
    frames = sorted(((int(p.stem), p) for p in fdir.glob("*.png") if p.stem.isdigit()))
    if not frames:
        raise SystemExit("No epoch-ms PNG frames")
    t0 = frames[0][0]
    times = [ts - t0 for ts, _ in frames]
    paths = [p for _, p in frames]
    last = [None, None]

    def nearest(t):
        i = bisect.bisect_left(times, t)
        if i <= 0: return 0
        if i >= len(times): return len(times) - 1
        return i - 1 if t - times[i - 1] <= times[i] - t else i

    def rgb(i):
        if last[0] != i:
            with Image.open(paths[i]) as im:
                last[:] = [i, im.convert("RGB").tobytes()]
        return last[1]

    with Image.open(paths[0]) as im:
        size = im.size

    def encode(name, a, b, slow=1):
        out = out_dir / name
        n = max(1, round((b - a) * slow * FPS / 1000))
        step = 1000.0 / (FPS * slow)
        idxs = [nearest(a + k * step) for k in range(n)]
        w = imageio_ffmpeg.write_frames(
            str(out), size, pix_fmt_in="rgb24", pix_fmt_out="yuv420p",
            fps=FPS, codec="libx264", macro_block_size=1, quality=9,
            output_params=["-movflags", "+faststart", "-an"],
        )
        try:
            w.send(None)
            for i in idxs:
                w.send(rgb(i))
        finally:
            w.close()
        print(f"{out}: {n}f {n/FPS:.2f}s req=[{a:.0f},{b:.0f}]ms act=[{times[idxs[0]]},{times[idxs[-1]]}]ms uniq={len(set(idxs))}")

    encode("Evolution.mp4", start, end)
    encode("Impact-8x.mp4", peak - 350, peak + 700, 8)
    sheet, hits = Image.new("RGB", (960, 810)), []
    offsets = (-4250, -2650, -650, 0, 240, 1100) if peak - start < 6000 else OFFSETS
    for k, off in enumerate(offsets):
        i = nearest(peak + off)
        hits.append(f"{peak+off:.0f}->{times[i]}")
        with Image.open(paths[i]) as im:
            sheet.paste(im.convert("RGB").resize((480, 270), Image.Resampling.LANCZOS), ((k % 2) * 480, (k // 2) * 270))
    rev = out_dir / "Review.png"
    sheet.save(rev)
    print(f"{rev}: 2x3 480x270 t0={t0} [{', '.join(hits)}]ms")

if __name__ == "__main__":
    main()
