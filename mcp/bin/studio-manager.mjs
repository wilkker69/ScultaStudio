import { spawn } from "node:child_process";
import { readdir, readFile, unlink } from "node:fs/promises";
import os from "node:os";
import { fileURLToPath } from "node:url";
import path from "node:path";

export const DEFAULT_STUDIO_BIN =
  process.env.SCULTA_STUDIO_BIN ||
  fileURLToPath(new URL("../../target/release/sculta-studio.exe", import.meta.url));

export function getRegistryDir() {
  const local = (process.env.LOCALAPPDATA || "").trim();
  if (local) return path.join(local, "ScultaStudio", "instances");
  return path.join(os.tmpdir(), "ScultaStudio", "instances");
}

function isPidAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (err) {
    return err?.code === "EPERM";
  }
}

async function pingEndpoint(host, port, timeoutMs = 700) {
  try {
    const r = await fetch(`http://${host}:${port}/studio/ping`, {
      signal: AbortSignal.timeout(timeoutMs),
    });
    if (!r.ok) return null;
    return await r.json();
  } catch {
    return null;
  }
}

export function sanitizeRecord(rec, activeInstanceId = null) {
  if (!rec) return null;
  const { session_token: _omit, ...pub } = rec;
  return {
    ...pub,
    active_in_mcp: activeInstanceId != null && rec.instance_id === activeInstanceId,
  };
}

export class StudioInstanceManager {
  constructor() {
    this.activeInstanceId = null;
    this.registryDir = getRegistryDir();
  }

  async discoverInstances() {
    let files = [];
    try {
      files = await readdir(this.registryDir);
    } catch {
      return [];
    }

    const jsonFiles = files.filter((f) => f.endsWith(".json"));
    const checked = await Promise.all(
      jsonFiles.map(async (fname) => {
        const full = path.join(this.registryDir, fname);
        let rec;
        try {
          rec = JSON.parse(await readFile(full, "utf-8"));
        } catch {
          await unlink(full).catch(() => {});
          return null;
        }
        if (!rec || !rec.instance_id || !rec.port || !isPidAlive(rec.pid)) {
          await unlink(full).catch(() => {});
          return null;
        }
        const host = rec.host || "127.0.0.1";
        const ping = await pingEndpoint(host, rec.port, 700);
        if (!ping?.ok || ping.instance_id !== rec.instance_id || ping.pid !== rec.pid) {
          if (!isPidAlive(rec.pid)) {
            await unlink(full).catch(() => {});
          }
          return null;
        }
        // Merge freshest live fields from /studio/ping
        return {
          ...rec,
          hwnd: ping.hwnd ?? rec.hwnd,
          project_name: ping.project_name ?? rec.project_name,
          project_path: ping.project_path ?? rec.project_path,
          vfx_path: ping.vfx_path ?? rec.vfx_path,
          window_title: ping.window_title ?? rec.window_title,
          window_state: ping.window_state ?? rec.window_state,
          workspace: ping.workspace ?? rec.workspace,
          show_home: ping.show_home ?? rec.show_home,
          unsaved_changes: ping.unsaved_changes ?? rec.unsaved_changes,
          last_active_ms: ping.last_active_ms ?? rec.last_active_ms,
          capabilities: ping.capabilities ?? rec.capabilities,
        };
      })
    );

    const live = checked.filter(Boolean);
    live.sort((a, b) => (b.last_active_ms || 0) - (a.last_active_ms || 0));
    if (this.activeInstanceId && !live.some((i) => i.instance_id === this.activeInstanceId)) {
      this.activeInstanceId = null;
    }
    return live;
  }

  pickBestVisible(live) {
    if (!live || live.length === 0) return null;
    const score = (inst) => {
      const ws = inst.window_state || {};
      let s = 0;
      if (ws.focused && ws.visible) s += 1000;
      if (ws.visible && !ws.minimized) s += 500;
      else if (ws.visible) s += 100;
      if (ws.render_ready) s += 50;
      if (ws.hwnd && ws.hwnd > 0) s += 20;
      return s;
    };
    const sorted = [...live].sort((a, b) => {
      const ds = score(b) - score(a);
      return ds !== 0 ? ds : (b.last_active_ms || 0) - (a.last_active_ms || 0);
    });
    return sorted[0];
  }

