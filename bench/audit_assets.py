import json
import os
import struct
import zlib
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
PROJECTS = Path(os.environ.get("SCULTA_WORKSPACE", REPO.parent))

ASSETS = [
    ("VacaSaturno", str(PROJECTS / "VacaSaturno/VacaSaturno.glb")),
    ("SubaruAnime", str(PROJECTS / "Roblox/EstilosAnime/Atelie/Subaru/SubaruAnime.glb")),
    ("SubaruMovimento", str(PROJECTS / "Roblox/EstilosAnime/Atelie/Subaru/SubaruMovimento.glb")),
    ("BrasaMovimento", str(PROJECTS / "Roblox/EstilosAnime/Atelie/GLB/BrasaMovimento.glb")),
    ("ChaleLowPoly_Codex", str(PROJECTS / "codex_cottage_skill/cottage_textured.glb")),
    ("ChaleV2_Animated", str(PROJECTS / "lowpoly_cottage_v2/cottage_v2_animated.glb")),
    ("GuinchoManual", str(PROJECTS / "GuinchoManual/guincho_animated.glb")),
    ("Orbit", str(PROJECTS / "Orbit/orbit_animated.glb")),
]


def png_dims(blob: bytes):
    if len(blob) >= 24 and blob[:8] == b"\x89PNG\r\n\x1a\n":
        w, h = struct.unpack_from(">II", blob, 16)
        return w, h
    if len(blob) >= 24 and blob[:2] == b"\xff\xd8":
        i = 2
        while i + 9 < len(blob):
            if blob[i] != 0xFF:
                break
            marker = blob[i + 1]
            if marker in (0xC0, 0xC1, 0xC2):
                h, w = struct.unpack_from(">HH", blob, i + 5)
                return w, h
            if marker == 0xD9 or marker == 0xDA:
                break
            seglen = struct.unpack_from(">H", blob, i + 2)[0]
            i += 2 + seglen
    return (0, 0)


def inspect_glb(name: str, path: str):
    if not os.path.isfile(path):
        return {"name": name, "path": path, "missing": True}
    raw = open(path, "rb").read()
    magic, version, total_len = struct.unpack_from("<III", raw, 0)
    jlen = struct.unpack_from("<I", raw, 12)[0]
    g = json.loads(raw[20 : 20 + jlen])
    bin_off = 20 + jlen
    bin_bytes = b""
    if bin_off + 8 <= len(raw):
        blen = struct.unpack_from("<I", raw, bin_off)[0]
        bin_bytes = raw[bin_off + 8 : bin_off + 8 + blen]

    tris = 0
    verts = 0
    prims = 0
    morphs = 0
    for m in g.get("meshes", []):
        for pr in m.get("primitives", []):
            prims += 1
            pos_idx = pr.get("attributes", {}).get("POSITION")
            vcount = g["accessors"][pos_idx]["count"] if pos_idx is not None else 0
            verts += vcount
            if "indices" in pr:
                tris += g["accessors"][pr["indices"]]["count"] // 3
            else:
                tris += vcount // 3
            morphs += len(pr.get("targets", []))

    tex_pixels = 0
    tex_dims = []
    for img in g.get("images", []):
        bv_idx = img.get("bufferView")
        if bv_idx is not None and bin_bytes:
            bv = g["bufferViews"][bv_idx]
            off = bv.get("byteOffset", 0)
            ln = bv["byteLength"]
            w, h = png_dims(bin_bytes[off : off + ln])
            if w and h:
                tex_pixels += w * h
                tex_dims.append(f"{w}x{h}")

    rgba_vram_mb = round((tex_pixels * 4) / (1024 * 1024), 2)
    return {
        "name": name,
        "path": path,
        "size_mb": round(len(raw) / (1024 * 1024), 2),
        "nodes": len(g.get("nodes", [])),
        "primitives": prims,
        "triangles": tris,
        "vertices": verts,
        "materials": len(g.get("materials", [])),
        "images": len(g.get("images", [])),
        "texture_dims": tex_dims,
        "uncompressed_tex_vram_mb": rgba_vram_mb,
        "skins": len(g.get("skins", [])),
        "morph_targets": morphs,
        "animations": [a.get("name", "clip") for a in g.get("animations", [])],
    }


def main():
    os.makedirs(str(REPO / "bench/out"), exist_ok=True)
    report = [inspect_glb(n, p) for n, p in ASSETS]
    out_path = str(REPO / "bench/out/assets_audit.json")
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(report, fh, indent=2, ensure_ascii=False)
    for r in report:
        print(
            f"{r['name']:20s} | {r['size_mb']:5.2f} MB | prims={r['primitives']:4d} | "
            f"tris={r['triangles']:7d} | verts={r['vertices']:7d} | mats={r['materials']:2d} | "
            f"texVRAM={r['uncompressed_tex_vram_mb']:5.1f} MB {r['texture_dims']} | "
            f"skins={r['skins']} morphs={r['morph_targets']} anims={len(r['animations'])}"
        )


if __name__ == "__main__":
    main()
