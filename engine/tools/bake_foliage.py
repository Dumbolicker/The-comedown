# Bakes leaf cards for the trees and bushes from ambientCG leaf scans (CC0): each card is a leafy twig composed from
# the scanned leaves, at 512 px, as two files like the other materials:
#   <name>_albedo.jpg  colour (with the leaf colours spread into the see-through parts, so mipmaps don't fringe)
#   <name>_nrh.jpg     R, G: OpenGL-style normal x, y; B: opacity (cards have a fixed roughness)
# Usage: python3 -I bake_foliage.py SRC OUT   (SRC holds one extracted folder per set, named by its id)
import sys, os, math, random
import numpy as np
from PIL import Image, ImageDraw

src, out = sys.argv[1], sys.argv[2]
N, W = 512, 1024  # output size; composed at twice that and filtered down


def load(aid):
    d = os.path.join(src, aid)
    f = lambda m: os.path.join(d, f"{aid}_1K-JPG_{m}.jpg")
    col = np.asarray(Image.open(f("Color")).convert("RGB"), np.float32) / 255.0
    op = np.asarray(Image.open(f("Opacity")).convert("L"), np.float32) / 255.0
    nrm = np.asarray(Image.open(f("NormalGL")).convert("RGB"), np.float32) / 255.0
    return col, op, nrm


def components(mask):
    """4-connected components of a boolean image: a list of (y0, x0, y1, x1, area)."""
    h, w = mask.shape
    seen = np.zeros_like(mask, dtype=bool)
    out = []
    for y in range(h):
        for x in range(w):
            if mask[y, x] and not seen[y, x]:
                stack = [(y, x)]
                seen[y, x] = True
                y0, x0, y1, x1, area = y, x, y, x, 0
                while stack:
                    cy, cx = stack.pop()
                    area += 1
                    y0, x0, y1, x1 = min(y0, cy), min(x0, cx), max(y1, cy), max(x1, cx)
                    for ny, nx in ((cy + 1, cx), (cy - 1, cx), (cy, cx + 1), (cy, cx - 1)):
                        if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                            seen[ny, nx] = True
                            stack.append((ny, nx))
                out.append((y0, x0, y1, x1, area))
    return out


def pieces(aid, min_area=200):
    """Each scanned leaf as RGBA colour plus normal, cropped to its bounds, stem down, with its stem point."""
    col, op, nrm = load(aid)
    k = 4
    small = op[::k, ::k] > 0.5
    found = []
    for y0, x0, y1, x1, area in components(small):
        if area * k * k < min_area:
            continue
        y0, x0 = max(0, y0 * k - 6), max(0, x0 * k - 6)
        y1, x1 = min(op.shape[0], (y1 + 1) * k + 6), min(op.shape[1], (x1 + 1) * k + 6)
        a = op[y0:y1, x0:x1]
        found.append((col[y0:y1, x0:x1], a, nrm[y0:y1, x0:x1]))
    return found


