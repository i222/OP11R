// Golden values from the reference (Oil Paint), for the Stage 3 port. Node only.
// Usage: node tools/golden/dump.mjs   (then node tools/golden/to_rust.mjs)
// Reads ref/src, a copy of the reference's src/ with three 0.186.1 installed beside it, in the golden folder:
// tmp/golden by default (git-ignored), or GOLDEN_DIR. The reference original is never written. A probe copy in
// ref/probe gets counters added (per-tree leaf and bark counts, understorey counts); no draw and no geometry is
// changed. Writes out/golden.json in the same folder.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const GOLDEN = pathToFileURL(
  `${resolve(process.env.GOLDEN_DIR ?? fileURLToPath(new URL('../../tmp/golden', import.meta.url)))}/`,
);
const probe = new URL('ref/probe/', GOLDEN);
rmSync(probe, { recursive: true, force: true });
cpSync(new URL('ref/src/', GOLDEN), new URL('./src/', probe), { recursive: true });

function patch(rel, pairs) {
  const url = new URL(`./src/${rel}`, probe);
  let text = readFileSync(url, 'utf8');
  for (const [from, to] of pairs) {
    const hits = text.split(from).length - 1;
    if (hits !== 1) throw new Error(`${rel}: expected one match, found ${hits}: ${JSON.stringify(from.slice(0, 80))}`);
    text = text.replace(from, () => to);
  }
  writeFileSync(url, text);
}

// The permutation table is private in the reference; the probe exports it.
patch('world/noise.js', [['const perm = new Uint8Array(512);', 'export const perm = new Uint8Array(512);']]);

patch('world/forest.js', [
  [
    '  for (const t of trees) {\n    const full = t.tier === 0, some = t.tier === 1;',
    '  globalThis.__perTree = [];\n  for (const t of trees) {\n    const __l0 = leafDabs.length, __b0 = barkDabs.length;\n    const full = t.tier === 0, some = t.tier === 1;',
  ],
  [
    '\n  }\n\n  // --- the understorey',
    '\n    globalThis.__perTree.push({ tier: t.tier, type: t.type, leaves: (leafDabs.length - __l0) / 10, bark: (barkDabs.length - __b0) / 13 });\n  }\n\n  // --- the understorey',
  ],
  [
    '  for (let i = 0; i < 620; i++) {',
    '  const __u0 = leafDabs.length, __ub0 = barkDabs.length;\n  for (let i = 0; i < 620; i++) {',
  ],
  [
    '    if (wd < 2.3 || wd > 62 || clearingAt(x, z) > 0.6) continue;',
    '    if (wd < 2.3 || wd > 62 || clearingAt(x, z) > 0.6) continue;\n    globalThis.__saplings = (globalThis.__saplings || 0) + 1;',
  ],
  [
    '\n  // --- the shapes that carry the underpainting ---',
    '\n  globalThis.__understorey = { leaves: (leafDabs.length - __u0) / 10, bark: (barkDabs.length - __ub0) / 13 };\n\n  // --- the shapes that carry the underpainting ---',
  ],
  [
    '  return { group, shade, colliders, trees, counts: { trees: trees.length, bark: nb, leaves: nl } };',
    '  return { group, shade, colliders, trees, leafDabs, barkDabs, counts: { trees: trees.length, bark: nb, leaves: nl } };',
  ],
]);

const land = await import(new URL('./src/world/land.js', probe).href);
const noiseMod = await import(new URL('./src/world/noise.js', probe).href);
const forestMod = await import(new URL('./src/world/forest.js', probe).href);

await land.prepareLand(); // no pause: the whole ground is worked out before anything is planted

// 1. The seeded dice (rng(4471), the stream that plants the wood).
const dice = noiseMod.rng(4471);
const rng4471 = Array.from({ length: 64 }, () => dice());

// 2. Noise, the way distance and the clearing on one fixed 32 x 32 grid; wide enough to cover the land (|x| < 300).
const points = [];
for (let j = 0; j < 32; j++) for (let i = 0; i < 32; i++) points.push([(i - 16) * 17.9 + 0.3125, (j - 16) * 11.3 - 0.8125]);
const noiseValues = points.map(([x, z]) => noiseMod.noise(x, z));
const wayValues = points.map(([x, z]) => land.wayDist(x, z));
const clearingValues = points.map(([x, z]) => land.clearingAt(x, z));
const permutation = Array.from(noiseMod.perm);

