#!/usr/bin/env bun
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const TEX_DIR = resolve(ROOT, 'art/textures');
const DATA_DIR = resolve(ROOT, 'art/data');

mkdirSync(TEX_DIR, { recursive: true });
mkdirSync(DATA_DIR, { recursive: true });

const CRC_TABLE = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  let c = i;
  for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
  CRC_TABLE[i] = c >>> 0;
}

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const out = new Uint8Array(12 + data.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length, false);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  out.set(data, 8);
  view.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)), false);
  return out;
}

function encodePng(width, height, rgba) {
  const raw = new Uint8Array(height * (1 + width * 4));
  for (let y = 0; y < height; y++) {
    const rowStart = y * (1 + width * 4);
    raw[rowStart] = 0;
    raw.set(rgba.subarray(y * width * 4, (y + 1) * width * 4), rowStart + 1);
  }
  const ihdr = new Uint8Array(13);
  const iv = new DataView(ihdr.buffer);
  iv.setUint32(0, width, false);
  iv.setUint32(4, height, false);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const sig = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
  const c1 = chunk('IHDR', ihdr);
  const c2 = chunk('IDAT', deflateSync(raw, { level: 6 }));
  const c3 = chunk('IEND', new Uint8Array(0));
  const total = new Uint8Array(sig.length + c1.length + c2.length + c3.length);
  let off = 0;
  for (const part of [sig, c1, c2, c3]) {
    total.set(part, off);
    off += part.length;
  }
  return total;
}

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
const lerp = (a, b, t) => a + (b - a) * t;
const smoothstep = (e0, e1, x) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
};
const fract = (x) => x - Math.floor(x);
const mod = (n, m) => ((n % m) + m) % m;

function hash2(ix, iy, seed) {
  let h = (Math.imul(ix, 374761393) + Math.imul(iy, 668265263) + Math.imul(seed, 1442695041)) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

function tileValueNoise(u, v, period, seed) {
  const x = u * period;
  const y = v * period;
  const ix = Math.floor(x);
  const iy = Math.floor(y);
  const fx = x - ix;
  const fy = y - iy;
  const sx = fx * fx * (3 - 2 * fx);
  const sy = fy * fy * (3 - 2 * fy);
  const x0 = mod(ix, period);
  const y0 = mod(iy, period);
  const x1 = mod(ix + 1, period);
  const y1 = mod(iy + 1, period);
  const a = hash2(x0, y0, seed);
  const b = hash2(x1, y0, seed);
  const c = hash2(x0, y1, seed);
  const d = hash2(x1, y1, seed);
  return lerp(lerp(a, b, sx), lerp(c, d, sx), sy);
}

function tileFbm(u, v, basePeriod, octaves, seed) {
  let sum = 0;
  let amp = 0.5;
  let norm = 0;
  let p = basePeriod;
  for (let o = 0; o < octaves; o++) {
    sum += tileValueNoise(u, v, p, seed + o * 97) * amp;
    norm += amp;
    amp *= 0.5;
    p *= 2;
  }
  return sum / norm;
}

function tileVoronoi(u, v, cellsX, cellsY, jitter, seed) {
  const gx = u * cellsX;
  const gy = v * cellsY;
  const ix = Math.floor(gx);
  const iy = Math.floor(gy);
  let d1 = 99;
  let d2 = 99;
  let id = 0;
  for (let dy = -1; dy <= 1; dy++) {
    for (let dx = -1; dx <= 1; dx++) {
      const cx = mod(ix + dx, cellsX);
      const cy = mod(iy + dy, cellsY);
      const rx = hash2(cx, cy, seed);
      const ry = hash2(cx, cy, seed + 53);
      const px = ix + dx + 0.5 + (rx - 0.5) * jitter;
      const py = iy + dy + 0.5 + (ry - 0.5) * jitter;
      const ddx = gx - px;
      const ddy = gy - py;
      const dist = Math.hypot(ddx, ddy);
      if (dist < d1) {
        d2 = d1;
        d1 = dist;
        id = hash2(cx, cy, seed + 131);
      } else if (dist < d2) {
        d2 = dist;
      }
    }
  }
  return { d1, d2, edge: d2 - d1, id };
}

function buildNormalFromHeight(height, size, strength) {
  const out = new Uint8Array(size * size * 4);
  const at = (x, y) => height[mod(y, size) * size + mod(x, size)];
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const tl = at(x - 1, y - 1);
      const t = at(x, y - 1);
      const tr = at(x + 1, y - 1);
      const l = at(x - 1, y);
      const r = at(x + 1, y);
      const bl = at(x - 1, y + 1);
      const b = at(x, y + 1);
      const br = at(x + 1, y + 1);
      const dx = (tr + 2 * r + br - (tl + 2 * l + bl)) * strength;
      const dy = (bl + 2 * b + br - (tl + 2 * t + tr)) * strength;
      let nx = -dx;
      let ny = dy;
      let nz = 1.0;
      const inv = 1 / Math.hypot(nx, ny, nz);
      nx *= inv;
      ny *= inv;
      nz *= inv;
      const idx = (y * size + x) * 4;
      out[idx] = Math.round(clamp(nx * 0.5 + 0.5, 0, 1) * 255);
      out[idx + 1] = Math.round(clamp(ny * 0.5 + 0.5, 0, 1) * 255);
      out[idx + 2] = Math.round(clamp(nz * 0.5 + 0.5, 0, 1) * 255);
      out[idx + 3] = 255;
    }
  }
  return out;
}

