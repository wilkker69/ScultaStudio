import json
import subprocess
import sys
import time
from pathlib import Path
import os

REPO = Path(__file__).resolve().parents[1]
PROJECTS = Path(os.environ.get("SCULTA_WORKSPACE", REPO.parent))

MCP_BIN = str(REPO / "mcp/bin/forma-mcp.mjs")
OUT_JSON = Path(str(REPO / "bench/out/mcp_v2_test.json"))


def rpc(proc, req_id, method, params):
    msg = json.dumps({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params}) + "\n"
    proc.stdin.write(msg.encode("utf-8"))
    proc.stdin.flush()
    while True:
        line = proc.stdout.readline()
        if not line:
            raise RuntimeError("EOF from MCP server")
        line = line.decode("utf-8").strip()
        if line:
            return json.loads(line)


def main():
    proc = subprocess.Popen(
        ["node", MCP_BIN],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        init = rpc(proc, 1, "initialize", {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "v2test", "version": "1.0"}})
        tools_res = rpc(proc, 2, "tools/list", {})
        tool_names = [t["name"] for t in tools_res["result"]["tools"]]

        # Test ensure_running (should auto-launch sculta-studio.exe if not running!)
        ensure = rpc(proc, 3, "tools/call", {"name": "studio", "arguments": {"action": "ensure_running", "params": {"path": str(PROJECTS / "VacaSaturno/VacaSaturno.glb"), "focus": True}}})
        time.sleep(0.5)

        # Test focus, diagnostics, references add + view, capture, capture_ui, forma_eval
        diag = rpc(proc, 4, "tools/call", {"name": "studio", "arguments": {"action": "diagnostics"}})
        ref_add = rpc(proc, 5, "tools/call", {"name": "studio", "arguments": {"action": "references", "params": {"subaction": "add", "name": "VacaRef", "path": str(PROJECTS / "VacaSaturno/references/Vaca.png")}}})
        ref_view = rpc(proc, 6, "tools/call", {"name": "studio", "arguments": {"action": "references", "params": {"subaction": "view"}}})
        cap = rpc(proc, 7, "tools/call", {"name": "studio", "arguments": {"action": "capture", "params": {"width": 640, "height": 360}}})
        cap_ui = rpc(proc, 8, "tools/call", {"name": "studio", "arguments": {"action": "capture_ui", "params": {"save_path": str(REPO / "bench/out/v2_mcp_capture_ui.png")}}})
        forma = rpc(proc, 9, "tools/call", {"name": "studio", "arguments": {"action": "forma_eval", "params": {"code": "mcp_cube = box(1,1,1) | mat(\"o\", color=(0.94,0.55,0.14))"}}})

        summary = {
            "tools": tool_names,
            "ensure_running_ok": not ensure["result"]["isError"],
            "ensure_text": json.loads(ensure["result"]["content"][0]["text"]),
            "diagnostics_ok": not diag["result"]["isError"],
            "ref_add_ok": not ref_add["result"]["isError"],
            "ref_view_has_image": len(ref_view["result"]["content"]) >= 2 and ref_view["result"]["content"][1]["type"] == "image",
            "capture_has_image": len(cap["result"]["content"]) >= 2 and cap["result"]["content"][1]["type"] == "image",
            "capture_ui_has_image": len(cap_ui["result"]["content"]) >= 2 and cap_ui["result"]["content"][1]["type"] == "image",
            "forma_eval_ok": not forma["result"]["isError"],
        }
        OUT_JSON.write_text(json.dumps(summary, indent=2), encoding="utf-8")
        print(json.dumps(summary, indent=2))
        if not all([
            summary["ensure_running_ok"],
            summary["diagnostics_ok"],
            summary["ref_add_ok"],
            summary["ref_view_has_image"],
            summary["capture_has_image"],
            summary["capture_ui_has_image"],
            summary["forma_eval_ok"],
        ]):
            sys.exit(1)
    finally:
        proc.terminate()
        subprocess.run(["taskkill", "/IM", "sculta-studio.exe", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if __name__ == "__main__":
    main()
