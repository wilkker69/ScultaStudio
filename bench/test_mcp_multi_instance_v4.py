import base64
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
PROJECTS = Path(os.environ.get("SCULTA_WORKSPACE", REPO.parent))

MCP_SCRIPT = str(REPO / "mcp/bin/forma-mcp.mjs")
OUT_DIR = Path(str(REPO / "bench/out"))
OUT_DIR.mkdir(parents=True, exist_ok=True)

VACA_GLB = str(PROJECTS / "VacaSaturno/VacaSaturno.glb")
VACA_VFX = str(REPO / "demos/demo01_vacasaturno_cosmic.scultafx")
LUA_GLB = str(REPO / "demos/LuaDeIris/LuaDeIris.glb")
LUA_VFX = str(REPO / "demos/LuaDeIris/LuaDeIris.scultafx")


class McpClient:
    def __init__(self):
        self.proc = subprocess.Popen(
            ["node", MCP_SCRIPT],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        self.seq = 0
        self.rpc("initialize", {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "v4-e2e-suite", "version": "1.0"},
        })

    def rpc(self, method, params=None):
        self.seq += 1
        req = {"jsonrpc": "2.0", "id": self.seq, "method": method}
        if params is not None:
            req["params"] = params
        self.proc.stdin.write(json.dumps(req) + "\n")
        self.proc.stdin.flush()
        while True:
            line = self.proc.stdout.readline()
            if not line:
                err = self.proc.stderr.read()
                raise RuntimeError(f"MCP EOF on {method}. stderr={err}")
            line = line.strip()
            if not line:
                continue
            resp = json.loads(line)
            if resp.get("id") == self.seq:
                if "error" in resp:
                    raise RuntimeError(f"JSON-RPC error: {resp['error']}")
                return resp["result"]

    def call(self, tool_name, arguments, allow_error=False):
        res = self.rpc("tools/call", {"name": tool_name, "arguments": arguments})
        is_err = bool(res.get("isError", False))
        texts = [c["text"] for c in res.get("content", []) if c.get("type") == "text"]
        images = [base64.b64decode(c["data"]) for c in res.get("content", []) if c.get("type") == "image"]
        raw_text = "\n".join(texts)
        if is_err and not allow_error:
            raise AssertionError(f"Tool {tool_name}({arguments.get('action')}) failed:\n{raw_text}")
        parsed = None
        try:
            parsed = json.loads(raw_text)
        except Exception:
            pass
        return is_err, raw_text, parsed, images

    def close(self):
        try:
            self.proc.stdin.close()
        except Exception:
            pass
        try:
            self.proc.terminate()
            self.proc.wait(timeout=3)
        except Exception:
            pass