function writeSet(name, size, strength, sampleFn, options = { mr: true }) {
  const albedo = new Uint8Array(size * size * 4);
  const mr = options.mr ? new Uint8Array(size * size * 4) : null;
  const height = new Float32Array(size * size);
  for (let y = 0; y < size; y++) {
    const v = y / size;
    for (let x = 0; x < size; x++) {
      const u = x / size;
      const s = sampleFn(u, v);
      const p = (y * size + x) * 4;
      albedo[p] = Math.round(clamp(s.r, 0, 1) * 255);
      albedo[p + 1] = Math.round(clamp(s.g, 0, 1) * 255);
      albedo[p + 2] = Math.round(clamp(s.b, 0, 1) * 255);
      albedo[p + 3] = 255;
      height[y * size + x] = s.h;
      if (mr) {
        mr[p] = 255;
        mr[p + 1] = Math.round(clamp(s.rough ?? 0.82, 0.05, 1) * 255);
        mr[p + 2] = Math.round(clamp(s.metal ?? 0.0, 0, 1) * 255);
        mr[p + 3] = 255;
      }
    }
  }
  const normal = buildNormalFromHeight(height, size, strength);
  writeFileSync(resolve(TEX_DIR, `${name}_albedo.png`), encodePng(size, size, albedo));
  writeFileSync(resolve(DATA_DIR, `${name}_normal.png`), encodePng(size, size, normal));
  if (mr) {
    writeFileSync(resolve(DATA_DIR, `${name}_mr.png`), encodePng(size, size, mr));
  }
  console.log(`baked ${name} (${size}x${size})`);
}

function stoneCourseSample(u, v, mossy) {
  const rows = 8;
  const rowWarp = (tileFbm(u, v, 4, 3, 11) - 0.5) * 0.045;
  const yRow = (v + rowWarp) * rows;
  const rowIdx = mod(Math.floor(yRow), rows);
  const fy = fract(yRow);
  const cols = rowIdx % 2 === 0 ? 5 : 4;
  const xOffset = hash2(rowIdx, 3, 19) * 0.9;
  const colWarp = (tileFbm(u, v, 6, 3, 29) - 0.5) * 0.035;
  const xCol = (u + xOffset + colWarp) * cols;
  const colIdx = mod(Math.floor(xCol), cols);
  const fx = fract(xCol);

  const id = hash2(colIdx, rowIdx, 41);
  const id2 = hash2(colIdx + 7, rowIdx + 13, 73);
  const edgeX = Math.min(fx, 1 - fx) * (rows / cols);
  const edgeY = Math.min(fy, 1 - fy);
  const minEdge = Math.min(edgeX, edgeY);
  const roughEdge = minEdge + (tileFbm(u, v, 16, 3, 61) - 0.5) * 0.06;
  const bevel = smoothstep(0.045, 0.17, roughEdge);

  const grain = tileFbm(u, v, 12, 4, 83);
  const fine = tileFbm(u, v, 32, 3, 101);
  const pillow = Math.sin(clamp(fx, 0, 1) * Math.PI) * Math.sin(clamp(fy, 0, 1) * Math.PI);
  const h = bevel * (0.55 + 0.25 * pillow + 0.16 * grain + 0.04 * fine);

  // Warm storybook medieval limestone / sandstone / cool-grey palette.
  const pal = [
    [0.72, 0.67, 0.58],
    [0.64, 0.61, 0.55],
    [0.76, 0.69, 0.57],
    [0.58, 0.57, 0.54],
    [0.69, 0.62, 0.54],
  ];
  const base = pal[Math.floor(id * pal.length) % pal.length];
  const tint = 0.88 + 0.22 * id2 + (grain - 0.5) * 0.14;
  let r = base[0] * tint;
  let g = base[1] * tint;
  let b = base[2] * tint;

  // Warm shadowed mortar in joints.
  const mortarR = 0.34;
  const mortarG = 0.32;
  const mortarB = 0.28;
  r = lerp(mortarR, r, bevel);
  g = lerp(mortarG, g, bevel);
  b = lerp(mortarB, b, bevel);

  // Subtle top highlight & bottom shade per stone for stylized readability.
  const shade = lerp(0.86, 1.07, 1 - fy);
  r *= shade;
  g *= shade;
  b *= shade;

  // Creeping painterly moss in seams & patches.
  const mossNoise = tileFbm(u, v, 6, 4, 211);
  const seamMoss = (1 - bevel) * smoothstep(0.38, 0.65, mossNoise);
  const patchMoss = mossy ? smoothstep(0.46, 0.68, mossNoise + (1 - fy) * 0.18) : smoothstep(0.68, 0.85, mossNoise) * 0.45;
  const moss = clamp(Math.max(seamMoss * (mossy ? 1.0 : 0.55), patchMoss), 0, 1);
  r = lerp(r, 0.28 + 0.08 * fine, moss);
  g = lerp(g, 0.46 + 0.12 * grain, moss);
  b = lerp(b, 0.19 + 0.05 * fine, moss);

  return {
    r,
    g,
    b,
    h: h + moss * 0.07,
    rough: lerp(0.88, 0.72, bevel) + moss * 0.12,
  };
}

