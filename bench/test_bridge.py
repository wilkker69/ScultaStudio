import base64
import json
import subprocess
import time
import urllib.error
import urllib.request
from pathlib import Path
import os

REPO = Path(__file__).resolve().parents[1]
PROJECTS = Path(os.environ.get("SCULTA_WORKSPACE", REPO.parent))

EXE = str(REPO / "target/release/sculta-studio.exe")
OUT_PNG = str(REPO / "bench/out/bridge_capture.png")
OUT_JSON = str(REPO / "bench/out/bridge_test.json")


def req(path: str, body=None):
    data = json.dumps(body).encode("utf-8") if body is not None else None
    r = urllib.request.Request(
        "http://127.0.0.1:8787/studio/" + path,
        data=data,
        headers={"Content-Type": "application/json"} if data else {},
    )
    try:
        with urllib.request.urlopen(r, timeout=20) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"HTTP {e.code} on {path}: {e.read().decode('utf-8', 'replace')}")


def main():
    proc = subprocess.Popen([EXE], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    report = {}
    try:
        ready = False
        for _ in range(40):
            try:
                report["ping"] = req("ping")
                ready = True
                break
            except Exception:
                time.sleep(0.25)
        if not ready:
            raise RuntimeError("Timeout aguardando Bridge HTTP em 127.0.0.1:8787")

        # Wait briefly for initial async model load to settle
        time.sleep(1.5)
        st = req("state")
        report["initial_state"] = {
            "scene_name": st.get("scene_name"),
            "objects": len(st.get("objects", [])),
            "backend": st.get("diagnostics", {}).get("backend"),
            "adapter": st.get("diagnostics", {}).get("adapter_name"),
        }

        report["load_vaca"] = req("load", {"path": str(PROJECTS / "VacaSaturno/VacaSaturno.glb")})
        st_vaca = req("state")
        report["vaca_objects"] = len(st_vaca.get("objects", []))
        report["vaca_materials"] = len(st_vaca.get("materials", []))

        report["tx_begin"] = req("tx", {"action": "begin", "label": "BridgeSmokeTest"})
        report["transform"] = req("transform", {"node": "", "pos": [0.0, 0.8, 0.0], "relative": True})

        cap = req("capture", {"width": 640, "height": 360})
        png_bytes = base64.b64decode(cap.get("base64", ""))
        assert png_bytes[:8] == b"\x89PNG\r\n\x1a\n", "PNG header inválido"
        with open(OUT_PNG, "wb") as fh:
            fh.write(png_bytes)
        report["capture"] = {"ok": cap.get("ok"), "width": cap.get("width"), "height": cap.get("height"), "bytes": len(png_bytes)}

        report["tx_rollback"] = req("tx", {"action": "rollback"})
        report["forma_eval"] = req(
            "forma_eval",
            {"code": 'bench_part = box(1.2, 0.8, 0.8) | mat("amber", color=(0.95, 0.6, 0.1), roughness=0.35)'},
        )
        st_forma = req("state")
        report["after_forma_objects"] = [o["name"] for o in st_forma.get("objects", [])]

        with open(OUT_JSON, "w", encoding="utf-8") as fh:
            json.dump(report, fh, indent=2, ensure_ascii=False)
        print(json.dumps(report, indent=2, ensure_ascii=False))
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=4)
        except Exception:
            proc.kill()


if __name__ == "__main__":
    main()
