import base64
import json
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
PROJECTS = Path(os.environ.get("SCULTA_WORKSPACE", REPO.parent))

MCP_JS = str(REPO / "mcp/bin/forma-mcp.mjs")
OUT_DIR = Path(str(REPO / "bench/out"))
EXPORT_DIR = OUT_DIR / "vfx_exports"
EXPORT_DIR.mkdir(parents=True, exist_ok=True)


class McpClient:
    def __init__(self):
        self.proc = subprocess.Popen(
            ["node", MCP_JS],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        self.next_id = 1
        self.rpc("initialize", {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "vfx_e2e_test", "version": "3.0"},
        })
        self.notify("notifications/initialized", {})

    def notify(self, method, params):
        line = json.dumps({"jsonrpc": "2.0", "method": method, "params": params})
        self.proc.stdin.write(line + "\n")
        self.proc.stdin.flush()

    def rpc(self, method, params):
        cid = self.next_id
        self.next_id += 1
        line = json.dumps({"jsonrpc": "2.0", "id": cid, "method": method, "params": params})
        self.proc.stdin.write(line + "\n")
        self.proc.stdin.flush()
        while True:
            raw = self.proc.stdout.readline()
            if not raw:
                err = self.proc.stderr.read()
                raise RuntimeError(f"MCP EOF on {method}: {err}")
            msg = json.loads(raw)
            if msg.get("id") == cid:
                if "error" in msg:
                    raise RuntimeError(f"RPC error {method}: {msg['error']}")
                return msg["result"]

    def call_tool(self, name, arguments):
        res = self.rpc("tools/call", {"name": name, "arguments": arguments})
        is_err = res.get("isError", False)
        content = res.get("content", [])
        text_parts = [c.get("text", "") for c in content if c.get("type") == "text"]
        images = [c for c in content if c.get("type") == "image"]
        parsed = None
        if text_parts:
            try:
                parsed = json.loads(text_parts[0])
            except Exception:
                parsed = text_parts[0]
        if is_err:
            raise RuntimeError(f"Tool '{name}' failed ({arguments}): {text_parts}")
        return parsed, images

    def close(self):
        try:
            self.proc.terminate()
            self.proc.wait(timeout=3)
        except Exception:
            self.proc.kill()