def kill_existing_studios():
    subprocess.run(
        ["powershell", "-NoProfile", "-Command", "Stop-Process -Name sculta-studio -Force -ErrorAction SilentlyContinue"],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(0.5)


def registry_dir():
    local = os.environ.get("LOCALAPPDATA", "").strip()
    if local:
        return Path(local) / "ScultaStudio" / "instances"
    return Path(tempfile.gettempdir()) / "ScultaStudio" / "instances"


def main():
    kill_existing_studios()
    client = McpClient()

    try:
        print("[0] Verifying MCP tools/list schemas...")
        tools = {t["name"]: t for t in client.rpc("tools/list")["tools"]}
        studio_enum = tools["studio"]["inputSchema"]["properties"]["action"]["enum"]
        for req_act in [
            "instances", "active_instance", "connect", "disconnect", "window_state",
            "open_project", "focus", "maximize", "minimize", "restore", "fullscreen",
            "workspace", "panels", "viewport", "lighting", "post_processing",
            "graphics_profile", "wait_ready", "capabilities", "capture_sequence", "sync_forma"
        ]:
            assert req_act in studio_enum, f"Missing action {req_act}"
        assert "instance_id" in tools["studio"]["inputSchema"]["properties"]
        assert "instance_id" in tools["vfx"]["inputSchema"]["properties"]
        assert "sync_studio" in tools["eval"]["inputSchema"]["properties"]

        print("[1] Port 8787 occupied fallback check + open_project from closed state...")
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.bind(("127.0.0.1", 8787))
        sock.listen(1)
        try:
            _, raw, j, _ = client.call("studio", {
                "action": "open_project",
                "params": {
                    "path": VACA_GLB,
                    "vfx_path": VACA_VFX,
                    "workspace": "VFX",
                    "visible": True,
                    "maximize": True,
                    "focus": True,
                    "play": True,
                    "wait_ready": True,
                    "show_grid": False,
                    "frame_all": True,
                }
            })
            assert j["ready"] is True, raw
            assert j["port"] != 8787 and j["port"] >= 8788, f"Expected fallback port, got {j['port']}"
            assert j["pid"] > 0 and j["hwnd"] > 0, j
            assert j["window_state"]["visible"] is True
            assert j["window_state"]["maximized"] is True
            assert j["vfx_effects"] == 3, j
            assert j["show_grid"] is False
            print(f"    VacaSaturno fallback port OK: id={j['instance_id']} pid={j['pid']} hwnd={j['hwnd']} port={j['port']}")
        finally:
            sock.close()

        # Restart cleanly from closed with default port 8787 available
        kill_existing_studios()
        # Drop a stale dead-PID file to test auto-pruning during MCP discovery
        reg = registry_dir()
        reg.mkdir(parents=True, exist_ok=True)
        stale_file = reg / "st-9999999-deaddead.json"
        stale_file.write_text(json.dumps({"instance_id": "st-9999999-deaddead", "pid": 9999999, "port": 8829}), encoding="utf-8")

        _, _, vaca_open, _ = client.call("studio", {
            "action": "open_project",
            "params": {
                "path": VACA_GLB,
                "vfx_path": VACA_VFX,
                "workspace": "VFX",
                "visible": True,
                "maximize": True,
                "focus": True,
                "play": True,
                "wait_ready": True,
                "show_grid": False,
                "frame_all": True,
            }
        })
        assert not stale_file.exists(), "Stale dead-PID registry entry should be pruned"
        vaca_id = vaca_open["instance_id"]
        assert vaca_open["port"] == 8787
        assert vaca_open["hwnd"] > 0 and vaca_open["pid"] > 0
        assert vaca_open["window_state"]["visible"] is True
        assert vaca_open["window_state"]["maximized"] is True
        assert vaca_open["vfx_effects"] == 3
        print(f"    VacaSaturno primary OK: id={vaca_id} pid={vaca_open['pid']} hwnd={vaca_open['hwnd']} port={vaca_open['port']}")

        print("[2] Auth security check (401 on unauthenticated request)...")
        req = urllib.request.Request(f"http://127.0.0.1:{vaca_open['port']}/studio/state", method="POST", data=b"{}")
        try:
            urllib.request.urlopen(req, timeout=3)
            raise AssertionError("Unauthenticated request should have returned 401!")
        except urllib.error.HTTPError as e:
            assert e.code == 401, f"Expected 401, got {e.code}"
        print("    Unauthenticated /studio/state -> HTTP 401 OK")

        print("[3] Launching second simultaneous Studio window (LuaDeIris) via MCP...")
        _, _, lua_open, _ = client.call("studio", {
            "action": "open_project",
            "params": {
                "new_instance": True,
                "path": LUA_GLB,
                "vfx_path": LUA_VFX,
                "workspace": "VFX",
                "visible": True,
                "maximize": False,
                "focus": True,
                "play": True,
                "wait_ready": True,
                "show_grid": True,
                "frame_all": True,
            }
        })
        lua_id = lua_open["instance_id"]
        assert lua_id != vaca_id
        assert lua_open["pid"] != vaca_open["pid"]
        assert lua_open["hwnd"] != vaca_open["hwnd"] and lua_open["hwnd"] > 0
        assert lua_open["port"] != vaca_open["port"]
        print(f"    LuaDeIris secondary OK: id={lua_id} pid={lua_open['pid']} hwnd={lua_open['hwnd']} port={lua_open['port']}")

        print("[4] Listing instances, testing no-duplicate reuse, and independent multi-window control...")
        _, raw_list, list_j, _ = client.call("studio", {"action": "instances"})
        assert "session_token" not in raw_list, "session_token MUST NEVER leak to MCP output"
        assert list_j["count"] == 2, list_j

        # ensure_running should reuse existing instance, NOT create a 3rd window
        _, _, er_j, _ = client.call("studio", {"action": "ensure_running"})
        assert er_j["reused"] is True and er_j["launched"] is False
        _, _, list_j2, _ = client.call("studio", {"action": "instances"})
        assert list_j2["count"] == 2

        # Connect & control VacaSaturno independently
        client.call("studio", {"action": "connect", "instance_id": vaca_id})
        _, _, act_j, _ = client.call("studio", {"action": "active_instance"})
        assert act_j["active_instance_id"] == vaca_id

        client.call("studio", {"action": "camera", "params": {"yaw": 0.55, "pitch": 0.30, "distance": 4.2}})
        client.call("studio", {"action": "viewport", "params": {"show_grid": False, "show_gizmos": False, "shading": "rendered"}})
        client.call("studio", {"action": "lighting", "params": {"exposure": 1.08, "key_intensity": 2.4}})
        client.call("studio", {"action": "post_processing", "params": {"bloom_enabled": True, "bloom_intensity": 0.36}})
        client.call("studio", {"action": "graphics_profile", "params": {"preset": "IntelUhd730"}})
        client.call("studio", {"action": "focus"})
        _, _, vaca_st, _ = client.call("studio", {"action": "state"})
        assert vaca_st["pid"] == vaca_open["pid"] and vaca_st["hwnd"] == vaca_open["hwnd"]
        assert "VacaSaturno" in vaca_st["source_path"]

        _, _, _, vaca_vp_imgs = client.call("studio", {
            "action": "capture",
            "params": {"width": 640, "height": 360, "save_path": str(OUT_DIR / "v4_vaca_viewport.png")}
        })
        assert len(vaca_vp_imgs) == 1
        _, _, vaca_ui_j, vaca_ui_imgs = client.call("studio", {
            "action": "capture_ui",
            "params": {"save_path": str(OUT_DIR / "v4_vaca_ui.png")}
        })
        assert len(vaca_ui_imgs) == 1
        assert vaca_ui_j["pid"] == vaca_open["pid"] and vaca_ui_j["hwnd"] == vaca_open["hwnd"]

        # Switch to LuaDeIris via explicit instance_id & connect, apply distinct camera/VFX/focus/capture
        client.call("studio", {"action": "connect", "instance_id": lua_id})
        client.call("studio", {"action": "camera", "params": {"yaw": -0.85, "pitch": 0.25, "distance": 3.5}})
        client.call("studio", {"action": "viewport", "params": {"show_grid": True, "bg_color": "#111520"}})
        client.call("studio", {"action": "focus"})
        _, _, lua_st, _ = client.call("studio", {"action": "state"})
        assert lua_st["pid"] == lua_open["pid"] and lua_st["hwnd"] == lua_open["hwnd"]
        assert "LuaDeIris" in lua_st["source_path"]

        # Mutate VFX strictly on VacaSaturno by explicit instance_id WITHOUT switching active connection!
        _, _, vaca_vfx_list, _ = client.call("vfx", {"action": "list", "instance_id": vaca_id})
        assert vaca_vfx_list["effects"] and "Cosmica" in vaca_vfx_list["effects"][0]["name"] or len(vaca_vfx_list["effects"]) == 3
        _, _, lua_vfx_list, _ = client.call("vfx", {"action": "list"})
        assert lua_vfx_list["_instance"]["instance_id"] == lua_id

        _, _, _, lua_vp_imgs = client.call("studio", {
            "action": "capture",
            "params": {"width": 640, "height": 360, "save_path": str(OUT_DIR / "v4_lua_viewport.png")}
        })
        assert len(lua_vp_imgs) == 1
        _, _, lua_ui_j, lua_ui_imgs = client.call("studio", {
            "action": "capture_ui",
            "params": {"save_path": str(OUT_DIR / "v4_lua_ui.png")}
        })
        assert len(lua_ui_imgs) == 1
        assert lua_ui_j["pid"] == lua_open["pid"] and lua_ui_j["hwnd"] == lua_open["hwnd"]
        print(f"    Independent UI captures saved: Vaca({len(vaca_ui_imgs[0])}B) & Lua({len(lua_ui_imgs[0])}B)")

        print("[5] Window lifecycle tests (minimize, focus restore, restore, fullscreen, hide/show)...")
        _, _, min_j, _ = client.call("studio", {"action": "minimize", "instance_id": lua_id})
        assert min_j["minimized"] is True
        _, _, foc_j, _ = client.call("studio", {"action": "focus", "instance_id": lua_id})
        assert foc_j["window_state"]["minimized"] is False and foc_j["window_state"]["visible"] is True
        _, _, rest_j, _ = client.call("studio", {"action": "restore", "instance_id": lua_id})
        assert rest_j["window_state"]["minimized"] is False and rest_j["window_state"]["maximized"] is False
        _, _, fs1, _ = client.call("studio", {"action": "fullscreen", "instance_id": lua_id, "params": {"enabled": True}})
        assert fs1["fullscreen"] is True
        _, _, fs0, _ = client.call("studio", {"action": "fullscreen", "instance_id": lua_id, "params": {"enabled": False}})
        assert fs0["fullscreen"] is False
        _, _, hid, _ = client.call("studio", {"action": "window_state", "instance_id": lua_id, "params": {"visible": False}})
        assert hid["window_state"]["visible"] is False
        _, _, unhid, _ = client.call("studio", {"action": "focus", "instance_id": lua_id})
        assert unhid["window_state"]["visible"] is True

        print("[6] Unsaved-changes protection + timeline keyframes + panels + capture_sequence + Forma sync...")
        client.call("studio", {"action": "tx", "instance_id": lua_id, "params": {"action": "begin", "label": "V4 Test Tx"}})
        client.call("studio", {"action": "transform", "instance_id": lua_id, "params": {"relative": True, "pos": [0.0, 0.05, 0.0]}})
        is_err, _, conflict_j, _ = client.call(
            "studio",
            {"action": "open_project", "instance_id": lua_id, "params": {"path": VACA_GLB}},
            allow_error=True,
        )
        assert is_err and conflict_j.get("unsaved_changes") is True, conflict_j
        client.call("studio", {"action": "tx", "instance_id": lua_id, "params": {"action": "rollback"}})

        client.call("studio", {"action": "panels", "instance_id": lua_id, "params": {"open_tab": "Outliner"}})
        client.call("studio", {"action": "tx", "instance_id": lua_id, "params": {"action": "begin", "label": "Keyframe Check"}})
        client.call("studio", {"action": "timeline", "instance_id": lua_id, "params": {"subaction": "add_keyframe", "time": 0.5, "path": "translation", "value": [0.0, 0.2, 0.0]}})
        _, _, kf_j, _ = client.call("studio", {"action": "timeline", "instance_id": lua_id, "params": {"subaction": "list_keyframes"}})
        assert kf_j["clip"] == 0 and len(kf_j["channels"]) >= 1
        client.call("studio", {"action": "tx", "instance_id": lua_id, "params": {"action": "rollback"}})
        _, _, seq_j, seq_imgs = client.call("studio", {
            "action": "capture_sequence",
            "instance_id": lua_id,
            "params": {"times": [0.1, 0.4, 0.8], "width": 320, "height": 240, "contact_sheet_path": str(OUT_DIR / "v4_lua_seq_sheet.png")}
        })
        assert len(seq_j["frames"]) == 3 and len(seq_imgs) == 1

        # Test Forma sync & [scene_context] WITHOUT leaving LuaDeIris altered (tx begin -> push -> rollback)
        _, eval_txt, _, _ = client.call("eval", {"code": "b = box(1, 1, 1)"})
        assert "[scene_context]" in eval_txt and "engine=forma_wasm" in eval_txt
        _, _, pull_j, _ = client.call("studio", {"action": "sync_forma", "instance_id": lua_id, "params": {"direction": "pull"}})
        assert pull_j["ok"] is True and pull_j["forma_asset_key"] == "__studio_active__.glb"

        client.call("studio", {"action": "tx", "instance_id": lua_id, "params": {"action": "begin", "label": "Forma Sync Check"}})
        _, sync_eval_txt, _, _ = client.call("eval", {
            "code": "orb = sphere(r=0.5) | mat(\"gem\", color=(0.2, 0.8, 1.0), metallic=0.8, roughness=0.2)",
            "sync_studio": True,
            "instance_id": lua_id,
            "preserve_vfx": True,
        })
        assert "engine=forma_wasm+studio" in sync_eval_txt and f"synced_studio=true" in sync_eval_txt
        client.call("studio", {"action": "tx", "instance_id": lua_id, "params": {"action": "rollback"}})

        # Bring VacaSaturno forward again & verify capabilities
        client.call("studio", {"action": "focus", "instance_id": vaca_id})
        _, _, cap_j, _ = client.call("studio", {"action": "capabilities", "instance_id": vaca_id})
        assert "open_project" in cap_j["capabilities"] and cap_j["api_version"] == 2

        print("ALL V4 MULTI-INSTANCE MCP E2E CHECKS PASSED!")
    finally:
        client.close()


if __name__ == "__main__":
    main()
