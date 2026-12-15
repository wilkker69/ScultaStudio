import ctypes
import json
import os
import subprocess
import time
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
PROJECTS = Path(os.environ.get("SCULTA_WORKSPACE", REPO.parent))

OUT_DIR = Path(str(REPO / "bench/out"))
OUT_DIR.mkdir(parents=True, exist_ok=True)
V1_EXE = OUT_DIR / "sculta-studio-v1.exe"
BASE_URL = "http://127.0.0.1:8787"

TARGETS = [
    ("VacaSaturno", str(PROJECTS / "VacaSaturno/VacaSaturno.glb"), None),
    ("SubaruAnime", str(PROJECTS / "Roblox/EstilosAnime/Atelie/Subaru/SubaruAnime.glb"), None),
    ("SubaruMovimento", str(PROJECTS / "Roblox/EstilosAnime/Atelie/Subaru/SubaruMovimento.glb"), True),
    ("BrasaMovimento", str(PROJECTS / "Roblox/EstilosAnime/Atelie/GLB/BrasaMovimento.glb"), True),
    ("ChaleLowPoly_Codex", str(PROJECTS / "codex_cottage_skill/cottage_textured.glb"), None),
    ("ChaleV2_Animated", str(PROJECTS / "lowpoly_cottage_v2/cottage_v2_animated.glb"), True),
    ("GuinchoManual", str(PROJECTS / "GuinchoManual/guincho_animated.glb"), None),
]


def http_req(action, data=None, timeout=30.0):
    url = f"{BASE_URL}/studio/{action}"
    if data is None:
        req = urllib.request.Request(url, method="GET")
    else:
        body = json.dumps(data).encode("utf-8")
        req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


def capture_window_png(title_sub, out_path):
    try:
        from PIL import ImageGrab
        user32 = ctypes.windll.user32
        hwnd_holder = []

        WNDENUMPROC = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

        def cb(hwnd, _):
            if user32.IsWindowVisible(hwnd):
                length = user32.GetWindowTextLengthW(hwnd)
                if length > 0:
                    buf = ctypes.create_unicode_buffer(length + 1)
                    user32.GetWindowTextW(hwnd, buf, length + 1)
                    if title_sub in buf.value:
                        hwnd_holder.append(hwnd)
            return True

        user32.EnumWindows(WNDENUMPROC(cb), 0)
        if not hwnd_holder:
            return False
        hwnd = hwnd_holder[0]
        user32.SetForegroundWindow(hwnd)
        time.sleep(0.3)

        class RECT(ctypes.Structure):
            _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long), ("right", ctypes.c_long), ("bottom", ctypes.c_long)]

        rect = RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rect))
        img = ImageGrab.grab(bbox=(rect.left, rect.top, rect.right, rect.bottom))
        img.save(out_path)
        return True
    except Exception as e:
        print("Window capture note:", e)
        return False


def main():
    proc = subprocess.Popen([str(V1_EXE)], cwd=str(PROJECTS / "ScultaStudio"))
    try:
        # Wait for bridge ping
        for _ in range(60):
            try:
                p = http_req("ping", timeout=1.0)
                if p.get("ok"):
                    break
            except Exception:
                time.sleep(0.25)
        else:
            raise RuntimeError("sculta-studio-v1 bridge did not respond")

        time.sleep(1.5)
        # Screenshot UI v1 before
        capture_window_png("Sculta Studio", str(OUT_DIR / "v1_ui_before.png"))

        results = []
        for name, glb_path, anim in TARGETS:
            if not os.path.isfile(glb_path):
                continue
            t0 = time.perf_counter()
            load_res = http_req("load", {"path": glb_path})
            load_ms = (time.perf_counter() - t0) * 1000.0
            time.sleep(0.35)

            st0 = http_req("state")
            diag0 = st0.get("diagnostics", {})
            objs = st0.get("objects", [])
            # Select second or first mesh to observe selection time & batch-break bug
            sel_target = objs[1]["name"] if len(objs) > 1 else (objs[0]["name"] if objs else "")
            t_sel = time.perf_counter()
            if sel_target:
                http_req("select", {"names": [sel_target]})
            sel_ms = (time.perf_counter() - t_sel) * 1000.0
            time.sleep(0.2)

            if anim:
                http_req("timeline", {"playing": True})

            # Orbit camera via bridge across 25 steps and sample frame diagnostics
            yaw = st0.get("camera", {}).get("yaw", 0.72)
            fps_samples = []
            frame_ms_samples = []
            for i in range(25):
                yaw += 0.12
                http_req("camera", {"yaw": yaw})
                time.sleep(0.025)
                s = http_req("state")
                d = s.get("diagnostics", {})
                fps_samples.append(float(d.get("fps", 0.0)))
                frame_ms_samples.append(float(d.get("frame_ms", 0.0)))

            st_after = http_req("state")
            diag_after = st_after.get("diagnostics", {})

            # Capture VacaSaturno at LOD1 distance (> 4.2 * radius)
            if name == "VacaSaturno":
                # Compute scene radius from objects
                http_req("camera", {"view": "iso", "distance": 18.0})
                time.sleep(0.15)
                cap = http_req("capture", {"width": 1280, "height": 720})
                if cap.get("ok") and "base64" in cap:
                    import base64
                    (OUT_DIR / "v1_vaca_lod1_before.png").write_bytes(base64.b64decode(cap["base64"]))

            entry = {
                "name": name,
                "switch_load_ms": round(load_ms, 2),
                "selection_ms": round(sel_ms, 2),
                "draw_calls_initial": diag0.get("draw_calls"),
                "draw_calls_after_select": diag_after.get("draw_calls"),
                "unbatched_primitives": diag_after.get("unbatched_primitives"),
                "lod_used": diag_after.get("lod_level_used"),
                "fps_avg_orbit": round(sum(fps_samples) / max(len(fps_samples), 1), 1),
                "frame_ms_avg_orbit": round(sum(frame_ms_samples) / max(len(frame_ms_samples), 1), 2),
                "ram_mb": diag_after.get("ram_mb"),
                "vram_mb": diag_after.get("vram_estimated_mb"),
                "triangles": diag_after.get("triangles"),
                "objects": diag_after.get("objects"),
            }
            print(json.dumps(entry))
            results.append(entry)

        (OUT_DIR / "before_v1_interactive.json").write_text(json.dumps({"results": results}, indent=2), encoding="utf-8")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=4)
        except Exception:
            proc.kill()


if __name__ == "__main__":
    main()
