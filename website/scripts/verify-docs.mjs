#!/usr/bin/env node
/** Audit the built tutorial, compiler guide, and real library reference. */
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { SITE, DIST, filesUnder, readText, readJson, parsePage, resolveLocal } from './website-tools.mjs';

const cache = new Map();
function page(file) {
  if (!cache.has(file)) cache.set(file, parsePage(file));
  return cache.get(file);
}
const files = [path.join(DIST, 'documentation/index.html'), path.join(DIST, 'index.html')];
for (const family of ['learn', 'reference', 'packages']) files.push(...filesUnder(path.join(DIST, family), '.html'));
assert(files.length > 130, 'Expected tutorial, guide, and all real stdlib module pages');
const errors = [];
let links = 0;
for (const file of files) {
  const parsed = page(file);
  if (parsed.duplicates.length) errors.push([path.relative(DIST, file), 'duplicate IDs', parsed.duplicates]);
  for (const href of parsed.links) {
    const local = resolveLocal(file, href);
    if (!local) continue;
    const { target, fragment } = local;
    if (!existsSync(target)) { errors.push([path.relative(DIST, file), href, 'missing target']); continue; }
    if (fragment && path.extname(target) === '.html' && !page(target).ids.has(fragment)) errors.push([path.relative(DIST, file), href, 'missing anchor']);
    links++;
  }
}
for (const excluded of ['library', 'overview', 'specifications', 'tutorials', 'design', 'examples', 'context']) assert(!existsSync(path.join(DIST, excluded)), `Excluded docs route must not be published on the website: ${excluded}`);
const statusFile = path.join(DIST, 'reference/16-support-and-roadmap/index.html');
const status = page(statusFile).text.join('');
for (const label of ['Coming soon', 'Partial', 'API only', 'Rust compiler']) assert(status.includes(label), label);
assert(readText(statusFile).includes('support-tag--planned'));
for (const file of ['learn/01-first-program/index.html', 'reference/15-ffi-layout-and-attributes/index.html']) assert(readText(path.join(DIST, file)).includes('data-language="cinch"'), 'Cinch examples must render as highlighted code');
assert(existsSync(path.join(DIST, 'packages/stdlib/index.html')), 'Missing stdlib package overview page');
assert(existsSync(path.join(DIST, 'packages/search/index.html')), 'Missing Hoogle API search page');
assert(existsSync(path.join(DIST, 'stdlib-search-index.json')), 'Missing Hoogle API search index');
const sources = readJson(path.join(SITE, 'src/data/library-sources.json')).modules;
for (const entry of sources) {
  for (const file of [`packages/stdlib/${entry.module}/index.html`, `packages/stdlib/${entry.module}/source/index.html`, `reference-sources/${entry.module}.cinch`]) assert(existsSync(path.join(DIST, file)), entry.module);
}
// Every page a retired dotted name owned must still answer, from the
// redirect table the generator writes. A destination that differs from the
// retired route only by case cannot be observed on a case-insensitive
// filesystem (macOS): the two paths are one directory there, so the target
// page itself is what lands on disk. Such a pair is skipped; the redirect
// is written and served on the Linux build.
for (const [from, to] of Object.entries(readJson(path.join(SITE, 'src/data/stdlib-redirects.json')).routes)) {
  if (from.toLowerCase() === to.toLowerCase()) continue;
  const file = path.join(DIST, from.slice(1), 'index.html');
  assert(existsSync(file), `Missing redirect page: ${from}`);
  assert(readText(file).includes(`url=${to}`), `Redirect ${from} does not point at ${to}`);
}
if (errors.length) {
  for (const error of errors.slice(0, 40)) console.log(error);
  throw new Error(`${errors.length} documentation link/anchor failures`);
}
console.log(`Checked ${files.length} reader/package/landing pages, ${links} local links, ${sources.length} stdlib module pages/source views/downloads, Hoogle search index, support labels, code rendering, and excluded routes`);