// 3. The wood: tiers, types, the first trees, and dab counts per tier.
const forest = forestMod.createForest({});
const trees = forest.trees;
const perTier = [0, 1, 2].map((k) => trees.filter((t) => t.tier === k).length);
const typesPerTier = [0, 1, 2].map((k) => [0, 1, 2, 3].map((ty) => trees.filter((t) => t.tier === k && t.type === ty).length));
const heroIndex = trees.findIndex((t) => t.hero);
const first20 = trees.slice(0, 20).map(({ x, z, y, type, tier, r, h, family, seed, lean }) => ({ x, z, y, type, tier, r, h, family, seed, lean }));

const perTree = globalThis.__perTree;
if (perTree.length !== trees.length) throw new Error(`per-tree counters: ${perTree.length} for ${trees.length} trees`);
const sumBy = (rows, key, tier) => rows.filter((p) => p.tier === tier).reduce((a, p) => a + p[key], 0);
const leavesPerTier = [0, 1, 2].map((k) => sumBy(perTree, 'leaves', k));
const barkPerTier = [0, 1, 2].map((k) => sumBy(perTree, 'bark', k));
const perTreeFirst20 = perTree.slice(0, 20);
const last3 = trees.slice(-3).map(({ x, z, y, type, tier, r, h, family, seed, lean, hero }) => ({ x, z, y, type, tier, r, h, family, seed, lean, hero: !!hero }));
const perTreeLast3 = perTree.slice(-3);

const L = forest.leafDabs, B = forest.barkDabs;
const nl = L.length / 10, nb = B.length / 13;
const leafSum = (off) => { let s = 0; for (let i = 0; i < nl; i++) s += L[i * 10 + off]; return s; };
const barkSum = (off) => { let s = 0; for (let i = 0; i < nb; i++) s += B[i * 13 + off]; return s; };
const histogram = (arr, n, stride, off, values) => values.map((v) => { let c = 0; for (let i = 0; i < n; i++) if (arr[i * stride + off] === v) c++; return c; });

const totalLeaves = leavesPerTier.reduce((a, b) => a + b, 0) + globalThis.__understorey.leaves;
const totalBark = barkPerTier.reduce((a, b) => a + b, 0) + globalThis.__understorey.bark;
if (totalLeaves !== nl || totalBark !== nb) throw new Error(`counter mismatch: leaves ${totalLeaves} vs ${nl}, bark ${totalBark} vs ${nb}`);

// Leaf colour families are 0…4: birch trees carry family 4 (forest.js `add`), the rest 0…3.
const LEAF_FAMILIES = [0, 1, 2, 3, 4];
const leafFamilies = histogram(L, nl, 10, 8, LEAF_FAMILIES);
if (leafFamilies.reduce((a, b) => a + b, 0) !== nl) throw new Error(`leaf families outside ${LEAF_FAMILIES}`);

const golden = {
  note: 'Generated by tools/golden/dump.mjs from the reference src/ (three 0.186.1, Node ' + process.version + ').',
  rng4471_first64: rng4471,
  noise: { points, values: noiseValues },
  permutation,
  wayDist: { values: wayValues },
  clearingAt: { values: clearingValues },
  forest: {
    counts: forest.counts,
    trees: trees.length,
    perTier,
    typesPerTier,
    heroIndex,
    first20,
    leavesPerTier,
    barkPerTier,
    perTreeFirst20,
    last3,
    perTreeLast3,
    understorey: { ...globalThis.__understorey, saplings: globalThis.__saplings },
    leaves: { n: nl, sumX: leafSum(0), sumY: leafSum(1), sumZ: leafSum(2), sumSize: leafSum(7), families: leafFamilies, cores: histogram(L, nl, 10, 9, [0, 1]) },
    bark: { n: nb, sumX: barkSum(0), sumY: barkSum(1), sumZ: barkSum(2), sumAcross: barkSum(10), kinds: histogram(B, nb, 13, 11, [0, 1, 2, 3]) },
    firstLeaves: Array.from({ length: 24 }, (_, i) => L.slice(i * 10, i * 10 + 10)),
    firstBark: Array.from({ length: 12 }, (_, i) => B.slice(i * 13, i * 13 + 13)),
  },
};

mkdirSync(new URL('out/', GOLDEN), { recursive: true });
writeFileSync(new URL('out/golden.json', GOLDEN), JSON.stringify(golden, null, 1) + '\n');

console.log('rng(4471) first 3:', rng4471.slice(0, 3));
console.log('noise first 3:', noiseValues.slice(0, 3));
console.log('permutation head:', permutation.slice(0, 8), 'len', permutation.length);
console.log('trees:', trees.length, 'perTier (near, middle, far):', perTier, 'typesPerTier:', typesPerTier);
console.log('hero index:', heroIndex, 'counts:', forest.counts);
console.log('leaves per tier:', leavesPerTier, 'understorey:', globalThis.__understorey, 'saplings:', globalThis.__saplings);
console.log('bark per tier:', barkPerTier);
console.log('first tree:', first20[0]);