// 1. Fieldstone masonry
writeSet('stone', 512, 3.6, (u, v) => stoneCourseSample(u, v, false));

// 2. Mossy ruin stone
writeSet('moss_stone', 512, 3.8, (u, v) => stoneCourseSample(u, v, true));

// 3. Warm storybook cream stucco plaster
writeSet('plaster', 512, 1.5, (u, v) => {
  const macro = tileFbm(u, v, 4, 4, 307);
  const trowel = tileFbm(u + macro * 0.06, v - macro * 0.04, 10, 4, 313);
  const grain = tileFbm(u, v, 32, 3, 331);
  const speck = tileValueNoise(u, v, 64, 347);
  const h = trowel * 0.55 + macro * 0.3 + grain * 0.15;
  const warm = lerp(0.93, 1.04, macro);
  const r = 0.89 * warm - (1 - trowel) * 0.055 + (speck - 0.5) * 0.025;
  const g = 0.84 * warm - (1 - trowel) * 0.06 + (speck - 0.5) * 0.025;
  const b = 0.74 * warm - (1 - trowel) * 0.07 + (speck - 0.5) * 0.02;
  return { r, g, b, h, rough: clamp(0.84 + (0.5 - trowel) * 0.14, 0.68, 0.96) };
});

// 4. Cozy terracotta rose bricks
writeSet('brick', 512, 3.2, (u, v) => {
  const rows = 12;
  const cols = 6;
  const yRow = v * rows;
  const rowIdx = mod(Math.floor(yRow), rows);
  const fy = fract(yRow);
  const xCol = (u + (rowIdx % 2) * 0.5 / cols) * cols;
  const colIdx = mod(Math.floor(xCol), cols);
  const fx = fract(xCol);

  const id = hash2(colIdx, rowIdx, 401);
  const id2 = hash2(colIdx + 3, rowIdx + 17, 419);
  const wobble = (tileFbm(u, v, 16, 3, 431) - 0.5) * 0.05;
  const edgeX = Math.min(fx, 1 - fx) * (rows / cols);
  const edgeY = Math.min(fy, 1 - fy);
  const bevel = smoothstep(0.05, 0.16, Math.min(edgeX, edgeY) + wobble);
  const grain = tileFbm(u, v, 18, 4, 443);

  const pal = [
    [0.75, 0.43, 0.34],
    [0.69, 0.38, 0.30],
    [0.79, 0.50, 0.38],
    [0.64, 0.36, 0.31],
    [0.73, 0.47, 0.35],
  ];
  const c = pal[Math.floor(id * pal.length) % pal.length];
  const shade = (0.9 + 0.18 * id2 + (grain - 0.5) * 0.14) * lerp(0.9, 1.06, 1 - fy);
  const mortar = [0.76, 0.72, 0.64];
  return {
    r: lerp(mortar[0], c[0] * shade, bevel),
    g: lerp(mortar[1], c[1] * shade, bevel),
    b: lerp(mortar[2], c[2] * shade, bevel),
    h: bevel * (0.65 + 0.25 * grain + 0.1 * Math.sin(fy * Math.PI)),
    rough: lerp(0.92, 0.78, bevel),
  };
});