class Card:
    def __init__(self):
        self.col = np.zeros((W, W, 3), np.float32)
        self.a = np.zeros((W, W), np.float32)
        self.n = np.zeros((W, W, 2), np.float32)  # normal x, y (y up)

    def put(self, layer_col, layer_a, layer_n):
        a = layer_a[..., None]
        self.col = layer_col * a + self.col * (1 - a)
        self.n = layer_n * a + self.n * (1 - a)
        self.a = layer_a + self.a * (1 - layer_a)

    def leaf(self, piece, at, angle, length, squash=1.0, mirror=False, tint=(1, 1, 1)):
        """Places a leaf with its stem end at `at` (x, y in card pixels, y down), pointing `angle` radians
        counter-clockwise from straight up, `length` pixels long."""
        col, a, nrm = piece
        h, w = a.shape
        stem = (w * 0.5, h - 4.0)  # scans stand upright with the stem at the bottom
        s = length / h
        c, sn = math.cos(angle), math.sin(angle)
        # card pixel -> leaf pixel: undo the translation, rotation (y down, so the sign flips) and scale
        mx = -1.0 if mirror else 1.0
        # forward map: leaf (u, v) relative to the stem -> card: R * S * (u * mx, v)
        # with R rotating counter-clockwise on screen (y down): [c, s; -s, c]
        sx, sy = s * squash, s
        fwd = np.array([[c * sx * mx, sn * sy], [-sn * sx * mx, c * sy]])
        inv = np.linalg.inv(fwd)
        # PIL affine takes (a, b, c, d, e, f) with source = (a*x + b*y + c, d*x + e*y + f) for card pixel (x, y)
        ox, oy = at
        coeffs = (inv[0, 0], inv[0, 1], stem[0] - inv[0, 0] * ox - inv[0, 1] * oy, inv[1, 0], inv[1, 1], stem[1] - inv[1, 0] * ox - inv[1, 1] * oy)

        def warp(chan):
            img = Image.fromarray(chan.astype(np.float32), mode="F")
            return np.asarray(img.transform((W, W), Image.AFFINE, coeffs, resample=Image.BILINEAR, fillcolor=0.0), np.float32)

        # colours and normals are warped premultiplied by coverage, so the scan's background doesn't fringe the edges
        la = np.clip(warp(a), 0, 1)
        inv_a = 1.0 / np.maximum(la, 1e-3)
        lc = np.stack([warp(col[..., i] * a * tint[i]) * inv_a for i in range(3)], -1)
        nx, ny = nrm[..., 0] * 2 - 1, nrm[..., 1] * 2 - 1
        nx = nx * mx
        # the image rotates counter-clockwise by `angle` on screen; with y up that's also counter-clockwise
        rx, ry = c * nx - sn * ny, sn * nx + c * ny
        ln = np.stack([warp(rx * a) * inv_a, warp(ry * a) * inv_a], -1)
        self.put(np.clip(lc, 0, 1), la, ln)

    def twig(self, pts, w0, w1, colour):
        img = Image.new("F", (W, W), 0.0)
        d = ImageDraw.Draw(img)
        for i in range(len(pts) - 1):
            t = i / max(1, len(pts) - 2)
            wd = w0 + (w1 - w0) * t
            d.line([pts[i], pts[i + 1]], fill=1.0, width=max(1, int(round(wd))))
            r = wd * 0.5
            d.ellipse([pts[i + 1][0] - r, pts[i + 1][1] - r, pts[i + 1][0] + r, pts[i + 1][1] + r], fill=1.0)
        a = np.asarray(img, np.float32)
        col = np.ones((W, W, 3), np.float32) * np.array(colour, np.float32)
        self.put(col, a, np.zeros((W, W, 2), np.float32))

    def save(self, name, rough_note=""):
        # spread colours into the see-through parts (repeated blurs, keeping the known texels) so filtering and
        # mipmaps see leaf colour at the edges rather than black
        a = self.a
        known = a > 0.02
        colour = np.clip(np.where(known[..., None], self.col / np.maximum(a[..., None], 1e-3), 0), 0, 1)
        k = known.astype(np.float32)
        for _ in range(64):
            acc, w = np.zeros_like(colour), np.zeros_like(k)
            for shift in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                acc += np.roll(colour * k[..., None], shift, (0, 1))
                w += np.roll(k, shift, (0, 1))
            new = (k == 0) & (w > 0)
            if not new.any():
                break
            colour[new] = acc[new] / w[new][..., None]
            k[new] = 1.0
        colour[k == 0] = colour[known].mean(0)
        img = Image.fromarray((np.clip(colour, 0, 1) * 255 + 0.5).astype(np.uint8)).resize((N, N), Image.LANCZOS)
        img.save(os.path.join(out, f"{name}_albedo.jpg"), quality=86, subsampling=0, optimize=True)
        n = self.n / np.maximum(self.a[..., None], 1e-3)
        n = np.where(known[..., None], n, 0)
        rg = (np.clip(n * 0.5 + 0.5, 0, 1) * 255 + 0.5).astype(np.uint8)
        b = (np.clip(self.a, 0, 1) * 255 + 0.5).astype(np.uint8)
        nrh = Image.fromarray(np.dstack([rg, b])).resize((N, N), Image.LANCZOS)
        nrh.save(os.path.join(out, f"{name}_nrh.jpg"), quality=90, subsampling=0, optimize=True)
        cover = float((np.asarray(nrh)[..., 2] > 127).mean())
        print(name, f"{cover:.0%} covered,", os.path.getsize(os.path.join(out, f"{name}_albedo.jpg")) // 1024, "KB +", os.path.getsize(os.path.join(out, f"{name}_nrh.jpg")) // 1024, "KB")


def bent(p0, angle, length, curl, steps=8):
    """A gently curving line from p0, starting `angle` from straight up, turning by `curl` radians overall."""
    pts = [p0]
    x, y = p0
    for i in range(steps):
        a = angle + curl * (i + 0.5) / steps
        x += math.sin(-a) * length / steps
        y -= math.cos(a) * length / steps
        pts.append((x, y))
    return pts


def broadleaf(name, aid, leaf_len, spacing, seed, twig_colour=(0.30, 0.22, 0.15), side_twigs=4, spread=(0.55, 1.05), min_area=15000):
    rng = random.Random(seed)
    # (a long leaf stalk can come apart from its leaf in the scan: the size limit leaves such slivers out)
    leaves = [p for p in pieces(aid, min_area) if p[1].shape[0] < 2.6 * p[1].shape[1]]
    card = Card()
    main = bent((W * 0.5 + rng.uniform(-30, 30), W - 8), rng.uniform(-0.08, 0.08), W * 0.86, rng.uniform(-0.25, 0.25))
    twigs = [main]
    for k in range(side_twigs):
        t = 0.22 + 0.62 * (k + rng.uniform(0, 0.6)) / side_twigs
        i = min(len(main) - 2, int(t * (len(main) - 1)))
        base = main[i]
        side = 1 if k % 2 == 0 else -1
        twigs.append(bent(base, side * rng.uniform(0.6, 0.95), W * rng.uniform(0.28, 0.4), side * rng.uniform(-0.2, 0.3), 5))
    for i, tw in enumerate(twigs):
        card.twig(tw, 9 if i == 0 else 5, 3, twig_colour)
    order = []
    for i, tw in enumerate(twigs):
        total = sum(math.dist(tw[j], tw[j + 1]) for j in range(len(tw) - 1))
        d = spacing * rng.uniform(0.6, 1.0) if i else spacing * 1.6
        side = 1
        while d < total:
            # the point and the twig's direction there
            acc = 0.0
            for j in range(len(tw) - 1):
                seg = math.dist(tw[j], tw[j + 1])
                if acc + seg >= d:
                    f = (d - acc) / seg
                    p = (tw[j][0] + (tw[j + 1][0] - tw[j][0]) * f, tw[j][1] + (tw[j + 1][1] - tw[j][1]) * f)
                    dirn = math.atan2(-(tw[j + 1][0] - tw[j][0]), -(tw[j + 1][1] - tw[j][1]))
                    break
                acc += seg
            order.append((p, dirn + side * rng.uniform(*spread), rng.uniform(0.78, 1.12) * leaf_len))
            side = -side
            d += spacing * rng.uniform(0.75, 1.15)
        # a leaf at the tip, along the twig
        tip, prev = tw[-1], tw[-2]
        order.append((tip, math.atan2(-(tip[0] - prev[0]), -(tip[1] - prev[1])) + rng.uniform(-0.2, 0.2), leaf_len * rng.uniform(0.9, 1.1)))
    rng.shuffle(order)
    for p, ang, ln in order:
        piece = rng.choice(leaves)
        g = rng.uniform(0.82, 1.12)
        tint = (g * rng.uniform(0.92, 1.05), g, g * rng.uniform(0.9, 1.05))
        card.leaf(piece, p, ang, ln, squash=rng.uniform(0.7, 1.0), mirror=rng.random() < 0.5, tint=tint)
    card.save(name)


def needles(name, aid, seed):
    rng = random.Random(seed)
    sprigs = pieces(aid, min_area=2000)
    # the scans lie on their side with the stem end on the right: stand them up (stem down) for Card.leaf
    upright = []
    for col, a, nrm in sprigs:
        col, a = np.rot90(col, -1), np.rot90(a, -1)
        n = np.rot90(nrm, -1).copy()
        # turning the image a quarter clockwise turns its normals the same way: (x, y) -> (y, -x) with y up
        nx, ny = n[..., 0] * 2 - 1, n[..., 1] * 2 - 1
        n[..., 0], n[..., 1] = (ny + 1) * 0.5, (-nx + 1) * 0.5
        upright.append((np.ascontiguousarray(col), np.ascontiguousarray(a), np.ascontiguousarray(n)))
    card = Card()
    main = bent((W * 0.5, W - 6), rng.uniform(-0.05, 0.05), W * 0.92, rng.uniform(-0.15, 0.15), 10)
    card.twig(main, 10, 4, (0.28, 0.2, 0.14))
    total = sum(math.dist(main[j], main[j + 1]) for j in range(len(main) - 1))
    d, side = 60.0, 1
    items = []
    while d < total - 40:
        acc = 0.0
        for j in range(len(main) - 1):
            seg = math.dist(main[j], main[j + 1])
            if acc + seg >= d:
                f = (d - acc) / seg
                p = (main[j][0] + (main[j + 1][0] - main[j][0]) * f, main[j][1] + (main[j + 1][1] - main[j][1]) * f)
                break
            acc += seg
        frac = d / total
        items.append((p, side * rng.uniform(0.7, 1.0), W * (0.5 - 0.28 * frac) * rng.uniform(0.85, 1.1)))
        side = -side
        d += rng.uniform(70, 105)
    items.append((main[-1], rng.uniform(-0.1, 0.1), W * 0.3))
    for p, ang, ln in items:
        g = rng.uniform(0.85, 1.1)
        card.leaf(rng.choice(upright), p, ang, ln, squash=rng.uniform(0.75, 1.0), mirror=rng.random() < 0.5, tint=(g, g, g))
    card.save(name)


broadleaf("leaves_broad", "LeafSet024", leaf_len=150, spacing=50, seed=3, side_twigs=5)
broadleaf("leaves_maple", "LeafSet010", leaf_len=215, spacing=78, seed=5, side_twigs=4, spread=(0.5, 1.2))
broadleaf("leaves_oak", "LeafSet016", leaf_len=180, spacing=62, seed=8, side_twigs=5)
needles("needles", "LeafSet019", seed=11)
