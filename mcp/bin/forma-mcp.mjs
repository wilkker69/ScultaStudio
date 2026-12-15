#!/usr/bin/env node
// Adapted for Sculta Studio from forma-3d 0.4.6. See ../NOTICE.md.
import { readFileSync } from "node:fs";
import { appendFile, mkdir, readFile, stat, writeFile } from "node:fs/promises";
import { dirname, extname } from "node:path";
import { performance } from "node:perf_hooks";
import { createInterface } from "node:readline";
import { loadForma } from "forma-3d";
import { writeBlendFromGlbBytes } from "./blend-bridge.mjs";
import { bakeAnimationsIntoGlb } from "./glb-anim.mjs";
import { sanitizeRecord, StudioInstanceManager } from "./studio-manager.mjs";

const VERSION = JSON.parse(
  readFileSync(new URL("../package.json", import.meta.url), "utf-8")
).version;

function buildToolsSchema(specPipe) {
  return [
    {
      name: "eval",
      description: `Run Forma-Pipe (strict=true default auto-rolls back; auto-lints; out[] exports + inline PNG).\n${specPipe}`,
      inputSchema: {
        type: "object",
        properties: {
          code: { type: "string" },
          strict: { type: "boolean" },
          out: {
            type: "array",
            items: { type: "string" },
            description: "Export/render paths (.png returns inline).",
          },
          part: { type: "string" },
          scene: { type: "boolean", description: "All parts." },
          size: { type: "integer" },
          view: {
            type: "string",
            enum: ["quad", "front", "back", "right", "left", "top", "iso"],
          },
          sync_studio: { type: "boolean", description: "Automatically sync resulting Forma scene GLB into connected Sculta Studio instance." },
          instance_id: { type: "string", description: "Target Studio instance_id when sync_studio=true." },
          preserve_materials: { type: "boolean" },
          preserve_animations: { type: "boolean" },
          preserve_vfx: { type: "boolean" },
        },
        required: ["code"],
      },
    },
    {
      name: "inspect",
      description: "Scene invariants, single-part features, full lint/contacts, or topic spec.",
      inputSchema: {
        type: "object",
        properties: {
          topic: {
            type: "string",
            enum: ["deform", "curves", "uv", "normals", "remesh", "scene"],
            description: "Spec topic.",
          },
          part: { type: "string" },
          lint: { type: "boolean" },
        },
      },
    },
    {
      name: "tx",
      description: "CoW snapshot (eval strict=true already auto-rolls back errors).",
      inputSchema: {
        type: "object",
        properties: {
          action: { type: "string", enum: ["checkpoint", "rollback", "undo", "reset"] },
          tag: { type: "string" },
          instance_id: { type: "string" },
          sync_studio: { type: "boolean" },
        },
        required: ["action"],
      },
    },
    {
      name: "animate",
      description:
        "Bake Blender-compatible glTF 2.0 animations into the active scene or an existing GLB (`in_glb`). " +
        "Supports `__root__`, exact node names, wildcard patterns (`smoke_*`, `pine_*_foliage`), auto bounding-box pivot wrapping, `stagger`, and `EASE|LINEAR|STEP` interpolation. " +
        "Schema: `clips: [{name, loop?: true, tracks: [{node, pivot?: 'auto'|'center'|'origin'|[x,y,z], relative?: true, interpolation?: 'EASE'|'LINEAR'|'STEP', stagger?: number, keyframes: [{t, pos?: [x,y,z], rot?: [rxDeg,ryDeg,rzDeg], scale?: [sx,sy,sz]}]}]}]`. Exports `.glb` and/or `.blend`.",
      inputSchema: {
        type: "object",
        properties: {
          clips: { type: "array", items: { type: "object" } },
          fps: { type: "integer", description: "Default 30." },
          in_glb: { type: "string", description: "Optional existing GLB to animate instead of current session scene." },
          out: {
            oneOf: [{ type: "string" }, { type: "array", items: { type: "string" } }],
            description: "Output .glb and/or .blend path(s).",
          },
          save_spec: {
            oneOf: [{ type: "string" }, { type: "boolean" }],
            description: "Optional .anim.json path (or true for sibling <out>.anim.json).",
          },
          sync_studio: { type: "boolean", description: "Sync baked GLB animation directly into connected Sculta Studio instance." },
          instance_id: { type: "string" },
        },
        required: ["clips", "out"],
      },
    },
    {
      name: "export",
      description: "Export .glb/.step/.3mf/.stl/.obj/.svg/.blend/.png (PNGs return inline).",
      inputSchema: {
        type: "object",
        properties: {
          path: { type: "string" },
          paths: { type: "array", items: { type: "string" } },
          part: { type: "string" },
          scene: { type: "boolean", description: "All parts." },
          size: { type: "integer", description: "PNG px." },
          view: { type: "string", description: "quad|front|back|right|left|top|iso" },
        },
      },
    },
    {
      name: "studio",
      description:
        "Discover, connect to, and control Sculta Studio desktop instances with per-HWND window control and session auth. " +
        "Instance actions: instances, active_instance, connect, disconnect, capabilities. " +
        "Window & project actions: open_project (single-call open + wait_ready), open, ensure_running, window_state, focus, maximize, minimize, restore, fullscreen, wait_ready. " +
        "Editor/scene actions: workspace, panels, viewport, lighting, post_processing, graphics_profile, state, load, import, select, camera, capture (inline PNG), capture_ui (inline PNG), capture_sequence, references, diagnostics, transform, material, edit_mesh, timeline, uv, forma_eval, sync_forma, tx, export.",
      inputSchema: {
        type: "object",
        properties: {
          action: {
            type: "string",
            enum: [
              "instances",
              "active_instance",
              "connect",
              "disconnect",
              "window_state",
              "open_project",
              "open",
              "ensure_running",
              "focus",
              "maximize",
              "minimize",
              "restore",
              "fullscreen",
              "workspace",
              "panels",
              "viewport",
              "lighting",
              "post_processing",
              "graphics_profile",
              "wait_ready",
              "capabilities",
              "ping",
              "state",
              "load",
              "import",
              "select",
              "camera",
              "capture",
              "capture_ui",
              "capture_sequence",
              "references",
              "diagnostics",
              "transform",
              "material",
              "edit_mesh",
              "timeline",
              "uv",
              "forma_eval",
              "sync_forma",
              "tx",
              "export",
            ],
          },
          instance_id: { type: "string", description: "Optional target instance_id/pid/hwnd/project_name (defaults to connected visible instance)." },
          params: { type: "object", description: "Action arguments." },
        },
        required: ["action"],
      },
    },
    {
      name: "vfx",
      description:
        "Create, control, animate, inspect, and export real-time GPU/procedural anime VFX in the target Sculta Studio instance. " +
        "Accepts optional instance_id to target a specific window.",
      inputSchema: {
        type: "object",
        properties: {
          action: {
            type: "string",
            enum: [
              "create",
              "list",
              "inspect",
              "update",
              "remove",
              "duplicate",
              "attach",
              "detach",
              "emitter_create",
              "emitter_update",
              "material",
              "gradient",
              "curve",
              "graph",
              "preset",
              "play",
              "pause",
              "stop",
              "seek",
              "capture",
              "diagnostics",
              "export",
            ],
          },
          instance_id: { type: "string", description: "Optional target Studio instance_id/pid/project_name." },
          name: { type: "string", description: "Effect name" },
          preset: { type: "string", description: "Preset id/name (e.g. shadow_aura, cosmic_energy, procedural_electricity)" },
          target: { type: "string", description: "Attach target: Character, Head, RightHand, LeftHand, Feet, Bone:..., Surface:..., Global" },
          effect: { description: "Effect name or index for edit/inspect/attach/remove" },
          effect_index: { type: "integer" },
          emitter_index: { type: "integer" },
          params: { type: "object", description: "VFX parameters: color, secondary_color, intensity, radius, particles, turbulence, lightning, bloom, loop, seed" },
          material: { type: "object" },
          gradient: { type: "object" },
          curve: { type: "object" },
          graph: { type: "object" },
          stops: { type: "array" },
          keys: { type: "array" },
          op: { type: "string" },
          time: { type: "number" },
          width: { type: "integer" },
          height: { type: "integer" },
          transparent: { type: "boolean" },
          save_path: { type: "string" },
          format: { type: "string" },
          path: { type: "string" },
          fps: { type: "integer" },
          frames: { type: "integer" },
        },
        required: ["action"],
      },
    },
  ];
}