  async resolveTarget(explicitSelector = null, { requireConnected = false } = {}) {
    const live = await this.discoverInstances();
    if (explicitSelector != null && String(explicitSelector).trim() !== "") {
      const q = String(explicitSelector).trim();
      const found =
        live.find((i) => i.instance_id === q) ||
        live.find((i) => String(i.pid) === q) ||
        live.find((i) => String(i.hwnd) === q) ||
        live.find((i) => String(i.port) === q) ||
        live.find((i) => (i.project_name || "").toLowerCase() === q.toLowerCase());
      if (!found) {
        const avail = live.map((i) => `${i.instance_id}(pid=${i.pid},proj=${i.project_name})`).join(", ");
        throw new Error(`Instância '${q}' não encontrada ou encerrada. Vivas: [${avail}]`);
      }
      return found;
    }

    if (this.activeInstanceId) {
      const bound = live.find((i) => i.instance_id === this.activeInstanceId);
      if (!bound) {
        this.activeInstanceId = null;
        throw new Error("A instância conectada nesta sessão foi encerrada. Liste ou conecte outra instância.");
      }
      return bound;
    }

    if (requireConnected) {
      throw new Error("Nenhuma instância conectada nesta sessão.");
    }

    const best = this.pickBestVisible(live);
    if (!best) return null;
    this.activeInstanceId = best.instance_id;
    return best;
  }

  async connect(selector) {
    const live = await this.discoverInstances();
    if (live.length === 0) {
      throw new Error("Nenhuma instância viva do Sculta Studio encontrada.");
    }
    let chosen = null;
    if (selector != null && String(selector).trim() !== "") {
      const q = String(selector).trim();
      chosen =
        live.find((i) => i.instance_id === q) ||
        live.find((i) => String(i.pid) === q) ||
        live.find((i) => String(i.hwnd) === q) ||
        live.find((i) => String(i.port) === q) ||
        live.find((i) => (i.project_name || "").toLowerCase().includes(q.toLowerCase()));
      if (!chosen) {
        throw new Error(`Instância '${q}' não encontrada entre as ${live.length} instâncias vivas.`);
      }
    } else {
      chosen = this.pickBestVisible(live);
    }
    this.activeInstanceId = chosen.instance_id;
    return chosen;
  }

  disconnect() {
    const prev = this.activeInstanceId;
    this.activeInstanceId = null;
    return prev;
  }

  async launchInstance(opts = {}) {
    const cliArgs = [];
    if (typeof opts.path === "string" && opts.path.trim()) {
      cliArgs.push("--open", opts.path.trim());
    }
    if (typeof opts.vfx_path === "string" && opts.vfx_path.trim()) {
      cliArgs.push("--vfx", opts.vfx_path.trim());
    }
    if (typeof opts.workspace === "string" && opts.workspace.trim()) {
      cliArgs.push("--workspace", opts.workspace.trim());
    }
    if (opts.maximize) cliArgs.push("--maximize");
    if (opts.visible === false || opts.hidden) cliArgs.push("--hidden");
    if (opts.show_grid === false) cliArgs.push("--no-grid");
    if (opts.no_auto_load) cliArgs.push("--no-auto-load");
    if (opts.play) cliArgs.push("--play");
    if (Number.isInteger(opts.port) && opts.port > 0) {
      cliArgs.push("--port", String(opts.port));
    }

    const child = spawn(DEFAULT_STUDIO_BIN, cliArgs, {
      detached: true,
      stdio: "ignore",
      windowsHide: Boolean(opts.visible === false || opts.hidden),
    });
    await new Promise((resolve, reject) => {
      child.once("error", reject);
      child.once("spawn", resolve);
    });
    const childPid = child.pid;
    child.unref();

    const deadline = Date.now() + 18000;
    let found = null;
    while (Date.now() < deadline) {
      await new Promise((r) => setTimeout(r, 220));
      const live = await this.discoverInstances();
      const cand = live.find((i) => i.pid === childPid);
      if (cand && (opts.hidden || opts.visible === false || cand.hwnd > 0)) {
        found = cand;
        break;
      }
      if (cand) found = cand;
    }
    if (!found) {
      throw new Error(`Sculta Studio (PID ${childPid}) iniciou mas não registrou bridge MCP em 18s.`);
    }
    this.activeInstanceId = found.instance_id;
    return found;
  }

  async callInstance(inst, prefix, action, payload = {}, timeoutMs = 45000) {
    const host = inst.host || "127.0.0.1";
    const url = `http://${host}:${inst.port}/${prefix}/${encodeURIComponent(action)}`;
    const isPing = prefix === "studio" && (action === "ping" || action === "identity");
    const r = await fetch(url, {
      method: isPing ? "GET" : "POST",
      headers: {
        "X-Sculta-Token": inst.session_token,
        ...(isPing ? {} : { "Content-Type": "application/json" }),
      },
      body: isPing ? undefined : JSON.stringify(payload ?? {}),
      signal: AbortSignal.timeout(timeoutMs),
    });
    const json = await r.json();
    return {
      ok: r.ok && json?.ok !== false,
      status: r.status,
      json,
    };
  }
}
