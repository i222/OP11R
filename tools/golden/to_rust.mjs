// Writes the Rust golden constants from out/golden.json in the golden folder (run dump.mjs first).
// The golden folder is tmp/golden by default, or GOLDEN_DIR.
// Generated files: src/engine/world/golden.rs (land and noise) and src/worlds/autumn/golden.rs (forest).
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const GOLDEN = pathToFileURL(
  `${resolve(process.env.GOLDEN_DIR ?? fileURLToPath(new URL('../../tmp/golden', import.meta.url)))}/`,
);
const g = JSON.parse(readFileSync(new URL('out/golden.json', GOLDEN), 'utf8'));
const repo = new URL('../../', import.meta.url);

const f = (v) => {
  if (!Number.isFinite(v)) throw new Error(`non-finite value ${v}`);
  const s = String(v);
  return /[.eE]/.test(s) ? s : `${s}.0`;
};
const list = (values, fmt = f) => values.map(fmt).join(', ');

const header = `//! Golden values from the reference project's own modules (Oil Paint \`src/world\`), dumped with Node v22
//! and three 0.186.1. Test-only: regenerate from the dump instead of editing by hand.
`;

const landRs = `${header}
/// Permutation table of \`src/world/noise.js\`: a Fisher–Yates shuffle of 0…255 seeded with 20261110, doubled.
pub(crate) const PERMUTATION: [u8; 512] = [${list(g.permutation, String)}];

/// Grid of sample points in row-major order (j outer, i inner): \`x = (i − 16)·17.9 + 0.3125\`,
/// \`z = (j − 16)·11.3 − 0.8125\` for \`i, j\` in \`0..32\`.
pub(crate) const GRID_POINTS: usize = 1024;

/// The grid point with the given index: \`(i − 16)·17.9 + 0.3125\`, \`(j − 16)·11.3 − 0.8125\`, \`index = j·32 + i\`.
pub(crate) fn grid_point(index: usize) -> (f64, f64) {
    let (i, j) = (index % 32, index / 32);
    ((i as f64 - 16.0) * 17.9 + 0.3125, (j as f64 - 16.0) * 11.3 - 0.8125)
}

/// \`noise(x, z)\` at the grid points (\`src/world/noise.js\`).
pub(crate) const NOISE_SAMPLES: [f64; GRID_POINTS] = [${list(g.noise.values)}];

/// \`wayDist(x, z)\` at the grid points (\`src/world/land.js\`, metres to the sampled way).
pub(crate) const WAY_DISTANCE: [f64; GRID_POINTS] = [${list(g.wayDist.values)}];

/// \`clearingAt(x, z)\` at the grid points (\`src/world/land.js\`, 1 inside the clearing).
pub(crate) const CLEARING_AT: [f64; GRID_POINTS] = [${list(g.clearingAt.values)}];
`;

const kind = ['Beech', 'Birch', 'Oak', 'Maple'];
const tierName = ['Near', 'Middle', 'Far'];
const tree = (t, hero) => `GoldenTree { x: ${f(t.x)}, z: ${f(t.z)}, y: ${f(t.y)}, species: TreeSpecies::${kind[t.type]}, tier: WorldTier::${tierName[t.tier]}, radius: ${f(t.r)}, height: ${f(t.h)}, family: ${t.family}, seed: ${f(t.seed)}, lean: [${f(t.lean[0])}, ${f(t.lean[1])}], hero: ${hero} }`;
const pair = (p) => `(${p.leaves}, ${p.bark})`;