function parseLogPath(argv, envLog) {
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--log" && i + 1 < argv.length) {
      const val = argv[i + 1].trim();
      if (val) return val;
    } else if (argv[i].startsWith("--log=")) {
      const val = argv[i].slice("--log=".length).trim();
      if (val) return val;
    }
  }
  const envVal = typeof envLog === "string" ? envLog.trim() : "";
  return envVal || null;
}

function collectEvalOutPaths(args) {
  if (args?.out == null) return [];
  if (typeof args.out === "string") {
    const s = args.out.trim();
    if (!s) throw new Error("'out' path must be non-empty");
    return [s];
  }
  if (!Array.isArray(args.out)) {
    throw new Error("'out' must be a path string or array of path strings");
  }
  const out = [];
  for (const item of args.out) {
    if (typeof item !== "string" || !item.trim()) {
      throw new Error("every entry in 'out' must be a non-empty string");
    }
    const s = item.trim();
    if (!out.includes(s)) out.push(s);
  }
  return out;
}

function collectExportPaths(args) {
  const out = [];
  if (args?.path !== undefined) {
    if (typeof args.path !== "string" || !args.path.trim()) {
      throw new Error("'path' must be a non-empty string");
    }
    out.push(args.path.trim());
  }
  if (args?.paths !== undefined) {
    if (!Array.isArray(args.paths)) {
      throw new Error("'paths' must be an array of non-empty strings");
    }
    for (const item of args.paths) {
      if (typeof item !== "string" || !item.trim()) {
        throw new Error("every entry in 'paths' must be a non-empty string");
      }
      const s = item.trim();
      if (!out.includes(s)) out.push(s);
    }
  }
  if (out.length === 0) {
    throw new Error("missing 'path' or non-empty 'paths'");
  }
  return out;
}

