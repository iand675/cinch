#!/usr/bin/env node
/** Check the built catalogue's navigable surface and downloadable archives. */
import assert from 'node:assert/strict';
import { existsSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { DIST as root, filesUnder, readText, readJson, parsePage, resolveLocal } from './website-tools.mjs';

const cache = new Map();
function page(file) {
  if (!cache.has(file)) cache.set(file, parsePage(file));
  return cache.get(file);
}
const fileAt = (...parts) => path.join(root, ...parts);
const check = (condition, ...message) => assert(condition, message.map((part) => typeof part === 'string' ? part : JSON.stringify(part)).join(', '));
const pages = [...filesUnder(fileAt('packages'), '.html'), fileAt('downloads/index.html'), fileAt('playground/index.html'), fileAt('telemetry/index.html')];
assert(existsSync(fileAt('packages/index.html')), 'the package catalogue page must be built');
assert(existsSync(fileAt('playground/index.html')), 'the WebGL + Web Audio playground page must be built');
assert(existsSync(fileAt('telemetry/index.html')), 'the compiler telemetry dashboard page must be built');
assert(existsSync(fileAt('telemetry/data.json')), 'the telemetry dataset endpoint must be built');
const telemetryData = readJson(fileAt('telemetry/data.json'));
assert(Array.isArray(telemetryData.snapshots) && telemetryData.snapshots.length >= 3, 'telemetry/data.json must carry recorded snapshots');
const telemetryHtml = readText(fileAt('telemetry/index.html')).toLowerCase();
assert(!telemetryHtml.includes('sample data'), 'telemetry page must not advertise sample data');
for (const wasmName of ['harmonic-scope.wasm', 'acoustic-field.wasm', 'orbital-clock.wasm', 'resonant-swarm.wasm', 'subtractive-synth.wasm']) {
  assert(existsSync(fileAt('playground', wasmName)), `missing compiled playground wasm: ${wasmName}`);
}
let links = 0;
for (const file of pages) {
  const parsed = page(file);
  check(parsed.duplicates.length === 0, file, parsed.duplicates);
  for (const href of parsed.links) {
    const local = resolveLocal(file, href);
    if (!local) continue;
    const { target, fragment } = local;
    check(existsSync(target), path.relative(root, file), href, 'missing destination');
    if (fragment && path.extname(target) === '.html') check(page(target).ids.has(fragment), path.relative(root, file), href, 'missing anchor');
    links++;
  }
}
const catalogue = readJson(fileAt('packages/index.json'));
assert(catalogue.sample === false, 'the catalogue must not advertise sample data');
assert(typeof catalogue.builtAt === 'string' && catalogue.builtAt, 'build time is required');
assert(typeof catalogue.offline === 'boolean');
const stdlibPackages = catalogue.packages.filter((p) => p.sourceKind === 'stdlib');
const registryPackages = catalogue.packages.filter((p) => p.sourceKind !== 'stdlib');
assert(stdlibPackages.length === 1 && stdlibPackages[0].name === 'stdlib', 'catalogue must include bundled stdlib package');
assert(existsSync(fileAt('packages/stdlib/index.html')), 'stdlib package overview page missing');
assert(existsSync(fileAt('packages/search/index.html')), 'API search page missing');
for (const mod of stdlibPackages[0].modules) {
  check(existsSync(fileAt('packages/stdlib', mod.name, 'index.html')), 'stdlib', mod.name, 'module page missing');
  check(existsSync(fileAt('packages/stdlib', mod.name, 'source/index.html')), 'stdlib', mod.name, 'source page missing');
}
if (catalogue.offline) {
  assert(registryPackages.length === 0, 'offline builds must not carry external registry package data');
  assert(catalogue.registry == null, 'offline builds have no registry source');
  const indexHtml = readText(fileAt('packages/index.html')).toLowerCase();
  assert(indexHtml.includes('offline catalogue'), 'the offline page must say the catalogue is offline');
  assert(!indexHtml.includes('sample data'));
  console.log(`Checked ${pages.length} package/download pages and ${links} local links for an offline catalogue (stdlib only).`);
} else if (catalogue.fallback) {
  assert(typeof catalogue.warning === 'string' && catalogue.warning, 'a fallback must explain the missing registry');
  const indexHtml = readText(fileAt('packages/index.html')).toLowerCase();
  assert(indexHtml.includes('cached catalogue'), 'the fallback page must say it used a cached catalogue');
  assert(!indexHtml.includes('sample data'), 'the fallback page must not advertise sample data');
  for (const pkg of registryPackages) for (const release of pkg.releases) check(existsSync(fileAt('packages', pkg.name, release.version, 'index.html')), pkg.name, release.version, 'fallback package page missing');
  console.log(`Checked ${pages.length} package/download pages and ${links} local links for stdlib + cached catalogue.`);
} else {
  const registry = catalogue.registry;
  assert(typeof registry === 'string' && registry, 'a live catalogue must name its registry');
  assert(registryPackages.length, 'a live catalogue must contain at least one public release');
  const indexHtml = readText(fileAt('packages/index.html'));
  assert(indexHtml.includes(registry), 'the catalogue index does not name its registry');
  assert(!indexHtml.toLowerCase().includes('sample data'), 'the live catalogue index still says sample data');
  assert(!indexHtml.includes('name="robots"'), 'the live catalogue index must be indexable');
  let expectedPages = 1 + stdlibPackages[0].modules.length * 2;
  for (const pkg of registryPackages) {
    check(pkg.registry === registry, pkg.name, 'registry mismatch');
    check(pkg.releases.length, pkg.name, 'no releases');
    for (const release of pkg.releases) {
      const base = fileAt('packages', pkg.name, release.version);
      const packagePage = path.join(base, 'index.html');
      check(existsSync(packagePage), pkg.name, release.version, 'package page missing');
      expectedPages++;
      const packageHtml = readText(packagePage);
      check(packageHtml.includes(registry), pkg.name, 'package page does not name its registry');
      check(packageHtml.includes(`--registry ${registry}`), pkg.name, 'install command must name the registry');
      assert(!packageHtml.toLowerCase().includes('sample data'));
      check(!packageHtml.includes('name="robots"'), pkg.name, 'live package page must be indexable');
      for (const mod of release.modules) {
        const modulePage = path.join(base, mod.name, 'index.html');
        const sourcePage = path.join(base, mod.name, 'source/index.html');
        check(existsSync(modulePage), pkg.name, release.version, mod.name, 'module page missing');
        check(existsSync(sourcePage), pkg.name, release.version, mod.name, 'source page missing');
        expectedPages += 2;
        const moduleHtml = readText(modulePage);
        assert(!moduleHtml.toLowerCase().includes('sample api'));
        assert(!moduleHtml.toLowerCase().includes('sample data'));
        if (!mod.declarations.length) check(moduleHtml.includes('.cinchdoc'), mod.name, 'page must explain generated declaration data');
        assert(!readText(sourcePage).toLowerCase().includes('sample listing'));
      }
    }
  }
  const builtPages = filesUnder(fileAt('packages'), '.html').length;
  check(builtPages >= expectedPages + 3, builtPages, expectedPages, 'missing catalogue routes');
}
const downloads = readText(fileAt('downloads/index.html'));
assert(!downloads.toLowerCase().includes('sample bundle'), 'downloads must not advertise sample bundles');
assert(downloads.includes('nightly-snapshot') && downloads.includes('data-nightly-downloads'));
assert(
  downloads.includes("--proto '=https' --tlsv1.2 -fsSL https://cinch.systems/install.sh") ||
    downloads.includes("--proto &#39;=https&#39; --tlsv1.2 -fsSL https://cinch.systems/install.sh"),
  'downloads must advertise the HTTPS/TLS 1.2 one-line installer',
);
assert(downloads.includes('chmod +x'), 'nightly binaries need executable instructions');
assert(existsSync(fileAt('install.sh')), 'public install.sh must be published at site root');
assert(page(fileAt('downloads/index.html')).links.includes('/install.sh'));
assert(page(fileAt('downloads/index.html')).links.includes('https://github.com/iand675/cinch/releases'));
const archives = fileAt('downloads/files');
assert(!existsSync(archives) || !readdirSync(archives).some((name) => name.endsWith('.zip')), 'sample archives must not be published');
const repository = 'https://github.com/iand675/cinch';
for (const file of [fileAt('index.html'), fileAt('downloads/index.html'), fileAt('packages/index.html'), ...filesUnder(fileAt('learn'), '.html')]) {
  const { links } = page(file);
  assert(links.includes(repository));
  assert(links.includes('/downloads/') && links.includes('/packages/'));
}
console.log(`Checked ${pages.length} package/download pages, ${links} local links, catalogue routes, nightly download wiring, and shared navigation.`);