const forest = g.forest;
const autumnRs = `${header}
use super::tree::TreeSpecies;
use crate::engine::contracts::WorldTier;

/// One planted tree from \`plant()\` in \`src/world/forest.js\` (ground height is \`heightAt\`).
pub(crate) struct GoldenTree {
    pub(crate) x: f64,
    pub(crate) z: f64,
    pub(crate) y: f64,
    pub(crate) species: TreeSpecies,
    pub(crate) tier: WorldTier,
    pub(crate) radius: f64,
    pub(crate) height: f64,
    pub(crate) family: u8,
    pub(crate) seed: f64,
    pub(crate) lean: [f64; 2],
    pub(crate) hero: bool,
}

/// The first 64 draws of \`rng(4471)\`, the stream that plants the wood.
pub(crate) const PLANT_DRAWS: [f64; 64] = [${list(g.rng4471_first64)}];

/// Trees planted in total, and per tier (near, middle, far).
pub(crate) const TREE_COUNT: usize = ${forest.trees};
pub(crate) const TIER_COUNTS: [usize; 3] = [${forest.perTier.join(', ')}];

/// Species per tier, in the order beech, birch, oak, maple.
pub(crate) const SPECIES_COUNTS: [[usize; 4]; 3] = [${forest.typesPerTier.map((row) => `[${row.join(', ')}]`).join(', ')}];

/// Index of the hero oak in the planting order.
pub(crate) const HERO_INDEX: usize = ${forest.heroIndex};

/// The first 20 trees in planting order.
pub(crate) const FIRST_TREES: [GoldenTree; 20] = [
${forest.first20.map((t) => `    ${tree(t, false)},`).join('\n')}
];

/// The hero oak and the two beeches at the start, in planting order.
pub(crate) const LAST_TREES: [GoldenTree; 3] = [
${forest.last3.map((t) => `    ${tree(t, t.hero)},`).join('\n')}
];

/// Leaf and bark dabs per tree for the first 20 trees, and for the last three.
pub(crate) const FIRST_TREE_DABS: [(usize, usize); 20] = [${forest.perTreeFirst20.map(pair).join(', ')}];
pub(crate) const LAST_TREE_DABS: [(usize, usize); 3] = [${forest.perTreeLast3.map(pair).join(', ')}];

/// Leaf and bark dabs per tier (near, middle, far), the understorey, and totals over every dab.
pub(crate) const LEAVES_PER_TIER: [usize; 3] = [${forest.leavesPerTier.join(', ')}];
pub(crate) const BARK_PER_TIER: [usize; 3] = [${forest.barkPerTier.join(', ')}];
pub(crate) const UNDERSTOREY_LEAVES: usize = ${forest.understorey.leaves};
pub(crate) const UNDERSTOREY_BARK: usize = ${forest.understorey.bark};
pub(crate) const UNDERSTOREY_SAPLINGS: usize = ${forest.understorey.saplings};
pub(crate) const LEAF_TOTAL: usize = ${forest.leaves.n};
pub(crate) const BARK_TOTAL: usize = ${forest.bark.n};
/// Sums of the leaf positions (x, y, z) and sizes, over all leaf dabs in emission order.
pub(crate) const LEAF_POSITION_SUMS: [f64; 3] = [${f(forest.leaves.sumX)}, ${f(forest.leaves.sumY)}, ${f(forest.leaves.sumZ)}];
pub(crate) const LEAF_SIZE_SUM: f64 = ${f(forest.leaves.sumSize)};
/// Leaf dabs per colour family (0…4) and per core flag (touch, dark inside).
pub(crate) const LEAF_FAMILY_COUNTS: [usize; ${forest.leaves.families.length}] = [${forest.leaves.families.join(', ')}];
pub(crate) const LEAF_CORE_COUNTS: [usize; 2] = [${forest.leaves.cores.join(', ')}];
/// Sums of the bark positions (x, y, z) and across-sizes, and bark marks per kind (beech, birch, oak, maple).
pub(crate) const BARK_POSITION_SUMS: [f64; 3] = [${f(forest.bark.sumX)}, ${f(forest.bark.sumY)}, ${f(forest.bark.sumZ)}];
pub(crate) const BARK_ACROSS_SUM: f64 = ${f(forest.bark.sumAcross)};
pub(crate) const BARK_KIND_COUNTS: [usize; 4] = [${forest.bark.kinds.join(', ')}];

/// The first leaf dabs in emission order: position, normal, seed, size, family, core.
pub(crate) const FIRST_LEAVES: [[f64; 10]; 6] = [
${forest.firstLeaves.slice(0, 6).map((row) => `    [${list(row)}],`).join('\n')}
];
`;

writeFileSync(new URL('src/engine/world/golden.rs', repo), landRs);
writeFileSync(new URL('src/worlds/autumn/golden.rs', repo), autumnRs);
console.log('wrote src/engine/world/golden.rs and src/worlds/autumn/golden.rs');