async function exportSinglePath(session, p, { part, isScene, size, view }) {
  const parent = dirname(p);
  if (parent && parent !== ".") {
    await mkdir(parent, { recursive: true });
  }
  const ext = extname(p).replace(/^\./, "").toLowerCase();
  if (isScene) {
    const partsCount = Object.keys(session.inspect().parts ?? {}).length;
    if (ext === "png") {
      const t0 = performance.now();
      const bytes = session.exportViewPngBytes({ size, view, scene: true });
      await writeFile(p, bytes);
      const ms = performance.now() - t0;
      return [
        `OK rendered ${size}x${size} scene ${view} preview '${p}' (parts=${partsCount}) [${ms.toFixed(2)}ms]`,
        bytes,
      ];
    }
    if (ext === "svg") {
      const t0 = performance.now();
      const svg = session.exportSceneSvg();
      await writeFile(p, svg, "utf-8");
      const ms = performance.now() - t0;
      return [
        `OK drew scene engineering blueprint '${p}' (parts=${partsCount}) [${ms.toFixed(2)}ms]`,
        null,
      ];
    }
    if (ext === "blend") {
      await writeBlendFromGlbBytes(session.exportSceneBytes("glb"), p);
      const byteLen = (await stat(p)).size;
      return [`OK exported multi-node scene '${p}' (${byteLen} bytes, parts=${partsCount})`, null];
    }
    const bytes = session.exportSceneBytes(ext);
    await writeFile(p, bytes);
    return [`OK exported multi-node scene '${p}' (${bytes.length} bytes, parts=${partsCount})`, null];
  }

  const t0 = performance.now();
  if (ext === "png") {
    const bytes = session.exportViewPngBytes({ part, size, view, scene: false });
    await writeFile(p, bytes);
    const ms = performance.now() - t0;
    return [`OK rendered ${size}x${size} ${view} preview '${p}' [${ms.toFixed(2)}ms]`, bytes];
  }
  if (ext === "blend") {
    await writeBlendFromGlbBytes(session.exportBytes("glb", { part }), p);
  } else {
    const writtenBytes = session.exportBytes(ext, { part, size });
    await writeFile(p, writtenBytes);
  }
  const ms = performance.now() - t0;
  if (ext === "svg") {
    return [`OK drew engineering blueprint '${p}' [${ms.toFixed(2)}ms]`, null];
  }
  const inv = session.invariants(part);
  const volume = Number(inv.volume);
  const volumeText = volume > 0 && volume < 0.001 ? volume.toExponential(2) : volume.toFixed(3);
  return [
    `OK exported '${p}' V=${inv.verts} F=${inv.faces} WT=${inv.watertight ? "ok" : "BAD"} NM=${inv.non_manifold_edges} vol=${volumeText}`,
    null,
  ];
}

function multiPartSingleExportNote(session, part, isScene) {
  if (isScene || part) return null;
  const sync = session.syncStatus();
  const count = Number(sync.parts ?? 0);
  if (count <= 1) return null;
  const last = sync.last_part || "last";
  return `NOTE: exported last part '${last}' only (parts=${count}); pass scene=true for all parts`;
}

