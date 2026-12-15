#!/usr/bin/env node
/**
 * glb-anim.mjs — Zero-dependency glTF 2.0 animation baker for Sculta / Forma GLBs.
 * Produces Blender-compatible & Three.js-compatible GLB animations with automatic
 * bounding-box pivot wrapping, wildcard node matching, staggered loops, and cosine easing.
 *
 * Usage (CLI):
 *   node glb-anim.mjs <input.glb> <spec.anim.json> <output.glb>
 */

import { readFile, writeFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";

const GLB_MAGIC = 0x46546c67;
const CHUNK_JSON = 0x4e4f534a;
const CHUNK_BIN = 0x004e4942;

function modPos(x, m) {
  return ((x % m) + m) % m;
}

function eulerDegToQuat(rxDeg, ryDeg, rzDeg) {
  const half = Math.PI / 360;
  const x = rxDeg * half;
  const y = ryDeg * half;
  const z = rzDeg * half;
  const cx = Math.cos(x), sx = Math.sin(x);
  const cy = Math.cos(y), sy = Math.sin(y);
  const cz = Math.cos(z), sz = Math.sin(z);
  // Intrinsic XYZ order matching Three.js Euler default 'XYZ' and glTF/Blender expectation
  const qx = sx * cy * cz + cx * sy * sz;
  const qy = cx * sy * cz - sx * cy * sz;
  const qz = cx * cy * sz + sx * sy * cz;
  const qw = cx * cy * cz - sx * sy * sz;
  const len = Math.hypot(qx, qy, qz, qw) || 1;
  return [qx / len, qy / len, qz / len, qw / len];
}

function quatMul(a, b) {
  const [ax, ay, az, aw] = a;
  const [bx, by, bz, bw] = b;
  const qx = aw * bx + ax * bw + ay * bz - az * by;
  const qy = aw * by - ax * bz + ay * bw + az * bx;
  const qz = aw * bz + ax * by - ay * bx + az * bw;
  const qw = aw * bw - ax * bx - ay * by - az * bz;
  const len = Math.hypot(qx, qy, qz, qw) || 1;
  return [qx / len, qy / len, qz / len, qw / len];
}

function rotateVecByQuat(v, q) {
  const [vx, vy, vz] = v;
  const [qx, qy, qz, qw] = q;
  const ix = qw * vx + qy * vz - qz * vy;
  const iy = qw * vy + qz * vx - qx * vz;
  const iz = qw * vz + qx * vy - qy * vx;
  const iw = -qx * vx - qy * vy - qz * vz;
  return [
    ix * qw + iw * -qx + iy * -qz - iz * -qy,
    iy * qw + iw * -qy + iz * -qx - ix * -qz,
    iz * qw + iw * -qz + ix * -qy - iy * -qx,
  ];
}

function slerpQuat(q0, q1, t) {
  let [x0, y0, z0, w0] = q0;
  let [x1, y1, z1, w1] = q1;
  let dot = x0 * x1 + y0 * y1 + z0 * z1 + w0 * w1;
  if (dot < 0) {
    dot = -dot;
    x1 = -x1; y1 = -y1; z1 = -z1; w1 = -w1;
  }
  if (dot > 0.9995) {
    const x = x0 + (x1 - x0) * t;
    const y = y0 + (y1 - y0) * t;
    const z = z0 + (z1 - z0) * t;
    const w = w0 + (w1 - w0) * t;
    const len = Math.hypot(x, y, z, w) || 1;
    return [x / len, y / len, z / len, w / len];
  }
  const theta0 = Math.acos(Math.min(1, Math.max(-1, dot)));
  const sin0 = Math.sin(theta0);
  const s0 = Math.sin((1 - t) * theta0) / sin0;
  const s1 = Math.sin(t * theta0) / sin0;
  return [
    s0 * x0 + s1 * x1,
    s0 * y0 + s1 * y1,
    s0 * z0 + s1 * z1,
    s0 * w0 + s1 * w1,
  ];
}

function parseGlb(bytes) {
  const buf = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (buf.byteLength < 12) throw new Error("Invalid GLB: file too small");
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  if (dv.getUint32(0, true) !== GLB_MAGIC) throw new Error("Invalid GLB magic header");
  if (dv.getUint32(4, true) !== 2) throw new Error("Unsupported glTF version (expected 2)");

  let gltf = null;
  let bin = new Uint8Array(0);
  let offset = 12;
  while (offset + 8 <= buf.byteLength) {
    const chunkLen = dv.getUint32(offset, true);
    const chunkType = dv.getUint32(offset + 4, true);
    const dataStart = offset + 8;
    const dataEnd = Math.min(buf.byteLength, dataStart + chunkLen);
    if (chunkType === CHUNK_JSON) {
      const jsonStr = new TextDecoder("utf-8").decode(buf.subarray(dataStart, dataEnd));
      gltf = JSON.parse(jsonStr);
    } else if (chunkType === CHUNK_BIN) {
      bin = buf.slice(dataStart, dataEnd);
    }
    offset = dataStart + chunkLen;
  }
  if (!gltf) throw new Error("Invalid GLB: missing JSON chunk");
  return { gltf, bin };
}

function buildGlb(gltf, binBytes) {
  const jsonText = JSON.stringify(gltf);
  const jsonRaw = new TextEncoder().encode(jsonText);
  const jsonPad = (4 - (jsonRaw.byteLength % 4)) % 4;
  const jsonChunkLen = jsonRaw.byteLength + jsonPad;

  const binPad = (4 - (binBytes.byteLength % 4)) % 4;
  const binChunkLen = binBytes.byteLength + binPad;

  const totalLen = 12 + 8 + jsonChunkLen + (binChunkLen > 0 ? 8 + binChunkLen : 0);
  const out = new Uint8Array(totalLen);
  const dv = new DataView(out.buffer);

  dv.setUint32(0, GLB_MAGIC, true);
  dv.setUint32(4, 2, true);
  dv.setUint32(8, totalLen, true);

  let pos = 12;
  dv.setUint32(pos, jsonChunkLen, true);
  dv.setUint32(pos + 4, CHUNK_JSON, true);
  pos += 8;
  out.set(jsonRaw, pos);
  for (let i = 0; i < jsonPad; i++) out[pos + jsonRaw.byteLength + i] = 0x20;
  pos += jsonChunkLen;

  if (binChunkLen > 0) {
    dv.setUint32(pos, binChunkLen, true);
    dv.setUint32(pos + 4, CHUNK_BIN, true);
    pos += 8;
    out.set(binBytes, pos);
  }
  return out;
}

function wildcardToRegex(pattern) {
  const escaped = String(pattern).replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*");
  return new RegExp(`^${escaped}$`, "i");
}

function matchOriginalNodes(gltf, origNodeCount, selector) {
  const selectors = Array.isArray(selector) ? selector : [selector];
  const matched = [];
  const seen = new Set();

  for (const sel of selectors) {
    if (!sel || typeof sel !== "string") continue;
    if (sel === "__root__") {
      if (!seen.has("__root__")) {
        seen.add("__root__");
        matched.push("__root__");
      }
      continue;
    }
    if (sel.includes("*")) {
      const re = wildcardToRegex(sel);
      for (let i = 0; i < origNodeCount; i++) {
        const name = gltf.nodes[i]?.name || "";
        if (re.test(name) && !seen.has(i)) {
          seen.add(i);
          matched.push(i);
        }
      }
    } else {
      for (let i = 0; i < origNodeCount; i++) {
        if (gltf.nodes[i]?.name === sel && !seen.has(i)) {
          seen.add(i);
          matched.push(i);
        }
      }
    }
  }
  return matched;
}

function computeNodeLocalCenter(gltf, node) {
  if (node.mesh == null) return [0, 0, 0];
  const mesh = gltf.meshes?.[node.mesh];
  if (!mesh?.primitives?.length) return [0, 0, 0];

  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  let found = false;

  for (const prim of mesh.primitives) {
    const accIdx = prim.attributes?.POSITION;
    if (accIdx == null) continue;
    const acc = gltf.accessors?.[accIdx];
    if (acc?.min && acc?.max) {
      found = true;
      for (let k = 0; k < 3; k++) {
        min[k] = Math.min(min[k], acc.min[k]);
        max[k] = Math.max(max[k], acc.max[k]);
      }
    }
  }
  if (!found) return [0, 0, 0];

  const mid = [
    0.5 * (min[0] + max[0]),
    0.5 * (min[1] + max[1]),
    0.5 * (min[2] + max[2]),
  ];
  const sc = node.scale ?? [1, 1, 1];
  const scaled = [mid[0] * sc[0], mid[1] * sc[1], mid[2] * sc[2]];
  const rot = node.rotation ?? [0, 0, 0, 1];
  const rotated = rotateVecByQuat(scaled, rot);
  const tr = node.translation ?? [0, 0, 0];
  return [tr[0] + rotated[0], tr[1] + rotated[1], tr[2] + rotated[2]];
}

function replaceNodeInParent(gltf, oldIdx, newIdx) {
  let replaced = false;
  for (let i = 0; i < gltf.nodes.length; i++) {
    if (i === newIdx) continue;
    const children = gltf.nodes[i]?.children;
    if (Array.isArray(children)) {
      for (let c = 0; c < children.length; c++) {
        if (children[c] === oldIdx) {
          children[c] = newIdx;
          replaced = true;
        }
      }
    }
  }
  for (const sc of gltf.scenes || []) {
    if (Array.isArray(sc.nodes)) {
      for (let s = 0; s < sc.nodes.length; s++) {
        if (sc.nodes[s] === oldIdx) {
          sc.nodes[s] = newIdx;
          replaced = true;
        }
      }
    }
  }
  return replaced;
}

function evalChannelValue(sortedKfs, channel, t, mode, loop, restVal) {
  const firstT = sortedKfs[0].t;
  const lastT = sortedKfs[sortedKfs.length - 1].t;
  const dur = lastT - firstT;

  let qt = t;
  if (dur > 1e-6 && loop) {
    qt = modPos(t - firstT, dur) + firstT;
  } else {
    qt = Math.min(lastT, Math.max(firstT, t));
  }

  let idx = 0;
  while (idx + 1 < sortedKfs.length && sortedKfs[idx + 1].t < qt) {
    idx++;
  }
  const k0 = sortedKfs[idx];
  const k1 = sortedKfs[Math.min(idx + 1, sortedKfs.length - 1)];

  const v0 = k0[channel] ?? restVal;
  const v1 = k1[channel] ?? v0;

  if (mode === "STEP" || k0 === k1 || k1.t - k0.t <= 1e-7) {
    return v0;
  }

  let u = (qt - k0.t) / (k1.t - k0.t);
  u = Math.min(1, Math.max(0, u));
  if (mode === "EASE") {
    u = 0.5 - 0.5 * Math.cos(Math.PI * u);
  }

  if (channel === "rot") {
    return slerpQuat(v0, v1, u);
  }
  return [
    v0[0] + (v1[0] - v0[0]) * u,
    v0[1] + (v1[1] - v0[1]) * u,
    v0[2] + (v1[2] - v0[2]) * u,
  ];
}

function buildSampleTimes(sortedKfs, mode, staggerShift, loop) {
  const firstT = sortedKfs[0].t;
  const lastT = sortedKfs[sortedKfs.length - 1].t;
  const dur = lastT - firstT;
  if (dur <= 1e-6) return [firstT];

  const times = new Set([0, dur]);
  const easeSubSteps = mode === "EASE" ? 6 : (staggerShift !== 0 ? 4 : 1);

  for (let i = 0; i < sortedKfs.length - 1; i++) {
    const a = sortedKfs[i].t;
    const b = sortedKfs[i + 1].t;
    for (let s = 0; s <= easeSubSteps; s++) {
      const raw = a + ((b - a) * s) / easeSubSteps;
      const shifted = loop ? modPos(raw - firstT + staggerShift, dur) : raw - firstT;
      times.add(Number(shifted.toFixed(5)));
    }
  }
  return Array.from(times).sort((a, b) => a - b);
}

/**
 * Bake one or more animation clips into an existing GLB buffer.
 */
export function bakeAnimationsIntoGlb(glbInput, animSpec) {
  const { gltf, bin } = parseGlb(glbInput);
  if (!Array.isArray(gltf.nodes) || gltf.nodes.length === 0) {
    throw new Error("GLB contains no nodes");
  }
  if (!Array.isArray(gltf.scenes) || gltf.scenes.length === 0) {
    gltf.scenes = [{ nodes: [0] }];
    gltf.scene = 0;
  }

  const clipsSpec = Array.isArray(animSpec?.clips) ? animSpec.clips : [];
  if (clipsSpec.length === 0) {
    throw new Error("animSpec.clips must be a non-empty array");
  }

  const origNodeCount = gltf.nodes.length;
  const pivotMap = new Map(); // origNodeIdx -> { nodeIdx, explicitPivot }
  let sceneRootIdx = null;
  const missingNodes = new Set();
  const matchedNodeNames = new Set();

  // First pass: resolve which nodes need scene_root or per-node pivot wrappers
  for (const clip of clipsSpec) {
    for (const track of clip.tracks || []) {
      const kfs = Array.isArray(track.keyframes) ? track.keyframes : [];
      if (kfs.length === 0) continue;

      const matches = matchOriginalNodes(gltf, origNodeCount, track.node);
      if (matches.length === 0) {
        missingNodes.add(Array.isArray(track.node) ? track.node.join(",") : String(track.node));
        continue;
      }

      const hasRotOrScale = kfs.some((k) => k.rot != null || k.scale != null);
      const wantsPivot =
        track.pivot === "center" ||
        Array.isArray(track.pivot) ||
        ((track.pivot == null || track.pivot === "auto") && hasRotOrScale);

      for (const m of matches) {
        if (m === "__root__") {
          matchedNodeNames.add("__root__");
          if (sceneRootIdx === null) {
            const scIdx = gltf.scene ?? 0;
            const origRoots = [...(gltf.scenes[scIdx].nodes || [])];
            sceneRootIdx = gltf.nodes.length;
            gltf.nodes.push({
              name: "scene_root",
              translation: [0, 0, 0],
              rotation: [0, 0, 0, 1],
              scale: [1, 1, 1],
              children: origRoots,
            });
            gltf.scenes[scIdx].nodes = [sceneRootIdx];
          }
          continue;
        }

        matchedNodeNames.add(gltf.nodes[m]?.name || `node_${m}`);
        if (wantsPivot && track.pivot !== "origin" && !pivotMap.has(m)) {
          const node = gltf.nodes[m];
          const pivotPoint = Array.isArray(track.pivot)
            ? track.pivot.map(Number)
            : computeNodeLocalCenter(gltf, node);

          const pivotIdx = gltf.nodes.length;
          gltf.nodes.push({
            name: `${node.name || `node_${m}`}_pivot`,
            translation: [pivotPoint[0], pivotPoint[1], pivotPoint[2]],
            rotation: [0, 0, 0, 1],
            scale: [1, 1, 1],
            children: [m],
          });
          replaceNodeInParent(gltf, m, pivotIdx);
          const oldT = node.translation ?? [0, 0, 0];
          node.translation = [
            oldT[0] - pivotPoint[0],
            oldT[1] - pivotPoint[1],
            oldT[2] - pivotPoint[2],
          ];
          pivotMap.set(m, pivotIdx);
        }
      }
    }
  }

  // Binary append state
  const binPad0 = (4 - (bin.byteLength % 4)) % 4;
  const binChunks = [bin];
  if (binPad0 > 0) binChunks.push(new Uint8Array(binPad0));
  let binOffset = bin.byteLength + binPad0;

  gltf.bufferViews = gltf.bufferViews || [];
  gltf.accessors = gltf.accessors || [];
  gltf.buffers = gltf.buffers || [{ byteLength: binOffset }];

  function appendFloat32Accessor(floatArray, type, minArr, maxArr) {
    const f32 = floatArray instanceof Float32Array ? floatArray : new Float32Array(floatArray);
    const bytes = new Uint8Array(f32.buffer, f32.byteOffset, f32.byteLength);
    const bvIdx = gltf.bufferViews.length;
    gltf.bufferViews.push({
      buffer: 0,
      byteOffset: binOffset,
      byteLength: bytes.byteLength,
    });
    const accIdx = gltf.accessors.length;
    const count =
      type === "SCALAR" ? f32.length :
      type === "VEC3" ? f32.length / 3 :
      f32.length / 4;
    const acc = {
      bufferView: bvIdx,
      componentType: 5126, // FLOAT
      count,
      type,
    };
    if (minArr) acc.min = minArr;
    if (maxArr) acc.max = maxArr;
    gltf.accessors.push(acc);
    binChunks.push(bytes);
    binOffset += bytes.byteLength;
    return accIdx;
  }

  const animations = [];
  let totalChannels = 0;
  let totalKeyframes = 0;

  for (const clip of clipsSpec) {
    const loop = clip.loop !== false;
    const samplers = [];
    const channels = [];

    for (const track of clip.tracks || []) {
      const rawKfs = Array.isArray(track.keyframes) ? track.keyframes : [];
      if (rawKfs.length === 0) continue;

      const matches = matchOriginalNodes(gltf, origNodeCount, track.node);
      if (matches.length === 0) continue;

      const relative = track.relative !== false;
      const mode = (track.interpolation || "EASE").toUpperCase();
      const stagger = Number(track.stagger || 0);

      const hasPos = rawKfs.some((k) => Array.isArray(k.pos));
      const hasRot = rawKfs.some((k) => Array.isArray(k.rot));
      const hasScale = rawKfs.some((k) => Array.isArray(k.scale));

      matches.forEach((match, matchIdx) => {
        const targetNodeIdx =
          match === "__root__"
            ? sceneRootIdx
            : (pivotMap.get(match) ?? match);
        if (targetNodeIdx == null) return;

        const node = gltf.nodes[targetNodeIdx];
        const restPos = node.translation ?? [0, 0, 0];
        const restRot = node.rotation ?? [0, 0, 0, 1];
        const restScale = node.scale ?? [1, 1, 1];

        const preparedKfs = rawKfs
          .map((k) => {
            const out = { t: Number(k.t || 0) };
            if (hasPos) {
              const p = k.pos ?? [0, 0, 0];
              out.pos = relative
                ? [restPos[0] + p[0], restPos[1] + p[1], restPos[2] + p[2]]
                : [p[0], p[1], p[2]];
            }
            if (hasRot) {
              const r = k.rot ?? [0, 0, 0];
              const q = eulerDegToQuat(r[0], r[1], r[2]);
              out.rot = relative ? quatMul(restRot, q) : q;
            }
            if (hasScale) {
              const s = k.scale ?? [1, 1, 1];
              out.scale = relative
                ? [restScale[0] * s[0], restScale[1] * s[1], restScale[2] * s[2]]
                : [s[0], s[1], s[2]];
            }
            return out;
          })
          .sort((a, b) => a.t - b.t);

        const shift = matchIdx * stagger;
        const times = buildSampleTimes(preparedKfs, mode, shift, loop);
        const timeAcc = appendFloat32Accessor(
          times,
          "SCALAR",
          [times[0]],
          [times[times.length - 1]]
        );
        const gltfInterp = mode === "STEP" ? "STEP" : "LINEAR";
        const firstT = preparedKfs[0].t;

        if (hasPos) {
          const vals = new Float32Array(times.length * 3);
          for (let i = 0; i < times.length; i++) {
            const evalT = firstT + times[i] - shift;
            const v = evalChannelValue(preparedKfs, "pos", evalT, mode, loop, restPos);
            vals[i * 3] = v[0];
            vals[i * 3 + 1] = v[1];
            vals[i * 3 + 2] = v[2];
          }
          const valAcc = appendFloat32Accessor(vals, "VEC3");
          const sIdx = samplers.length;
          samplers.push({ input: timeAcc, interpolation: gltfInterp, output: valAcc });
          channels.push({ sampler: sIdx, target: { node: targetNodeIdx, path: "translation" } });
          totalChannels++;
          totalKeyframes += times.length;
        }

        if (hasRot) {
          const vals = new Float32Array(times.length * 4);
          let prevQ = null;
          for (let i = 0; i < times.length; i++) {
            const evalT = firstT + times[i] - shift;
            let q = evalChannelValue(preparedKfs, "rot", evalT, mode, loop, restRot);
            if (prevQ) {
              const dot = prevQ[0] * q[0] + prevQ[1] * q[1] + prevQ[2] * q[2] + prevQ[3] * q[3];
              if (dot < 0) q = [-q[0], -q[1], -q[2], -q[3]];
            }
            prevQ = q;
            vals[i * 4] = q[0];
            vals[i * 4 + 1] = q[1];
            vals[i * 4 + 2] = q[2];
            vals[i * 4 + 3] = q[3];
          }
          const valAcc = appendFloat32Accessor(vals, "VEC4");
          const sIdx = samplers.length;
          samplers.push({ input: timeAcc, interpolation: gltfInterp, output: valAcc });
          channels.push({ sampler: sIdx, target: { node: targetNodeIdx, path: "rotation" } });
          totalChannels++;
          totalKeyframes += times.length;
        }

        if (hasScale) {
          const vals = new Float32Array(times.length * 3);
          for (let i = 0; i < times.length; i++) {
            const evalT = firstT + times[i] - shift;
            const v = evalChannelValue(preparedKfs, "scale", evalT, mode, loop, restScale);
            vals[i * 3] = v[0];
            vals[i * 3 + 1] = v[1];
            vals[i * 3 + 2] = v[2];
          }
          const valAcc = appendFloat32Accessor(vals, "VEC3");
          const sIdx = samplers.length;
          samplers.push({ input: timeAcc, interpolation: gltfInterp, output: valAcc });
          channels.push({ sampler: sIdx, target: { node: targetNodeIdx, path: "scale" } });
          totalChannels++;
          totalKeyframes += times.length;
        }
      });
    }

    if (channels.length > 0) {
      animations.push({
        name: clip.name || `Clip_${animations.length + 1}`,
        samplers,
        channels,
      });
    }
  }

  gltf.animations = animations;
  gltf.buffers[0].byteLength = binOffset;

  const finalBin = new Uint8Array(binOffset);
  let writePos = 0;
  for (const c of binChunks) {
    finalBin.set(c, writePos);
    writePos += c.byteLength;
  }

  return {
    glbBytes: buildGlb(gltf, finalBin),
    summary: {
      clips: animations.length,
      channels: totalChannels,
      keyframes: totalKeyframes,
      matchedNodes: Array.from(matchedNodeNames),
      missingNodes: Array.from(missingNodes),
    },
  };
}

// CLI execution
const isDirectCli =
  process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;

if (isDirectCli) {
  const [, , inGlbPath, specPath, outGlbPath] = process.argv;
  if (!inGlbPath || !specPath || !outGlbPath) {
    console.error("Usage: node glb-anim.mjs <input.glb> <spec.anim.json> <output.glb>");
    process.exit(2);
  }
  const [glbBytes, specRaw] = await Promise.all([
    readFile(inGlbPath),
    readFile(specPath, "utf-8"),
  ]);
  const spec = JSON.parse(specRaw);
  const res = bakeAnimationsIntoGlb(glbBytes, spec);
  await writeFile(outGlbPath, res.glbBytes);
  console.log(JSON.stringify({ ok: true, out: outGlbPath, ...res.summary }));
}