// 5. Scalloped medieval roof shingles (warm light neutral base tinted by MaterialData)
writeSet('shingle', 512, 3.4, (u, v) => {
  const rows = 10;
  const cols = 10;
  const yRow = v * rows;
  const rowIdx = mod(Math.floor(yRow), rows);
  const fy = fract(yRow);
  const xCol = (u + (rowIdx % 2) * 0.5 / cols) * cols;
  const colIdx = mod(Math.floor(xCol), cols);
  const fx = fract(xCol);

  const id = hash2(colIdx, rowIdx, 503);
  const id2 = hash2(colIdx + 11, rowIdx + 5, 521);
  const grain = tileFbm(u, v, 16, 3, 541);

  // Scalloped rounded lower edge
  const dx = (fx - 0.5) * 2;
  const scallop = 0.82 + 0.16 * Math.sqrt(Math.max(0, 1 - dx * dx));
  const belowCut = fy > scallop;
  const seamX = smoothstep(0.03, 0.11, Math.min(fx, 1 - fx));
  const bottomShadow = smoothstep(0.0, 0.24, fy);
  const lip = smoothstep(scallop - 0.14, scallop, fy);

  const baseTone = 0.74 + 0.22 * id + (grain - 0.5) * 0.1;
  const warmShift = (id2 - 0.5) * 0.08;
  const shadow = (belowCut ? 0.58 : lerp(0.76, 1.04, bottomShadow)) * lerp(0.78, 1.0, seamX);
  const h = belowCut ? 0.15 : clamp(0.25 + fy * 0.62 - lip * 0.18 + grain * 0.1, 0, 1) * seamX;

  return {
    r: (baseTone + warmShift) * shadow,
    g: baseTone * shadow,
    b: (baseTone - warmShift * 0.7) * shadow,
    h,
    rough: clamp(0.72 + (1 - fy) * 0.16 + (grain - 0.5) * 0.1, 0.55, 0.95),
  };
});

// 6. Hand-hewn weathered oak timber planks
writeSet('timber', 512, 2.8, (u, v) => {
  const planks = 6;
  const yP = v * planks;
  const pIdx = mod(Math.floor(yP), planks);
  const fy = fract(yP);
  const id = hash2(pIdx, 9, 601);
  const seam = smoothstep(0.025, 0.095, Math.min(fy, 1 - fy));

  // Stretched wood grain along U
  const warp = tileFbm(u, v, 4, 3, 613) * 0.35;
  const rings = Math.sin((v * planks * 7.5 + warp * 9.0 + id * 12.0) * Math.PI);
  const fibers = tileFbm(u * 1.0, v * 4.0, 8, 4, 631);
  const grain = clamp(0.5 + 0.25 * rings + (fibers - 0.5) * 0.45, 0, 1);

  const tone = 0.85 + 0.24 * id;
  const r = lerp(0.22, (0.47 + 0.16 * grain) * tone, seam);
  const g = lerp(0.16, (0.34 + 0.12 * grain) * tone, seam);
  const b = lerp(0.11, (0.22 + 0.08 * grain) * tone, seam);
  return {
    r,
    g,
    b,
    h: seam * (0.45 + 0.4 * grain + 0.15 * Math.sin(fy * Math.PI)),
    rough: clamp(0.84 - grain * 0.14, 0.62, 0.94),
  };
});

