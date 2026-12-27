# Bakes ambientCG 1K sets into the engine's 512 px pair per material:
#   <name>_albedo.jpg  colour times a little ambient occlusion (grey for paintable surfaces the game tints)
#   <name>_nrh.jpg     R, G: OpenGL-style normal x, y; B: roughness
import sys, os
import numpy as np
from PIL import Image
src, out = sys.argv[1], sys.argv[2]
# engine name, ambientCG id, paintable (grey detail tinted by the game's colour)
SETS = [
    ("brick", "Bricks101", False), ("siding", "WoodSiding009", True), ("asphalt", "Asphalt031", True),
    ("grass", "Grass004", False), ("shingles", "WoodSiding013", True), ("planks", "Planks037A", False),
    ("tile", "Tiles139", True), ("metal", "PaintedMetal004", True), ("leaves", "ScatteredLeaves008", False),
    ("concrete", "Concrete034", True), ("plaster", "Plaster001", True),
]
N = 512
def load(path, mode):
    return Image.open(path).convert(mode).resize((N, N), Image.LANCZOS)
for name, aid, paint in SETS:
    d = os.path.join(src, aid)
    f = lambda m: os.path.join(d, f"{aid}_1K-JPG_{m}.jpg")
    col = np.asarray(load(f("Color"), "RGB"), dtype=np.float32) / 255.0
    lin = np.where(col <= 0.04045, col / 12.92, ((col + 0.055) / 1.055) ** 2.4)
    if os.path.exists(f("AmbientOcclusion")):
        ao = np.asarray(load(f("AmbientOcclusion"), "L"), dtype=np.float32)[..., None] / 255.0
        lin = lin * (1.0 - 0.5 * (1.0 - ao))
    if paint:
        y = (lin * np.array([0.2126, 0.7152, 0.0722])).sum(-1, keepdims=True)
        lin = np.repeat(y, 3, axis=-1)
    enc = np.where(lin <= 0.0031308, lin * 12.92, 1.055 * np.power(np.maximum(lin, 0), 1 / 2.4) - 0.055)
    Image.fromarray((np.clip(enc, 0, 1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(out, f"{name}_albedo.jpg"), quality=84, subsampling=0, optimize=True)
    nrm = np.asarray(load(f("NormalGL"), "RGB"), dtype=np.uint8)
    rough = np.asarray(load(f("Roughness"), "L"), dtype=np.uint8)
    nrh = np.stack([nrm[..., 0], nrm[..., 1], rough], -1)
    Image.fromarray(nrh).save(os.path.join(out, f"{name}_nrh.jpg"), quality=88, subsampling=0, optimize=True)
    print(name, aid, os.path.getsize(os.path.join(out, f"{name}_albedo.jpg")) // 1024, "KB +", os.path.getsize(os.path.join(out, f"{name}_nrh.jpg")) // 1024, "KB")