def main():
    c = McpClient()
    try:
        print("[1] studio ensure_running & load BrasaMovimento.glb")
        st, _ = c.call_tool("studio", {
            "action": "ensure_running",
            "params": {"path": str(PROJECTS / "Roblox/EstilosAnime/Atelie/GLB/BrasaMovimento.glb"), "focus": True},
        })
        assert st.get("ok"), st
        time.sleep(1.5)

        print("[2] vfx create DarkAura exact schema")
        cr, _ = c.call_tool("vfx", {
            "action": "create",
            "name": "DarkAura",
            "preset": "shadow_aura",
            "target": "Character",
            "params": {
                "color": "#8B35FF",
                "secondary_color": "#160021",
                "intensity": 2.5,
                "radius": 1.2,
                "particles": 1500,
                "turbulence": 0.8,
                "lightning": True,
                "bloom": True,
                "loop": True,
                "seed": 42,
            },
        })
        assert cr["name"] == "DarkAura" and cr["live_particles"] > 0, cr

        print("[3] vfx list, inspect, update, attach, emitter_create/update, material, gradient, curve, graph, preset")
        lst, _ = c.call_tool("vfx", {"action": "list"})
        assert len(lst["effects"]) == 1, lst

        ins, _ = c.call_tool("vfx", {"action": "inspect", "effect": "DarkAura"})
        assert ins["effect"]["name"] == "DarkAura", ins

        c.call_tool("vfx", {"action": "update", "effect": "DarkAura", "params": {"intensity": 2.8, "turbulence": 1.1}})
        c.call_tool("vfx", {"action": "attach", "effect": "DarkAura", "target": "RightHand"})
        c.call_tool("vfx", {"action": "attach", "effect": "DarkAura", "target": "Character"})
        ec, _ = c.call_tool("vfx", {"action": "emitter_create", "effect": "DarkAura", "name": "BurstExtra", "shape": "ring", "radius": 1.4, "spawn_rate": 60.0, "max_particles": 200})
        assert ec["emitter_index"] >= 1, ec
        c.call_tool("vfx", {"action": "emitter_update", "effect": "DarkAura", "emitter_index": 0, "vortex": 2.1, "curl_noise": 0.9})
        c.call_tool("vfx", {"action": "material", "effect": "DarkAura", "emitter_index": 0, "material": {"emissive_hdr": 3.4, "fresnel_power": 2.6, "dissolve": 0.05}})
        c.call_tool("vfx", {"action": "gradient", "effect": "DarkAura", "emitter_index": 0, "stops": [{"t": 0.0, "color": "#C084FC"}, {"t": 0.6, "color": "#7E22CE"}, {"t": 1.0, "color": "#160021", "alpha": 0.0}]})
        c.call_tool("vfx", {"action": "curve", "effect": "DarkAura", "emitter_index": 0, "curve_name": "size", "keys": [{"t": 0.0, "value": 0.2}, {"t": 0.35, "value": 1.1}, {"t": 1.0, "value": 0.0}]})
        gr, _ = c.call_tool("vfx", {"action": "graph", "effect": "DarkAura", "op": "add_node", "kind": "Vortex", "float_param": 2.0})
        assert gr["errors"] == [], gr
        pr, _ = c.call_tool("vfx", {"action": "preset", "op": "list"})
        assert len(pr["presets"]) == 25, len(pr["presets"])

        print("[4] vfx play/pause/seek/diagnostics")
        c.call_tool("vfx", {"action": "play"})
        c.call_tool("vfx", {"action": "pause"})
        sk, _ = c.call_tool("vfx", {"action": "seek", "time": 1.25})
        assert abs(sk["time"] - 1.25) < 0.05 and sk["live_particles"] > 0, sk
        dg, _ = c.call_tool("vfx", {"action": "diagnostics"})
        print("    diagnostics:", dg)

        print("[5] vfx capture (640x480 isolated) -> studio capture_ui (zero duplication & zero timeout!)")
        cap_path = str(OUT_DIR / "v3_mcp_darkaura.png")
        cap, imgs = c.call_tool("vfx", {"action": "capture", "width": 640, "height": 480, "time": 1.25, "save_path": cap_path})
        assert Path(cap_path).stat().st_size > 5000 and len(imgs) == 1, cap

        ui_path = str(OUT_DIR / "v3_mcp_ui_after_capture.png")
        t_ui = time.time()
        ui_res, ui_imgs = c.call_tool("studio", {"action": "capture_ui", "params": {"save_path": ui_path}})
        dt_ui = time.time() - t_ui
        print(f"    capture_ui completed in {dt_ui:.2f}s ({ui_res.get('width')}x{ui_res.get('height')})")
        assert Path(ui_path).stat().st_size > 10000 and len(ui_imgs) == 1 and dt_ui < 12.0, ui_res

        print("[6] vfx export all formats (.scultafx, json, glb, png_sequence, sprite_sheet, flipbook, mp4)")
        c.call_tool("vfx", {"action": "export", "format": "scultafx", "path": str(EXPORT_DIR / "darkaura.scultafx")})
        c.call_tool("vfx", {"action": "export", "format": "json", "path": str(EXPORT_DIR / "darkaura.json")})
        glb_r, _ = c.call_tool("vfx", {"action": "export", "format": "glb", "path": str(EXPORT_DIR / "darkaura_baked.glb")})
        assert "limitation" in glb_r
        c.call_tool("vfx", {"action": "export", "format": "png_sequence", "path": str(EXPORT_DIR / "png_seq"), "width": 256, "height": 256, "fps": 24, "frames": 6})
        c.call_tool("vfx", {"action": "export", "format": "sprite_sheet", "path": str(EXPORT_DIR / "darkaura_sheet.png"), "width": 256, "height": 256, "fps": 24, "frames": 6})
        c.call_tool("vfx", {"action": "export", "format": "flipbook", "path": str(EXPORT_DIR / "darkaura_flipbook.png"), "width": 256, "height": 256, "fps": 24, "frames": 6})
        c.call_tool("vfx", {"action": "export", "format": "mp4", "path": str(EXPORT_DIR / "darkaura.mp4"), "width": 640, "height": 360, "fps": 24, "frames": 24})
        for p in [
            EXPORT_DIR / "darkaura.scultafx",
            EXPORT_DIR / "darkaura.json",
            EXPORT_DIR / "darkaura_baked.glb",
            EXPORT_DIR / "png_seq" / "vfx_0000.png",
            EXPORT_DIR / "darkaura_sheet.png",
            EXPORT_DIR / "darkaura_flipbook.png",
            EXPORT_DIR / "darkaura_flipbook.flipbook.json",
            EXPORT_DIR / "darkaura.mp4",
        ]:
            assert p.is_file() and p.stat().st_size > 100, f"Missing export: {p}"

        print("[7] studio tx begin -> vfx create TempBurst -> tx rollback")
        c.call_tool("studio", {"action": "tx", "params": {"action": "begin", "label": "RollbackVfxTest"}})
        c.call_tool("vfx", {"action": "create", "name": "TempBurst", "preset": "shockwave", "target": "Global"})
        l2, _ = c.call_tool("vfx", {"action": "list"})
        assert len(l2["effects"]) == 2, l2
        c.call_tool("studio", {"action": "tx", "params": {"action": "rollback"}})
        l3, _ = c.call_tool("vfx", {"action": "list"})
        assert len(l3["effects"]) == 1 and l3["effects"][0]["name"] == "DarkAura", l3

        print("ALL MCP VFX V3 E2E CHECKS PASSED!")
    finally:
        c.close()


if __name__ == "__main__":
    main()