async function preloadLocalAssets(session, code) {
  const re = /\b(?:load|import)\s*\(\s*(?:(?:path|file)\s*=\s*)?["']([^"']+)["']/g;
  const seen = new Set();
  for (const m of code.matchAll(re)) {
    const key = m[1].trim();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    try {
      const bytes = await readFile(key);
      session.insertAsset(key, bytes);
    } catch {
      // Let Forma's own load() report missing/invalid files cleanly
    }
  }
}

async function pushGlbBytesToStudio(studioMgr, formaState, session, glbBytes, opts = {}) {
  const inst = await studioMgr.resolveTarget(opts.instance_id, { requireConnected: false });
  if (!inst) {
    return { synced: false, error: "Nenhuma instância viva do Sculta Studio encontrada para sincronizar." };
  }
  const syncRes = await studioMgr.callInstance(
    inst,
    "studio",
    "sync_scene_glb",
    {
      glb_base64: Buffer.from(glbBytes).toString("base64"),
      name: opts.name || "Forma_Synced",
      forma_code: opts.forma_code,
      mode: opts.mode || "replace",
      preserve_materials: opts.preserve_materials !== false,
      preserve_animations: opts.preserve_animations !== false,
      preserve_vfx: opts.preserve_vfx !== false,
    },
    45000
  );
  if (syncRes.ok) {
    try {
      formaState.studioSyncedRev = session.syncStatus().rev;
    } catch {}
    formaState.lastSyncedInstanceId = inst.instance_id;
  }
  return {
    synced: syncRes.ok,
    instance_id: inst.instance_id,
    pid: inst.pid,
    port: inst.port,
    result: syncRes.json,
  };
}

async function formatSceneContext(session, studioMgr, formaState, engineTag = "forma_wasm", syncedNow = null) {
  let sync = { rev: 0, parts: 0, last_part: "" };
  try {
    sync = session.syncStatus();
  } catch {}
  let activeInst = null;
  try {
    const live = await studioMgr.discoverInstances();
    activeInst = studioMgr.activeInstanceId
      ? live.find((i) => i.instance_id === studioMgr.activeInstanceId)
      : studioMgr.pickBestVisible(live);
  } catch {}
  const studioLabel = activeInst
    ? `${activeInst.instance_id}(pid=${activeInst.pid},port=${activeInst.port},proj=${activeInst.project_name})`
    : "none";
  const isSynced = syncedNow != null ? syncedNow : formaState.studioSyncedRev === sync.rev && Boolean(activeInst);
  return `[scene_context] engine=${engineTag} rev=r${sync.rev} parts=${sync.parts ?? 0} last_part=${sync.last_part || "-"} synced_studio=${isSynced} active_studio=${studioLabel}`;
}

async function handleToolCall(engine, session, studioMgr, formaState, name, args) {
  try {
    if (name === "eval") {
      if (typeof args?.code !== "string") {
        return [true, "ERR: missing 'code' string", []];
      }
      const outPaths = collectEvalOutPaths(args);
      const strict = args.strict == null ? true : Boolean(args.strict);
      await preloadLocalAssets(session, args.code);
      const obs = session.eval(args.code, { strict });
      const lines = [obs.text];
      const critique = session.lint().critique;
      if (typeof critique === "string" && critique.length > 0) {
        lines.push(critique);
      }
      let syncedNow = false;
      if (args.sync_studio === true) {
        const bytes = session.exportSceneBytes("glb");
        const sr = await pushGlbBytesToStudio(studioMgr, formaState, session, bytes, {
          instance_id: args.instance_id,
          name: "Forma_Eval",
          forma_code: args.code,
          preserve_materials: args.preserve_materials,
          preserve_animations: args.preserve_animations,
          preserve_vfx: args.preserve_vfx,
        });
        syncedNow = sr.synced;
        lines.push(
          sr.synced
            ? `OK synced to Studio ${sr.instance_id} (pid=${sr.pid}, port=${sr.port})`
            : `WARN studio sync skipped/failed: ${sr.error || sr.result?.error}`
        );
      }
      if (outPaths.length === 0) {
        lines.push(await formatSceneContext(session, studioMgr, formaState, syncedNow ? "forma_wasm+studio" : "forma_wasm", syncedNow));
        return [false, lines.join("\n"), []];
      }
      const part = typeof args.part === "string" ? args.part.trim() : "";
      const isScene = args.scene === true;
      const size = Number.isInteger(args.size) ? args.size : 512;
      const view =
        typeof args.view === "string" && args.view.trim().length > 0 ? args.view.trim() : "quad";
      const pngs = [];
      for (const p of outPaths) {
        try {
          const [msg, pngBytes] = await exportSinglePath(session, p, { part, isScene, size, view });
          lines.push(msg);
          if (pngBytes) pngs.push(pngBytes);
        } catch (exportErr) {
          const detail = exportErr instanceof Error ? exportErr.message : String(exportErr);
          const rev = session.syncStatus().rev;
          lines.push(`ERR: export '${p}' failed after eval succeeded (scene at r${rev}): ${detail}`);
          return [true, lines.join("\n"), []];
        }
      }
      const note = multiPartSingleExportNote(session, part, isScene);
      if (note) lines.push(note);
      lines.push(await formatSceneContext(session, studioMgr, formaState, syncedNow ? "forma_wasm+studio" : "forma_wasm", syncedNow));
      return [false, lines.join("\n"), pngs];
    }
    if (name === "inspect") {
      let body;
      if (typeof args?.topic === "string" && args.topic.trim().length > 0) {
        body = engine.specTopic(args.topic);
      } else if (args?.lint === true) {
        body = session.lint().text;
      } else if (typeof args?.part === "string" && args.part.trim().length > 0) {
        const partName = args.part.trim();
        const obsText = session.inspectPart(partName);
        const featText = session.features(partName).text;
        body = `${obsText}\n${featText}`;
      } else {
        body = session.inspect().text;
      }
      const ctxLine = await formatSceneContext(session, studioMgr, formaState, "forma_wasm");
      return [false, `${body}\n${ctxLine}`, []];
    }
    if (name === "tx") {
      const action = typeof args?.action === "string" ? args.action : "";
      const tag = typeof args?.tag === "string" ? args.tag : "default";
      const msg = session.tx(action, tag);
      let extra = "";
      let syncedNow = null;
      if (args?.sync_studio === true) {
        const bytes = session.exportSceneBytes("glb");
        const sr = await pushGlbBytesToStudio(studioMgr, formaState, session, bytes, {
          instance_id: args.instance_id,
          name: `Forma_Tx_${action}`,
        });
        syncedNow = sr.synced;
        extra = sr.synced ? `\nOK synced to Studio ${sr.instance_id}` : `\nWARN sync failed: ${sr.error || sr.result?.error}`;
      }
      const ctxLine = await formatSceneContext(session, studioMgr, formaState, syncedNow ? "forma_wasm+studio" : "forma_wasm", syncedNow);
      return [false, `${msg}${extra}\n${ctxLine}`, []];
    }
    if (name === "export") {
      const paths = collectExportPaths(args);
      const part = typeof args.part === "string" ? args.part.trim() : "";
      const isScene = args.scene === true;
      const size = Number.isInteger(args.size) ? args.size : 512;
      const view =
        typeof args.view === "string" && args.view.trim().length > 0 ? args.view.trim() : "quad";
      const lines = [];
      const pngs = [];
      for (const p of paths) {
        const [msg, pngBytes] = await exportSinglePath(session, p, { part, isScene, size, view });
        lines.push(msg);
        if (pngBytes) pngs.push(pngBytes);
      }
      const note = multiPartSingleExportNote(session, part, isScene);
      if (note) lines.push(note);
      lines.push(await formatSceneContext(session, studioMgr, formaState, "forma_wasm"));
      return [false, lines.join("\n"), pngs];
    }
    if (name === "animate") {
      if (!Array.isArray(args?.clips) || args.clips.length === 0) {
        return [true, "ERR: missing non-empty 'clips' array", []];
      }
      const outPaths = collectEvalOutPaths(args);
      if (outPaths.length === 0) {
        return [true, "ERR: missing 'out' (.glb or .blend path)", []];
      }
      const fps = Number.isInteger(args.fps) && args.fps > 0 ? args.fps : 30;
      const spec = { fps, clips: args.clips };
      const t0 = performance.now();
      const srcBytes =
        typeof args.in_glb === "string" && args.in_glb.trim()
          ? await readFile(args.in_glb.trim())
          : session.exportSceneBytes("glb");
      const { glbBytes, summary } = bakeAnimationsIntoGlb(srcBytes, spec);
      const lines = [];
      for (const p of outPaths) {
        const parent = dirname(p);
        if (parent && parent !== ".") await mkdir(parent, { recursive: true });
        const ext = extname(p).replace(/^\./, "").toLowerCase();
        if (ext === "blend") {
          await writeBlendFromGlbBytes(glbBytes, p);
        } else {
          await writeFile(p, glbBytes);
        }
        lines.push(
          `OK baked ${summary.clips} clip(s) (${summary.channels} channels, ${summary.keyframes} keys) -> '${p}'`
        );
      }
      if (args.save_spec) {
        const specPath =
          typeof args.save_spec === "string" && args.save_spec.trim()
            ? args.save_spec.trim()
            : outPaths[0].replace(/\.(glb|blend)$/i, ".anim.json");
        const spParent = dirname(specPath);
        if (spParent && spParent !== ".") await mkdir(spParent, { recursive: true });
        await writeFile(specPath, JSON.stringify(spec, null, 2) + "\n", "utf-8");
        lines.push(`OK saved animation spec '${specPath}'`);
      }
      if (summary.missingNodes.length > 0) {
        lines.push(`WARN unmatched nodes: ${summary.missingNodes.join(", ")}`);
      }
      let syncedNow = false;
      if (args.sync_studio === true) {
        const sr = await pushGlbBytesToStudio(studioMgr, formaState, session, glbBytes, {
          instance_id: args.instance_id,
          name: "Forma_Animated",
          preserve_animations: false,
          preserve_materials: true,
          preserve_vfx: true,
        });
        syncedNow = sr.synced;
        lines.push(
          sr.synced
            ? `OK synced animated GLB to Studio ${sr.instance_id}`
            : `WARN studio sync failed: ${sr.error || sr.result?.error}`
        );
      }
      const ms = performance.now() - t0;
      lines.push(`elapsed=${ms.toFixed(2)}ms matched=${summary.matchedNodes.length}`);
      lines.push(await formatSceneContext(session, studioMgr, formaState, syncedNow ? "forma_wasm+studio" : "forma_wasm", syncedNow));
      return [false, lines.join("\n"), []];
    }
    if (name === "studio") {
      const action = typeof args?.action === "string" ? args.action.trim() : "";
      if (!action) {
        return [true, "ERR: missing 'action' string", []];
      }
      const params = { ...(args?.params ?? {}) };
      const explicitId = args?.instance_id ?? params.instance_id ?? params.selector;

      if (action === "instances") {
        const live = await studioMgr.discoverInstances();
        return [
          false,
          JSON.stringify(
            {
              ok: true,
              count: live.length,
              active_instance_id: studioMgr.activeInstanceId,
              instances: live.map((r) => sanitizeRecord(r, studioMgr.activeInstanceId)),
            },
            null,
            2
          ),
          [],
        ];
      }

      if (action === "active_instance") {
        const live = await studioMgr.discoverInstances();
        const bound = studioMgr.activeInstanceId
          ? live.find((i) => i.instance_id === studioMgr.activeInstanceId) || null
          : null;
        const suggested = studioMgr.pickBestVisible(live);
        return [
          false,
          JSON.stringify(
            {
              ok: true,
              connected: Boolean(bound),
              active_instance_id: studioMgr.activeInstanceId,
              instance: sanitizeRecord(bound, studioMgr.activeInstanceId),
              suggested_visible: sanitizeRecord(suggested, studioMgr.activeInstanceId),
            },
            null,
            2
          ),
          [],
        ];
      }

      if (action === "connect") {
        const selector =
          explicitId ?? params.pid ?? params.hwnd ?? params.port ?? params.project ?? params.name;
        const inst = await studioMgr.connect(selector);
        return [
          false,
          JSON.stringify(
            {
              ok: true,
              connected: true,
              active_instance_id: inst.instance_id,
              instance: sanitizeRecord(inst, inst.instance_id),
            },
            null,
            2
          ),
          [],
        ];
      }

      if (action === "disconnect") {
        const prev = studioMgr.disconnect();
        return [
          false,
          JSON.stringify({ ok: true, disconnected: prev, active_instance_id: null }, null, 2),
          [],
        ];
      }

      if (action === "open_project") {
        const wantNew = params.new_instance === true;
        const live = await studioMgr.discoverInstances();
        let inst = null;
        let launched = false;
        if (wantNew || (!explicitId && live.length === 0)) {
          inst = await studioMgr.launchInstance({
            workspace: params.workspace,
            maximize: params.maximize,
            visible: params.visible,
            hidden: params.hidden,
            show_grid: params.show_grid,
            no_auto_load: true,
            port: params.port,
          });
          launched = true;
        } else {
          inst = await studioMgr.resolveTarget(explicitId);
          if (!inst) {
            inst = await studioMgr.launchInstance({
              workspace: params.workspace,
              maximize: params.maximize,
              visible: params.visible,
              hidden: params.hidden,
              show_grid: params.show_grid,
              no_auto_load: true,
              port: params.port,
            });
            launched = true;
          }
        }
        const openPayload = {
          ...params,
          wait_ready: params.wait_ready !== false,
        };
        const res = await studioMgr.callInstance(inst, "studio", "open_project", openPayload, 65000);
        const liveAfter = await studioMgr.discoverInstances();
        const refreshed = liveAfter.find((i) => i.instance_id === inst.instance_id) || inst;
        const out = {
          ...res.json,
          launched,
          reused: !launched,
          instance: sanitizeRecord(refreshed, studioMgr.activeInstanceId),
        };
        return [!res.ok, JSON.stringify(out, null, 2), []];
      }

      if (action === "open" || action === "ensure_running") {
        const live = await studioMgr.discoverInstances();
        let inst = null;
        let launched = false;
        if (params.new_instance === true || (!explicitId && live.length === 0)) {
          inst = await studioMgr.launchInstance(params);
          launched = true;
        } else {
          inst = await studioMgr.resolveTarget(explicitId);
          if (!inst) {
            inst = await studioMgr.launchInstance(params);
            launched = true;
          } else if (typeof params.path === "string" && params.path.trim()) {
            const loadRes = await studioMgr.callInstance(
              inst,
              "studio",
              "open_project",
              { ...params, wait_ready: true },
              65000
            );
            if (!loadRes.ok) {
              return [true, JSON.stringify(loadRes.json, null, 2), []];
            }
          }
        }
        if (action === "open" || params.focus === true) {
          await studioMgr.callInstance(inst, "studio", "focus", {}, 15000);
        }
        const readyRes = await studioMgr.callInstance(inst, "studio", "wait_ready", {}, 20000);
        const liveAfter = await studioMgr.discoverInstances();
        const refreshed = liveAfter.find((i) => i.instance_id === inst.instance_id) || inst;
        return [
          false,
          JSON.stringify(
            {
              ok: true,
              launched,
              reused: !launched,
              bin: process.env.SCULTA_STUDIO_BIN || "sculta-studio.exe",
              instance_id: refreshed.instance_id,
              pid: refreshed.pid,
              hwnd: refreshed.hwnd,
              port: refreshed.port,
              window_state: readyRes.json?.window_state ?? refreshed.window_state,
              scene_name: readyRes.json?.project_name ?? refreshed.project_name,
              project_path: readyRes.json?.project_path ?? refreshed.project_path,
              objects: readyRes.json?.objects ?? 0,
              instance: sanitizeRecord(refreshed, studioMgr.activeInstanceId),
            },
            null,
            2
          ),
          [],
        ];
      }

      if (action === "sync_forma") {
        const inst = await studioMgr.resolveTarget(explicitId);
        if (!inst) {
          return [true, "ERR: nenhuma instância do Sculta Studio ativa para sync_forma.", []];
        }
        const dir = String(params.direction || "status").toLowerCase();
        if (dir === "push") {
          const bytes = session.exportSceneBytes("glb");
          const sr = await pushGlbBytesToStudio(studioMgr, formaState, session, bytes, {
            instance_id: inst.instance_id,
            name: params.name || "Forma_Synced",
            mode: params.mode || "replace",
            preserve_materials: params.preserve_materials,
            preserve_animations: params.preserve_animations,
            preserve_vfx: params.preserve_vfx,
          });
          return [
            !sr.synced,
            JSON.stringify({ ok: sr.synced, direction: "push", ...sr, forma_rev: session.syncStatus().rev }, null, 2),
            [],
          ];
        }
        if (dir === "pull") {
          const pullRes = await studioMgr.callInstance(inst, "studio", "export_glb_bytes", {}, 45000);
          if (!pullRes.ok || typeof pullRes.json?.glb_base64 !== "string") {
            return [true, JSON.stringify(pullRes.json, null, 2), []];
          }
          const raw = Buffer.from(pullRes.json.glb_base64, "base64");
          session.insertAsset("__studio_active__.glb", raw);
          formaState.loadedFromStudio = inst.instance_id;
          const outMeta = { ...pullRes.json };
          delete outMeta.glb_base64;
          return [
            false,
            JSON.stringify(
              {
                ok: true,
                direction: "pull",
                forma_asset_key: "__studio_active__.glb",
                bytes: raw.length,
                instance_id: inst.instance_id,
                ...outMeta,
              },
              null,
              2
            ),
            [],
          ];
        }
        const stRes = await studioMgr.callInstance(inst, "studio", "state", {}, 15000);
        return [
          false,
          JSON.stringify(
            {
              ok: true,
              direction: "status",
              forma: session.syncStatus(),
              forma_sync_state: formaState,
              studio_instance: sanitizeRecord(inst, studioMgr.activeInstanceId),
              studio_scene: {
                scene_name: stRes.json?.scene_name,
                source_path: stRes.json?.source_path,
                objects: Array.isArray(stRes.json?.objects) ? stRes.json.objects.length : 0,
                materials: Array.isArray(stRes.json?.materials) ? stRes.json.materials.length : 0,
                animations: Array.isArray(stRes.json?.animations) ? stRes.json.animations.length : 0,
                vfx_effects: stRes.json?.vfx_effects ?? 0,
              },
            },
            null,
            2
          ),
          [],
        ];
      }

      const inst = await studioMgr.resolveTarget(explicitId);
      if (!inst) {
        return [
          true,
          "ERR: nenhuma instância do Sculta Studio em execução. Use studio({action: 'open_project', ...}) ou studio({action: 'open'}) primeiro.",
          [],
        ];
      }
      const timeoutMs =
        action === "wait_ready" || action === "capture_sequence" || action === "export" ? 65000 : 35000;
      const { ok, json } = await studioMgr.callInstance(inst, "studio", action, params, timeoutMs);
      const pngs = [];
      const hasPng =
        (action === "capture" ||
          action === "capture_ui" ||
          action === "capture_sequence" ||
          (action === "references" && params?.subaction === "view")) &&
        json?.ok &&
        typeof json?.base64 === "string";
      if (hasPng) {
        pngs.push(Uint8Array.from(Buffer.from(json.base64, "base64")));
        delete json.base64;
      }
      return [!ok, JSON.stringify(json, null, 2), pngs];
    }
    if (name === "vfx") {
      const action = typeof args?.action === "string" ? args.action.trim() : "";
      if (!action) {
        return [true, "ERR: missing 'action' string for vfx tool", []];
      }
      const explicitId = args?.instance_id ?? args?.params?.instance_id;
      let inst = await studioMgr.resolveTarget(explicitId);
      if (!inst && (action === "create" || action === "preset" || action === "list") && !explicitId) {
        inst = await studioMgr.launchInstance({ visible: true, workspace: "VFX" });
      }
      if (!inst) {
        return [true, "ERR: nenhuma instância do Sculta Studio ativa para vfx.", []];
      }
      const bodyPayload = { ...(args ?? {}) };
      delete bodyPayload.action;
      delete bodyPayload.instance_id;
      const timeoutMs = action === "export" ? 65000 : 35000;
      const { ok, json } = await studioMgr.callInstance(inst, "vfx", action, bodyPayload, timeoutMs);
      const pngs = [];
      if (action === "capture" && json?.ok && typeof json?.base64 === "string") {
        pngs.push(Uint8Array.from(Buffer.from(json.base64, "base64")));
        delete json.base64;
      }
      return [!ok, JSON.stringify(json, null, 2), pngs];
    }
    return [true, `ERR: unknown tool '${name}' (valid: eval, inspect, tx, export, animate, studio, vfx)`, []];
  } catch (err) {
    return [true, `ERR: ${err instanceof Error ? err.message : String(err)}`, []];
  }
}

async function appendJournal(logPath, recSeq, tool, args, session, isError, text, pngs, ms) {
  try {
    const parent = dirname(logPath);
    if (parent && parent !== ".") {
      await mkdir(parent, { recursive: true });
    }
    let sync = { rev: 0, stale_render: false, stale_export: false };
    try {
      sync = session.syncStatus();
    } catch {
      // Ignore if session trapped
    }
    const entry = {
      rec: `r${recSeq}`,
      tool,
      rev: sync.rev,
      ms: Math.round(ms * 100) / 100,
      ok: !isError,
      stale_render: sync.stale_render,
      stale_export: sync.stale_export,
      images: isError ? 0 : pngs.length,
      args,
      summary: String(text || "").split("\n")[0] || "",
      text,
    };
    await appendFile(logPath, JSON.stringify(entry) + "\n", "utf-8");
  } catch {
    // Non-fatal journal write failure
  }
}

async function runServer() {
  const logPath = parseLogPath(process.argv.slice(2), process.env.FORMA_MCP_LOG);
  let engine = await loadForma();
  const specPipe = engine.spec({ dialect: "pipe", gbnf: false });
  const tools = buildToolsSchema(specPipe);
  let session = engine.createSession();
  const studioMgr = new StudioInstanceManager();
  const formaState = { studioSyncedRev: null, lastSyncedInstanceId: null, loadedFromStudio: null };
  let recSeq = 0;

  const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });
  const send = (obj) => process.stdout.write(JSON.stringify(obj) + "\n");

  for await (const line of rl) {
    const trimmed = line.trim();
    if (!trimmed) continue;

    let req;
    try {
      req = JSON.parse(trimmed);
    } catch (err) {
      send({
        jsonrpc: "2.0",
        id: null,
        error: { code: -32700, message: `parse error: ${err.message}` },
      });
      continue;
    }

    if (!req || typeof req !== "object" || Array.isArray(req)) continue;
    if (req.id === undefined) continue;
    const { id, method } = req;

    if (method === "initialize") {
      send({
        jsonrpc: "2.0",
        id,
        result: {
          protocolVersion: "2024-11-05",
          capabilities: { tools: {} },
          serverInfo: { name: "forma-mcp", version: VERSION },
        },
      });
    } else if (method === "ping") {
      send({ jsonrpc: "2.0", id, result: {} });
    } else if (method === "tools/list") {
      send({ jsonrpc: "2.0", id, result: { tools } });
    } else if (method === "tools/call") {
      const name = req.params?.name ?? "";
      const args = req.params?.arguments ?? {};
      recSeq += 1;
      const t0 = performance.now();
      const [isError, text, pngs] = await handleToolCall(engine, session, studioMgr, formaState, name, args);
      if (engine._trapped) {
        engine = await loadForma(undefined, { fresh: true });
        session = engine.createSession();
      }
      if (logPath) {
        await appendJournal(
          logPath,
          recSeq,
          name,
          args,
          session,
          isError,
          text,
          pngs,
          performance.now() - t0
        );
      }
      const content = [{ type: "text", text }];
      if (!isError && Array.isArray(pngs)) {
        for (const pngBytes of pngs) {
          if (pngBytes instanceof Uint8Array && pngBytes.length > 0) {
            content.push({
              type: "image",
              data: Buffer.from(pngBytes).toString("base64"),
              mimeType: "image/png",
            });
          }
        }
      }
      send({
        jsonrpc: "2.0",
        id,
        result: {
          content,
          isError,
        },
      });
    } else {
      send({
        jsonrpc: "2.0",
        id,
        error: { code: -32601, message: `method not found: ${method}` },
      });
    }
  }
  session.free();
}

runServer().catch((err) => {
  process.stderr.write(`ERR: ${err instanceof Error ? err.message : String(err)}\n`);
  process.exit(1);
});