// 7. Mossy river-stone cobblestones (organically warped Voronoi)
writeSet('cobble', 512, 4.0, (u, v) => {
  const wu = fract(u + (tileFbm(u, v, 6, 3, 691) - 0.5) * 0.032);
  const wv = fract(v + (tileFbm(u, v, 6, 3, 697) - 0.5) * 0.032);
  const vor = tileVoronoi(wu, wv, 8, 8, 0.78, 701);
  const grain = tileFbm(u, v, 16, 4, 719);
  const speck = tileFbm(u, v, 40, 3, 727);
  const mossN = tileFbm(u, v, 6, 4, 733);
  const roundness = vor.edge - vor.d1 * 0.14;
  const stoneMask = smoothstep(0.05, 0.19, roundness + (grain - 0.5) * 0.04);
  const dome = Math.sqrt(clamp(1 - vor.d1 * 1.35, 0, 1));

  const pal = [
    [0.70, 0.64, 0.56],
    [0.61, 0.59, 0.54],
    [0.74, 0.67, 0.58],
    [0.55, 0.54, 0.50],
    [0.66, 0.60, 0.53],
  ];
  const c = pal[Math.floor(vor.id * pal.length) % pal.length];
  const shade = 0.84 + 0.24 * grain + (speck - 0.5) * 0.1 + 0.1 * dome;
  const earth = [0.37, 0.31, 0.23];
  let r = lerp(earth[0], c[0] * shade, stoneMask);
  let g = lerp(earth[1], c[1] * shade, stoneMask);
  let b = lerp(earth[2], c[2] * shade, stoneMask);

  const moss = (1 - stoneMask) * smoothstep(0.36, 0.7, mossN);
  r = lerp(r, 0.27 + 0.05 * speck, moss);
  g = lerp(g, 0.46 + 0.09 * grain, moss);
  b = lerp(b, 0.18 + 0.04 * speck, moss);

  return {
    r,
    g,
    b,
    h: stoneMask * (0.32 + 0.56 * dome + 0.12 * grain),
    rough: lerp(0.92, 0.64, stoneMask),
  };
});

// 8. Storybook gnarled tree bark
writeSet('bark', 512, 3.6, (u, v) => {
  const warp = (tileFbm(u, v, 4, 3, 809) - 0.5) * 0.18;
  const ridges = tileFbm(fract(u + warp), v * 0.5, 14, 4, 823);
  const fine = tileFbm(u, v, 32, 3, 839);
  const furrow = smoothstep(0.28, 0.72, ridges);
  const moss = smoothstep(0.68, 0.86, tileFbm(u, v, 6, 3, 853)) * (1 - furrow * 0.5);

  let r = lerp(0.21, 0.42, furrow) + (fine - 0.5) * 0.06;
  let g = lerp(0.15, 0.30, furrow) + (fine - 0.5) * 0.05;
  let b = lerp(0.11, 0.21, furrow) + (fine - 0.5) * 0.04;
  r = lerp(r, 0.26, moss * 0.6);
  g = lerp(g, 0.43, moss * 0.6);
  b = lerp(b, 0.18, moss * 0.6);

  return { r, g, b, h: furrow * 0.8 + fine * 0.2, rough: 0.9 };
});

// 9. Painterly meadow grass & clover under-turf
writeSet('meadow', 512, 1.8, (u, v) => {
  const macro = tileFbm(u, v, 4, 4, 907);
  const mid = tileFbm(u, v, 12, 4, 919);
  const tuft = tileFbm(u, v, 32, 3, 937);
  const clover = smoothstep(0.66, 0.82, tileFbm(u, v, 8, 3, 953));

  let r = lerp(0.22, 0.36, macro) + (tuft - 0.5) * 0.07;
  let g = lerp(0.42, 0.58, mid * 0.6 + macro * 0.4) + (tuft - 0.5) * 0.09;
  let b = lerp(0.16, 0.24, macro) + (tuft - 0.5) * 0.04;
  r = lerp(r, 0.33, clover * 0.35);
  g = lerp(g, 0.56, clover * 0.35);
  b = lerp(b, 0.22, clover * 0.35);

  return { r, g, b, h: mid * 0.55 + tuft * 0.45, rough: 0.92 };
});

// 10. Painterly leaf-cluster foliage texture (warm neutral green, tinted per tree variety)
writeSet('foliage', 256, 2.5, (u, v) => {
  const vor = tileVoronoi(u, v, 11, 11, 0.9, 1009);
  const n = tileFbm(u, v, 8, 4, 1021);
  const leaf = smoothstep(0.03, 0.22, vor.edge);
  const center = clamp(1 - vor.d1 * 1.4, 0, 1);
  const tone = 0.72 + 0.36 * vor.id + (n - 0.5) * 0.16;
  const r = (0.44 + 0.16 * center) * tone * lerp(0.75, 1.05, leaf);
  const g = (0.68 + 0.18 * center) * tone * lerp(0.78, 1.06, leaf);
  const b = (0.30 + 0.10 * center) * tone * lerp(0.74, 1.02, leaf);
  return { r, g, b, h: leaf * (0.4 + 0.6 * center), rough: 0.78 };
}, { mr: false });

console.log('All procedural PBR storybook textures generated.');
