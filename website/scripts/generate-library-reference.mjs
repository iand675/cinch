#!/usr/bin/env node
/** Generate the standard-library reference from checked interfaces.
 *
 * The module list comes from `seed/prelude/package.toml`. A module's name is
 * its path without `.cinch` (`data/symbol.cinch` is `data/symbol`); a facade
 * entry carries an explicit `name` (`{ name = "prelude", path = "prelude.cinch" }`).
 * Pages are written to `library/` under that path-derived name, and every page
 * that a pre-rename dotted name used to own keeps working through a generated
 * redirect (`website/src/data/stdlib-redirects.json`).
 *
 * A temporary project and a private package store leave repository caches alone.
 * Run: node scripts/generate-library-reference.mjs --compiler /path/to/cinch
 */
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync, existsSync, mkdirSync, readdirSync, mkdtempSync, rmSync, rmdirSync, statSync } from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { ROOT, SITE, filesUnder, readText, readJson, digest, escapeHtml as esc_html, asciiJson, run, which } from './website-tools.mjs';
import * as ctf from './cinch-type-format.mjs';
import { DESCRIPTIONS } from './library-descriptions.mjs';

const PRELUDE = path.join(ROOT, 'seed/prelude');
const MANIFEST_PATH = path.join(PRELUDE, 'package.toml');
const OUTPUT = path.join(ROOT, 'library');
const MANIFEST = path.join(SITE, 'src/data/library-sources.json');
const SEARCH_INDEX = path.join(SITE, 'public/stdlib-search-index.json');
const REDIRECTS = path.join(SITE, 'src/data/stdlib-redirects.json');
const FACADE = 'prelude';
const STDLIB_BASE = '/packages/stdlib';
const SEARCH_URL = '/packages/search/';
const SUMMARIES = {};
const BUILTIN_TYPE_LINKS = {};
for (const name of ['Int', 'Nat', 'Bool', 'Char', 'String', 'Bytes', 'Array', 'Ordering', 'Symbol', 'Path', 'Json']) BUILTIN_TYPE_LINKS[name] = `${STDLIB_BASE}/data/${name.toLowerCase()}/`;
for (const name of ['I8', 'I16', 'I32', 'I64', 'Isize', 'U8', 'U16', 'U32', 'U64', 'Usize', 'F32', 'F64']) BUILTIN_TYPE_LINKS[name] = `${STDLIB_BASE}/data/machine/`;
for (const name of ['I128', 'U128']) BUILTIN_TYPE_LINKS[name] = `${STDLIB_BASE}/data/wide/`;
Object.assign(BUILTIN_TYPE_LINKS, {
  Unit: '/reference/04-types-and-kinds/', Io: '/reference/09-effects-and-capabilities/', IO: '/reference/09-effects-and-capabilities/', Diverge: '/reference/09-effects-and-capabilities/',
  Mut: '/reference/10-ownership-and-memory/', Ref: '/reference/10-ownership-and-memory/', Async: '/reference/13-concurrency-and-runtime/', Cancel: '/reference/13-concurrency-and-runtime/', Scope: '/reference/13-concurrency-and-runtime/',
  STM: `${STDLIB_BASE}/effect/stm/`, TVar: `${STDLIB_BASE}/effect/stm/`, MVar: `${STDLIB_BASE}/effect/concurrent/mvar/`, Throw: `${STDLIB_BASE}/effect/throw/`,
});
const describe = (name) => DESCRIPTIONS[name] || SUMMARIES[name] || `The ${name} module.`;
export function summarize(markdown) {
  const text = markdown.replace(/\[([^\]]+)\]\([^)]+\)/g, '$1').replace(/[`*_]/g, '').trim().split(/\s+/).join(' ');
  const summary = /^(.+?[.!?])(?:\s|$)/.exec(text)?.[1] ?? text;
  return [...summary].slice(0, 220).join('').trimEnd() + ([...summary].length > 220 ? '…' : '');
}
/** Parse the `modules` array of `seed/prelude/package.toml`.
 *
 * A module is named by its path without `.cinch`; a facade adds `name`.
 * The parser reads only the entry objects, because that is all this file
 * carries: one array of inline tables, one per module.
 */
export function readPackageManifest() {
  const text = readText(MANIFEST_PATH);
  const packageName = /^\s*name\s*=\s*"([^"]+)"/m.exec(text)?.[1] ?? 'cinch/stdlib';
  const version = /^\s*version\s*=\s*"([^"]+)"/m.exec(text)?.[1] ?? '0.1.0';
  const modules = [];
  for (const match of text.matchAll(/\{\s*([^{}]+?)\s*\}/g)) {
    const fields = Object.fromEntries([...match[1].matchAll(/(\w+)\s*=\s*("([^"]*)"|true|false)/g)].map((row) => [row[1], row[3] ?? row[2]]));
    if (!fields.path?.endsWith('.cinch')) continue;
    modules.push({ name: fields.name ?? fields.path.slice(0, -6), path: fields.path, facade: fields.facade === 'true' });
  }
  if (!modules.length) throw new Error(`${MANIFEST_PATH}: no module entries`);
  return { name: packageName, version, modules };
}

/** The module list keyed by name, with the source file each name resolves to. */
export function sources() {
  const modules = readPackageManifest().modules;
  const files = new Map(filesUnder(PRELUDE, '.cinch').map((file) => [path.relative(PRELUDE, file).split(path.sep).join('/'), file]));
  return Object.fromEntries(modules.map((module) => {
    const file = files.get(module.path);
    if (!file) throw new Error(`${MANIFEST_PATH}: ${module.name} names a missing source ${module.path}`);
    return [module.name, file];
  }));
}

/** A module name as a URL path: `data/symbol` stays `data/symbol`. */
export const routeOf = (name) => name.split('/').map(encodeURIComponent).join('/');

/** The leading path segment, which groups modules in the reference index. */
export const familyOf = (name) => name.includes('/') ? name.slice(0, name.indexOf('/')) : name;
export function anchor(kind, name) {
  const prefix = { type: 't', ctor: 'k', class: 'c', method: 'm', value: 'v', instance: 'i' }[kind] ?? 'v';
  if (/^[A-Za-z0-9_-]+$/.test(name)) return `${prefix}-${name}`;
  const dash = name.indexOf('-');
  if (dash >= 0) {
    const head = name.slice(0, dash), tail = name.slice(dash + 1);
    if (/^[A-Za-z0-9_]+$/.test(head) && tail && !/[A-Za-z0-9]/.test(tail)) return `${prefix}-${head}-op-${Buffer.from(tail).toString('hex')}`;
  }
  if (!/[A-Za-z0-9]/.test(name)) return `${prefix}-op-${Buffer.from(name).toString('hex')}`;
  const safe = name.replace(/[^A-Za-z0-9_-]/gu, (character) => `_${Buffer.from(character).toString('hex')}_`).replace(/^_+|_+$/g, '');
  return `${prefix}-${safe}`;
}
function alloc_anchor(used, kind, name) {
  const base = anchor(kind, name);
  let candidate = base, number = 2;
  while (used.has(candidate)) candidate = `${base}-${number++}`;
  used.add(candidate);
  return candidate;
}
const public_class = (item) => Boolean(item.exports?.length);
const markdown_text = (text) => text.replaceAll('|', '\\|').replaceAll('\n', ' ');
function* flatten_decls(declarations) {
  for (const declaration of declarations) { yield declaration; yield* flatten_decls(declaration.children); }
}
function doc_json(compiler, file, module, iface, allowOrphans = false) {
  const args = ['doc', 'extract', file, '--module', module, '--legacy'];
  if (iface) args.push('--iface', iface);
  const result = run(compiler, args, { timeout: 120000 });
  // A module header comment is not attached to a declaration, so the
  // extractor reports it as an orphan and exits 1 while still writing the
  // full document. The header is the module's own prose, so it is read from
  // the orphan list rather than treated as a failure.
  if (![0, 1, 2].includes(result.status) || !result.stdout.trim()) throw new Error(`${file}: cinch doc extract failed\n${result.stderr}`);
  const parsed = JSON.parse(result.stdout);
  if (result.status === 1 && !allowOrphans) {
    const stray = parsed.orphans.filter((orphan) => orphan.kind !== 'leading');
    if (stray.length) throw new Error(`${file}: ${stray.length} documentation block(s) attach to no declaration`);
  }
  return parsed;
}
function highlighted_markdown(compiler, text) {
  if (!text.includes('```cinch')) return text;
  const result = run(compiler, ['doc', 'markdown'], { input: text, timeout: 120000 });
  if (result.status) throw new Error(`cinch doc markdown failed\n${result.stderr}`);
  return result.stdout;
}
export function resolve_symbol_links(markdown, links) {
  return markdown.replace(/\[([^\]]+)\]\(symbol:([^)\s]+)\)/g, (_, label, target) => links[target] ? `[${label}](${links[target]})` : label);
}
/** Read the checked interfaces out of a `CINCHPK1` package.
 *
 * The compiler writes one package per check (`build/<entry>.cpk`). Its
 * format is a fixed 88-byte header and nine sections: strings, module
 * index, value exports, checked bodies, edges, nodes, operands, one
 * contract document per module, and the optional structured ABI. The
 * documents are a tagged binary encoding of the interface JSON, which is
 * what this reader decodes; bodies stay opaque because documentation only
 * needs the contract.
 */
export function readPackage(file) {
  const data = readFileSync(file);
  const word = (at) => data.readUInt32LE(at);
  if (data.length < 88 || data.subarray(0, 8).toString('latin1') !== 'CINCHPK1') throw new Error(`${file}: not a CINCHPK1 interface package`);
  if (word(8) !== data.length || word(12) !== 1) throw new Error(`${file}: unsupported interface package header`);
  const sections = [];
  for (let index = 0; index < 9; index += 1) {
    const start = word(16 + index * 8), length = word(20 + index * 8);
    sections.push(data.subarray(start, start + length));
  }
  const [strings, modules, , , , , , documents] = sections;
  const count = strings.readUInt32LE(0), textAt = 4 + count * 8, text = strings.subarray(textAt);
  const span = (at, length) => text.subarray(at, at + length).toString('utf8');
  const string = (id) => span(strings.readUInt32LE(4 + id * 8), strings.readUInt32LE(8 + id * 8));
  function value(document) {
    let at = 0;
    const take = () => { const next = document.readUInt32LE(at); at += 4; return next; };
    function read() {
      const tag = take();
      switch (tag) {
        case 0: return null;
        case 1: return false;
        case 2: return true;
        case 3: { const lo = take(), hi = take(); return lo + hi * 4294967296; }
        case 4: return string(take());
        case 5: { const n = take(), out = []; for (let i = 0; i < n; i += 1) out.push(read()); return out; }
        case 6: {
          const n = take(), out = {};
          for (let i = 0; i < n; i += 1) { const key = string(take()); out[key] = read(); }
          return out;
        }
        // A packed checked body (tag 9) is a reference into the body
        // sections, which documentation never reads.
        case 9: take(); return null;
        default: throw new Error(`${file}: unknown interface document tag ${tag}`);
      }
    }
    return read();
  }
  const interfaces = {};
  for (let row = 0; row < modules.length; row += 36) {
    const name = span(modules.readUInt32LE(row), modules.readUInt32LE(row + 4));
    const at = modules.readUInt32LE(row + 24), length = modules.readUInt32LE(row + 28);
    interfaces[name] = value(documents.subarray(at, at + length));
  }
  return interfaces;
}

/** The interface file for a module: a path name nests (`data/list`). */
const interfaceFile = (directory, name) => path.join(directory, ...name.split('/')) + '.cinchif';

function unpack(packageFile, output) {
  for (const [name, iface] of Object.entries(readPackage(packageFile))) {
    const file = interfaceFile(output, name);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, JSON.stringify(iface));
  }
}
/** Check the standard library and return one interface per module.
 *
 * A single check of a program that imports every module produces one
 * `.cpk` holding the whole closure, which is the cheapest way to obtain
 * every contract at once. A module the compiler rejects is reported and
 * left undocumented rather than failing the run: the reference states
 * which modules it could not read, and the rest still regenerate.
 */
async function collect_interfaces(compiler, saveDirectory) {
  const work = mkdtempSync(path.join(os.tmpdir(), 'cinch-library-'));
  const manifest = readPackageManifest();
  const allSources = sources();
  const orderedNames = manifest.modules.map((module) => module.name).filter((name) => Object.hasOwn(allSources, name));
  const env = { ...process.env, CINCH_STORE: path.join(work, 'store'), CINCH_STDLIB: PRELUDE, RUST_MIN_STACK: '67108864' };
  const interfaces = saveDirectory ? path.resolve(saveDirectory) : path.join(work, 'interfaces');
  mkdirSync(interfaces, { recursive: true });
  const failures = [];
  const has = (name) => existsSync(interfaceFile(interfaces, name));
  // Each check owns its own entry directory so several run at once; they
  // share the package store, which is content addressed.
  const lane = (id) => { const directory = path.join(work, 'lane-' + id); mkdirSync(directory, { recursive: true }); return directory; };
  function checkBatch(names, id = 0) {
    const directory = lane(id);
    writeFileSync(path.join(directory, 'Main.cinch'), names.map((name, index) => `import ${name} as m${index}\n`).join('') + '\nmain: Int\nmain = 0\n');
    const result = run(compiler, ['check', 'Main.cinch'], { cwd: directory, env, timeout: 1800000 });
    if (result.status) return (result.stderr || `cinch check exited with status ${result.status}`).trim();
    unpack(path.join(directory, 'build/Main.cpk'), interfaces);
    rmSync(path.join(directory, 'build'), { recursive: true, force: true });
    return null;
  }
  // The implicit prelude is checked first so its closure is in hand even
  // if every explicit import were to fail.
  const preludeError = checkBatch([]);
  if (preludeError) { rmSync(work, { recursive: true, force: true }); throw new Error(`Compiler rejected the prelude:\n${preludeError}`); }
  const remaining = orderedNames.filter((name) => !has(name));
  // Modules are checked one at a time, three at once, because most of this
  // library is rejected by the current revision's termination checker: a
  // rejected batch costs a full check and then every member is checked
  // again alone, which is more work than checking each module directly. A
  // rejection is reported and left undocumented; the rest of the library
  // still regenerates, and a module with no interface has no page.
  const queue = remaining.slice();
  let next = 0;
  const lanes = Array.from({ length: 3 }, async (_, id) => {
    while (next < queue.length) {
      const name = queue[next];
      next += 1;
      if (has(name)) continue;
      const error = checkBatch([name], id);
      if (error) { failures.push({ module: name, error }); console.log('Could not check ' + name); }
      else console.log('Checked ' + name);
    }
  });
  await Promise.all(lanes);
  return { work, interfaces, failures };
}

const setdefault = (map, name, value) => { if (!Object.hasOwn(map, name)) map[name] = value; };
/** Write a generated page, creating the directory its module path needs. */
function writePage(file, content) {
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, content);
}
function build_global_maps(allSources, interfaces) {
  const typeLinks = { ...BUILTIN_TYPE_LINKS }, symbolLinks = Object.create(null), byType = Object.create(null), byClass = Object.create(null);
  const priority = (name) => name === FACADE ? 2 : name === 'data/core' ? 1 : 0;
  const ordered = Object.keys(allSources).filter((name) => Object.hasOwn(interfaces, name)).sort((a, b) => priority(a) - priority(b) || (a < b ? -1 : a > b ? 1 : 0));
  for (const mod of ordered) {
    const exp = interfaces[mod].exports;
    for (const ty of exp.types) {
      if (ty.kind === 'signature') continue;
      const href = `${STDLIB_BASE}/${mod}/#${anchor('type', ty.name)}`;
      const identity = ty.identity ?? `${mod}.${ty.name}`;
      if (mod !== FACADE) for (const key of [identity, `${mod}.${ty.name}`, ty.name]) { setdefault(typeLinks, key, href); setdefault(symbolLinks, key, href); }
      for (const ctor of ty.ctors ?? []) if (mod !== FACADE) {
        const href = `${STDLIB_BASE}/${mod}/#${anchor('ctor', ctor.name)}`;
        setdefault(symbolLinks, `${mod}.${ty.name}.${ctor.name}`, href);
        setdefault(symbolLinks, `${mod}.${ctor.name}`, href);
      }
    }
    for (const sig of exp.signatures) {
      if (!(public_class(sig) || sig.methods.some((method) => method.exports?.length))) continue;
      const href = `${STDLIB_BASE}/${mod}/#${anchor('class', sig.name)}`;
      const identity = sig.identity ?? `${mod}.${sig.name}`;
      if (mod !== FACADE) for (const key of [identity, `${mod}.${sig.name}`, sig.name]) { setdefault(typeLinks, key, href); setdefault(symbolLinks, key, href); }
      for (const method of sig.methods) if (method.exports?.length && mod !== FACADE) {
        const href = `${STDLIB_BASE}/${mod}/#${anchor('method', `${sig.name}-${method.name}`)}`;
        setdefault(symbolLinks, `${identity}.${method.name}`, href);
        setdefault(symbolLinks, `${mod}.${method.name}`, href);
      }
    }
    for (const value of exp.values) if (mod !== FACADE) {
      const href = `${STDLIB_BASE}/${mod}/#${anchor('value', value.name)}`;
      for (const key of [value.symbol ?? `${mod}.${value.name}`, `${mod}.${value.name}`, value.name]) setdefault(symbolLinks, key, href);
    }
  }
  const seen = new Set();
  for (const mod of Object.keys(allSources).filter((name) => Object.hasOwn(interfaces, name)).sort()) {
    if (mod === FACADE) continue;
    for (const instance of interfaces[mod].exports.instances) {
      const id = instance.id ?? '', target = instance.target ?? '', key = JSON.stringify([id, target]);
      if (seen.has(key)) continue;
      seen.add(key);
      const [cls, type] = ctf.extract_instance_heads(target);
      const row = { id, module: mod, target, implicit: Boolean(instance.implicit) };
      if (cls) { if (!Object.hasOwn(byClass, cls)) byClass[cls] = []; byClass[cls].push(row); }
      if (type) { if (!Object.hasOwn(byType, type)) byType[type] = []; byType[type].push(row); }
    }
  }
  return { typeLinks, symbolLinks, byType, byClass };
}
function render_instances_drawer(rows, links) {
  if (!rows.length) return '';
  const items = rows.map((row) => {
    const [, target] = ctf.link_instance_target(row.target, links);
    return `<li><code>${target}</code> <span class="doc-inst-meta">${row.implicit ? 'implicit' : 'explicit'} · <a href="${STDLIB_BASE}/${esc_html(row.module)}/#instances">${esc_html(row.module)}</a></span></li>`;
  });
  return `<details class="doc-instances"><summary>Instances (${rows.length})</summary><ul>${items.join('')}</ul></details>`;
}
export function render_entry_block(id, signature, body, module, line, extra = '') {
  const links = [`<a href="#${esc_html(id)}" title="Permalink">#</a>`];
  if (module) links.push(`<a href="${STDLIB_BASE}/${esc_html(module)}/source/${line ? `#L${line}` : ''}" title="${line ? `View source at line ${line}` : 'View source'}">Source</a>`);
  const bar = `<div class="doc-sig-bar"><code class="doc-sig">${signature}</code><span class="doc-sig-links">${links.join('')}</span></div>`;
  const parts = [`<article class="doc-entry" id="${esc_html(id)}">`, bar];
  if (body.trim() || extra.trim()) {
    parts.push('<div class="doc-body">');
    if (body.trim()) parts.push('', body.trim(), '');
    if (extra.trim()) parts.push(extra.trim());
    parts.push('</div>');
  }
  parts.push('</article>', '');
  return parts.join('\n');
}
/** The retired dotted name of every page the reference used to publish.
 *
 * `website/src/data/stdlib-redirects.json` records it once, so a page that
 * moves from `Data.List` to `data/list` answers the old URL with a
 * permanent redirect. The table is authored from the previous manifest;
 * regeneration leaves it in place because the routes it protects outlive
 * the pages that created them.
 */
export function readRedirects() {
  if (!existsSync(REDIRECTS)) return {};
  // `routes` are served now; `pending` are authored and waiting for the
  // module they name to check. Both are permanent retired routes.
  const table = readJson(REDIRECTS);
  return { ...(table.pending ?? {}), ...(table.routes ?? {}) };
}

function writeRedirects() {
  const routes = readRedirects();
  // A redirect is only written when its target has a page. A module the
  // compiler rejects has no page, so the retired route has nothing to
  // answer with; the entry stays in the authored table and starts working
  // again when that module checks.
  const live = {};
  const pending = {};
  for (const [from, to] of Object.entries(routes)) {
    const name = to.slice('/packages/stdlib/'.length).replace(/\/$/, '');
    if (existsSync(path.join(OUTPUT, name + '.md'))) live[from] = to;
    else pending[from] = to;
  }
  const sorted = (map) => Object.fromEntries(Object.entries(map).sort(([a], [b]) => (a < b ? -1 : 1)));
  writeFileSync(REDIRECTS, asciiJson({
    schema: 1,
    description: 'Permanent routes for standard-library pages published under a retired dotted module name.',
    routes: sorted(live),
    pending: sorted(pending),
  }, 2) + '\n');
  return { count: Object.keys(live).length, waiting: Object.keys(pending).length };
}

function generate(ifaces, compiler, failures = []) {
  const allSources = sources(), interfaces = {}, documents = {}, docById = new Map(), comments = {}, linesById = new Map(), linesByName = new Map();
  for (const [name, file] of Object.entries(allSources)) {
    const iface = interfaceFile(ifaces, name);
    if (!existsSync(iface)) { failures.push({ module: name, error: 'no checked interface: the compiler rejected this module' }); continue; }
    interfaces[name] = readJson(iface);
    const parsed = documents[name] = doc_json(compiler, file, name, iface);
    // The module header is the file's leading comment block. The extractor
    // reports it as a leading orphan (it belongs to the module, not to a
    // declaration), so it is the module's own prose.
    const header = parsed.doc?.markdown ?? parsed.orphans.find((orphan) => orphan.kind === 'leading')?.text ?? '';
    if (header.trim()) SUMMARIES[name] = summarize(header);
    comments[name] = {};
    for (const declaration of flatten_decls(parsed.declarations)) {
      docById.set(declaration.id, declaration);
      linesById.set(declaration.id, declaration.source.line);
      linesByName.set(JSON.stringify([name, declaration.name]), declaration.source.line);
      if (declaration.doc) comments[name][declaration.name] = { line: declaration.source.line, doc: declaration.doc.markdown };
    }
  }
  const { typeLinks, symbolLinks, byType, byClass } = build_global_maps(allSources, interfaces);
  const downloads = path.join(SITE, 'public/reference-sources');
  mkdirSync(downloads, { recursive: true });
  function info(identity, name, fallbackModule = '') {
    const declaration = docById.get(identity);
    if (declaration?.doc) {
      const tags = declaration.doc.tags;
      return { line: declaration.source.line, doc: declaration.doc.markdown, params: tags.params ?? [], typeParams: tags.typeParams ?? [], fields: tags.fields ?? [], returns: tags.returns, safety: tags.safety, errors: tags.errors, laws: tags.laws ?? [], effects: tags.effects ?? [], since: tags.since, deprecated: tags.deprecated, experimental: tags.experimental };
    }
    const mod = identity.includes('.') ? identity.slice(0, identity.lastIndexOf('.')) : fallbackModule;
    const fallback = comments[mod] && Object.hasOwn(comments[mod], name) ? comments[mod][name] : undefined;
    if (fallback) return fallback;
    return { line: linesById.get(identity) || linesByName.get(JSON.stringify([mod, name])) || linesByName.get(JSON.stringify([fallbackModule, name])) || 0, doc: '' };
  }
  function format_body(item) {
    const prose = resolve_symbol_links(item.doc ?? '', symbolLinks), parts = [], extras = [];
    if (prose.trim()) parts.push(prose.trim());
    for (const [label, key] of [['Parameters', 'params'], ['Type parameters', 'typeParams'], ['Fields', 'fields']]) {
      if (item[key]?.length) extras.push(`**${label}**`, '', ...item[key].map((row) => `- \`${row.name}\`: ${resolve_symbol_links(row.text, symbolLinks)}`), '');
    }
    for (const [label, key] of [['Returns', 'returns'], ['Safety', 'safety'], ['Errors', 'errors']]) if (item[key]) extras.push(`**${label}:** ${resolve_symbol_links(String(item[key]), symbolLinks)}`, '');
    for (const [label, key] of [['Laws', 'laws'], ['Effects', 'effects']]) if (item[key]?.length) extras.push(`**${label}**`, '', ...item[key].map((row) => `- ${resolve_symbol_links(String(row), symbolLinks)}`), '');
    const meta = [];
    if (item.since) meta.push(`Since \`${item.since}\``);
    if (item.deprecated) meta.push(`Deprecated: ${item.deprecated}`);
    if (item.experimental) meta.push(`Experimental: ${item.experimental}`);
    if (meta.length) extras.push(meta.join(' · '), '');
    if (extras.length) parts.push(extras.join('\n').trim());
    return parts.join('\n\n');
  }
  let totalValues = 0, totalMethods = 0;
  const entries = [], searchEntries = [];
  for (const [name, file] of Object.entries(allSources)) {
    if (!Object.hasOwn(interfaces, name)) continue;
    const exp = interfaces[name].exports, text = readText(file);
    const download = path.join(downloads, ...name.split('/')) + '.cinch';
    mkdirSync(path.dirname(download), { recursive: true });
    writeFileSync(download, text);
    const imports = [...new Set([...text.matchAll(/^import ([\w/-]+)/gm)].map((match) => match[1]))].sort();
    const used = new Set(['synopsis', 'types', 'signatures', 'values', 'operator-fixities', 'instances', 'dependencies']);
    const importNote = name === FACADE ? 'Implicitly in scope.' : `<code>import ${esc_html(name)}</code>`;
    const modBar = `<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> ${importNote}</div><div class="doc-mod-bar-links"><a href="${STDLIB_BASE}/${esc_html(name)}/source/">View source</a><a href="${SEARCH_URL}?q=%2B${esc_html(name)}">Search module</a><a href="/reference-sources/${esc_html(name)}.cinch" download="${esc_html(name)}.cinch">Download .cinch</a><a href="${STDLIB_BASE}/">All stdlib modules</a></div></div>`;
    const lines = [`# ${name}`, '', describe(name), '', modBar, ''];
    if (imports.length) lines.push(`**Dependencies:** ${imports.map((module) => Object.hasOwn(allSources, module) ? `[${module}](${module}.md)` : `\`${module}\``).join(', ')}.`, '');
    let header = documents[name].doc?.markdown ?? documents[name].orphans.find((orphan) => orphan.kind === 'leading')?.text ?? '';
    if (!header) header = text.split(/^module /m, 1)[0].split(/\r?\n/).map((line) => line.replace(/^-- ?/, '')).join('\n').trim();
    if (header) lines.push('<details class="doc-notes"><summary>Module notes</summary>', '', resolve_symbol_links(header, symbolLinks), '', '</details>', '');
    const synopsis = [], typesMd = [], signaturesMd = [], valuesMd = [];
    const sourceModule = (identity) => identity.includes('.') && Object.hasOwn(allSources, identity.slice(0, identity.lastIndexOf('.'))) ? identity.slice(0, identity.lastIndexOf('.')) : name;
    function addSearch(symbol, kind, signature, description, id, line, module = name) {
      searchEntries.push({ m: name, n: symbol, k: kind, s: signature, d: description, h: id, l: line || 0, ...(module !== name ? { sm: module } : {}) });
    }
    const synopsisRow = (id, symbol, signature, sub = false) => `<li${sub ? ' class="syn-sub"' : ''}><a class="syn-name" href="#${esc_html(id)}">${esc_html(symbol)}</a><code class="syn-sig">${signature}</code></li>`;
    const publicTypes = exp.types.filter((ty) => ty.kind !== 'signature');
    for (const ty of publicTypes) {
      const id = alloc_anchor(used, 'type', ty.name);
      const [paramsPlain, paramsHtml] = ctf.format_type_params(ty.parameters ?? []);
      let plainSig, sigHtml;
      if (ty.refinement) {
        const refinement = ty.refinement;
        plainSig = `type ${ty.name} ${paramsPlain}`.trimEnd() + ` = refine (${refinement.binder} :: ${ctf.pretty_scheme(refinement.carrier)}) with ${refinement.predicate}`;
        sigHtml = `<span class="tok-keyword">type</span> <strong class="doc-decl-name tok-constructor">${esc_html(ty.name)}</strong>` + (paramsHtml ? ` ${paramsHtml}` : '') + ` = <span class="tok-keyword">refine</span> (<span class="tok-variable">${esc_html(refinement.binder)}</span> :: ${ctf.scheme_to_html(refinement.carrier, typeLinks)}) <span class="tok-keyword">with</span> ${esc_html(refinement.predicate)}`;
      } else {
        plainSig = `${ty.kind} ${ty.name} ${paramsPlain}`.trimEnd();
        sigHtml = `<span class="tok-keyword">${esc_html(ty.kind)}</span> <strong class="doc-decl-name tok-constructor">${esc_html(ty.name)}</strong>` + (paramsHtml ? ` ${paramsHtml}` : '');
      }
      const identity = ty.identity ?? `${name}.${ty.name}`, mod = sourceModule(identity), item = info(identity, ty.name, name), children = [];
      if (ty.ctors?.length) {
        const constructors = [];
        for (const ctor of ty.ctors) {
          const ctorId = alloc_anchor(used, 'ctor', ctor.name);
          const raw = ctor.scheme || [...(ctor.fields ?? []), ty.name].join(' -> ');
          const html = `<strong class="tok-constructor">${esc_html(ctor.name)}</strong> :: ${ctf.scheme_to_html(raw, typeLinks)}`;
          const ctorInfo = info(`${name}.${ty.name}.${ctor.name}`, ctor.name, mod), doc = (ctorInfo.doc ?? '').trim();
          const prose = doc ? `<div class="doc-child-prose">${esc_html(summarize(doc))}</div>` : '';
          constructors.push(`<li id="${esc_html(ctorId)}"><code>${html}</code>${prose}</li>`);
          if (name !== FACADE) addSearch(ctor.name, 'k', `${ctor.name} :: ${ctf.pretty_scheme(raw)}`, doc ? summarize(doc) : `Constructor of ${ty.name}.`, ctorId, ctorInfo.line ?? item.line ?? 0, mod);
        }
        children.push(`<div class="doc-children"><h4>Constructors</h4><ul>${constructors.join('')}</ul></div>`);
      }
      if (ty.fields?.length) {
        const fields = ty.fields.map((field) => {
          const html = field !== null && typeof field === 'object' && !Array.isArray(field) ? `<span class="tok-variable">${esc_html(field.name)}</span> :: ${ctf.scheme_to_html(field.ty ?? field.scheme ?? '', typeLinks)}` : esc_html(String(field));
          return `<li><code>${html}</code></li>`;
        });
        children.push(`<div class="doc-children"><h4>Fields</h4><ul>${fields.join('')}</ul></div>`);
      }
      const instances = render_instances_drawer(byType[ty.name] ?? [], typeLinks);
      if (instances) children.push(instances);
      typesMd.push(render_entry_block(id, sigHtml, format_body(item), mod, item.line ?? 0, children.join('\n')));
      synopsis.push(synopsisRow(id, ty.name, sigHtml));
      if (name !== FACADE) addSearch(ty.name, 't', plainSig, item.doc ? summarize(item.doc) : '', id, item.line, mod);
    }
    const classes = exp.signatures.filter((sig) => public_class(sig) || sig.methods.some((method) => method.exports?.length));
    for (const sig of classes) {
      const id = alloc_anchor(used, 'class', sig.name), [paramsPlain, paramsHtml] = ctf.format_type_params(sig.params ?? []);
      const plainSig = `signature ${sig.name} ${paramsPlain}`.trimEnd();
      const sigHtml = `<span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">${esc_html(sig.name)}</strong>` + (paramsHtml ? ` ${paramsHtml}` : '');
      const identity = sig.identity ?? `${name}.${sig.name}`, mod = sourceModule(identity), item = info(identity, sig.name, name), methods = [];
      for (const method of sig.methods) {
        if (!method.exports?.length) continue;
        totalMethods++;
        const methodId = alloc_anchor(used, 'method', `${sig.name}-${method.name}`);
        const html = `<strong class="tok-variable">${esc_html(method.name)}</strong> :: ${ctf.scheme_to_html(method.scheme, typeLinks)}`;
        const methodInfo = info(`${identity}.${method.name}`, method.name, mod), line = methodInfo.line || item.line || 0;
        const source = `${STDLIB_BASE}/${esc_html(mod)}/source/` + (line ? `#L${line}` : ''), doc = (methodInfo.doc ?? '').trim();
        const prose = doc ? `<div class="doc-child-prose">${esc_html(summarize(doc))}</div>` : '';
        methods.push(`<li id="${esc_html(methodId)}"><div class="doc-method-row"><code>${html}</code><span class="doc-sig-links"><a href="#${esc_html(methodId)}" title="Permalink">#</a><a href="${source}">Source</a></span></div>${prose}</li>`);
        synopsis.push(synopsisRow(methodId, method.name, html, true));
        if (name !== FACADE) addSearch(method.name, 'm', `${method.name} :: ${ctf.pretty_scheme(method.scheme)}`, doc ? summarize(doc) : `Method of ${sig.name}.`, methodId, line, mod);
      }
      const extra = [];
      if (methods.length) extra.push(`<div class="doc-children"><h4>Methods</h4><ul>${methods.join('')}</ul></div>`);
      const instances = render_instances_drawer(byClass[sig.name] ?? [], typeLinks);
      if (instances) extra.push(instances);
      signaturesMd.push(render_entry_block(id, sigHtml, format_body(item), mod, item.line ?? 0, extra.join('\n')));
      synopsis.splice(synopsis.length - methods.length, 0, synopsisRow(id, sig.name, sigHtml));
      if (name !== FACADE) addSearch(sig.name, 'c', plainSig, item.doc ? summarize(item.doc) : '', id, item.line, mod);
    }
    for (const value of exp.values) {
      totalValues++;
      if (name === FACADE) continue;
      const id = alloc_anchor(used, 'value', value.name), symbol = value.symbol ?? `${name}.${value.name}`, mod = sourceModule(symbol), item = info(symbol, value.name, name);
      const html = `<strong class="doc-decl-name tok-variable">${esc_html(value.name)}</strong> :: ${ctf.scheme_to_html(value.scheme, typeLinks)}`;
      valuesMd.push(render_entry_block(id, html, format_body(item), mod, item.line ?? 0));
      synopsis.push(synopsisRow(id, value.name, html));
      addSearch(value.name, 'v', `${value.name} :: ${ctf.pretty_scheme(value.scheme)}`, item.doc ? summarize(item.doc) : '', id, item.line, mod);
    }
    if (synopsis.length) lines.push(`<details class="doc-synopsis"${synopsis.length <= 18 ? ' open' : ''}><summary>Synopsis (${synopsis.length} declarations)</summary>`, `<ul class="doc-synopsis-list">${synopsis.join('')}</ul>`, '</details>', '');
    if (typesMd.length) lines.push('# Types', '', ...typesMd);
    if (signaturesMd.length) lines.push('# Signatures', '', ...signaturesMd);
    if (name === FACADE && exp.values.length) {
      lines.push('# Re-exported values', '', 'The `prelude` facade re-exports a curated subset of the standard library. Follow the defining module link for documentation, or use [API Search](/packages/search/) to query by type signature. Compiler-installed forms such as `ioWrite` are documented in [compiler vocabulary](../reference/20-compiler-vocabulary.md).', '', '| Value | Signature | Defining module |', '| --- | --- | --- |');
      for (const value of exp.values) {
        const symbol = value.symbol ?? '', home = symbol.includes('.') ? symbol.slice(0, symbol.lastIndexOf('.')) : symbol;
        const link = Object.hasOwn(allSources, home) ? `[${home}](${home}.md#${anchor('value', value.name)})` : `\`${home}\``;
        lines.push(`| \`${markdown_text(value.name)}\` | \`${markdown_text(ctf.pretty_scheme(value.scheme))}\` | ${link} |`);
      }
      lines.push('');
    } else if (valuesMd.length) lines.push('# Values', '', ...valuesMd);
    if (exp.fixities.length) {
      lines.push('# Operator fixities', '', '| Operator | Associativity | Precedence |', '| --- | --- | --- |');
      for (const fixity of exp.fixities) lines.push(`| \`${markdown_text(fixity.op ?? '')}\` | \`${({ left: 'infixl', right: 'infixr', none: 'infix' })[fixity.assoc] ?? 'infix'}\` | \`${fixity.prec ?? 0}\` |`);
      lines.push('');
    }
    if (exp.instances.length) {
      lines.push('# Instances', '', 'Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).', '', '<ul class="doc-module-instances">');
      for (const instance of exp.instances) {
        const short = ctf.short_name(instance.id), id = alloc_anchor(used, 'instance', short), [plain, linked] = ctf.link_instance_target(instance.target, typeLinks);
        const resolution = instance.implicit ? 'Implicit' : 'Explicit', declaration = docById.get(instance.id ?? '');
        const note = declaration?.doc ? `<div class="doc-child-prose">${esc_html(summarize(declaration.doc.markdown))}</div>` : '';
        lines.push(`<li id="${esc_html(id)}"><code>${linked}</code> <span class="doc-inst-meta">${resolution} · <code>${esc_html(instance.id)}</code></span>${note}</li>`);
        if (name !== FACADE) addSearch(short, 'i', plain, declaration?.doc ? summarize(declaration.doc.markdown) : `${resolution} instance in ${name}.`, id, declaration?.source.line ?? 0);
      }
      lines.push('</ul>', '');
    }
    writePage(path.join(OUTPUT, name + '.md'), highlighted_markdown(compiler, lines.join('\n')));
    entries.push({ module: name, family: familyOf(name), description: describe(name), path: path.relative(ROOT, file), sha256: digest(file), imports, types: publicTypes.length, signatures: classes.length, values: exp.values.length, public_methods: exp.signatures.reduce((sum, sig) => sum + sig.methods.filter((method) => method.exports?.length).length, 0), instances: exp.instances.length });
  }
  const stdlib = readPackageManifest();
  const undocumented = [...new Map(failures.map((failure) => [failure.module, failure])).values()].sort((a, b) => (a.module < b.module ? -1 : 1));
  const manifest = { format: 4, package: stdlib.name, version: stdlib.version, stdlib_manifest_sha256: digest(MANIFEST_PATH), search_entry_count: searchEntries.length, modules: entries, undocumented };
  writeFileSync(MANIFEST, asciiJson(manifest, 2) + '\n');
  writeFileSync(SEARCH_INDEX, asciiJson({ schema: 2, package: 'cinch/stdlib', moduleCount: entries.length, typeLinks, entries: searchEntries }) + '\n');
  const widget = `<form class="doc-hoogle-box" action="${SEARCH_URL}" method="get" role="search">\n<label for="lib-index-search">Search by symbol name or type signature</label>\n<div class="doc-hoogle-row">\n<input id="lib-index-search" name="q" type="search" placeholder="e.g. (a -> b) -> List a -> List b, Result e a -> Option a, or +Data.Map" autocomplete="off" />\n<button type="submit">Search API</button>\n</div>\n<div class="doc-hoogle-chips">\n<a href="${SEARCH_URL}?q=%28a+-%3E+b%29+-%3E+List+a+-%3E+List+b">(a -&gt; b) -&gt; List a -&gt; List b</a>\n<a href="${SEARCH_URL}?q=Result+e+a+-%3E+Option+a">Result e a -&gt; Option a</a>\n<a href="${SEARCH_URL}?q=Ord+a+%3D%3E+List+a+-%3E+List+a">Ord a =&gt; List a -&gt; List a</a>\n<a href="${SEARCH_URL}?q=Bytes+-%3E+Result">Bytes -&gt; Result</a>\n<a href="${SEARCH_URL}?q=is%3Aclass">is:class</a>\n</div>\n</form>`;
  const index = ['# Standard library (`cinch/stdlib`)', '', `Standard library API reference extracted from checked \`.cinchif\` compiler interfaces across **${entries.length} modules** and **${searchEntries.length.toLocaleString('en-US')} indexed declarations**. Published under [\`/packages/stdlib/\`](/packages/stdlib/) alongside the [package catalogue](/packages/).`, '', widget, '', '# Using `cinch/stdlib`', '', '- Every module in `cinch/stdlib` resolves directly through the toolchain package manifest (`import data/rational`, `import text/json`, `import crypto/aes`) and checks against its `.cpk` interface closure.', '- The `prelude` facade is implicitly in scope unless a package sets `prelude = "none"` or names a custom prelude in `package.toml`. Compiler-installed special forms live in [compiler vocabulary](../reference/20-compiler-vocabulary.md).', '- Inspect the resolved target surface with `cinch pkg info cinch/stdlib`, or link precompiled package objects via `cinch emit-object` and `--package-object` (see [packages, manifests, and the registry](../reference/29-package-management.md)).', '- A page that a retired dotted name used to own still resolves: `/packages/stdlib/Data.List/` redirects to `/packages/stdlib/data/list/`, and so on for every module the rename moved.', '', '# Module directory', ''];
  for (const group of [FACADE, 'algebra', 'category', 'relation', 'function', 'consensus', 'crypto', 'data', 'text', 'effect', 'engine', 'image', 'meta', 'net', 'store', 'stream', 'prim']) {
    const subset = entries.filter((entry) => familyOf(entry.module) === group);
    if (!subset.length) continue;
    index.push(`## ${group}`, '', '| Module | Exports | Purpose |', '| --- | --- | --- |');
    for (const entry of subset) index.push(`| [${entry.module}](${entry.module}.md) | ${entry.types + entry.values + entry.public_methods} | ${markdown_text(describe(entry.module))} |`);
    index.push('');
  }
  const activePages = new Set(entries.map((entry) => entry.module + '.md'));
  for (const file of filesUnder(OUTPUT, '.md')) {
    const relative = path.relative(OUTPUT, file).split(path.sep).join('/');
    if (relative !== '00-index.md' && !activePages.has(relative)) rmSync(file);
  }
  for (const directory of readdirSync(OUTPUT, { recursive: true })) {
    const full = path.join(OUTPUT, directory);
    if (existsSync(full) && statSync(full).isDirectory() && readdirSync(full).length === 0) rmdirSync(full);
  }
  const activeDownloads = new Set(entries.map((entry) => entry.module + '.cinch'));
  for (const file of filesUnder(downloads, '.cinch')) {
    if (!activeDownloads.has(path.relative(downloads, file).split(path.sep).join('/'))) rmSync(file);
  }
  index.push('# Regeneration and verification', '', 'Every module page is generated from checked `.cinchif` interfaces and source comments, with clickable type links, cross-module instance indices, and line-numbered source views. Regenerate after changing `seed/prelude/` with `node website/scripts/generate-library-reference.mjs --compiler /path/to/cinch` and check for drift with `--check`.', '');
  writeFileSync(path.join(OUTPUT, '00-index.md'), index.join('\n'));
  const redirects = writeRedirects();
  console.log(`Generated ${entries.length} module pages, ${totalValues} value exports, ${totalMethods} public methods, ${searchEntries.length} Hoogle index entries, ${redirects.count} retired routes (${redirects.waiting} waiting on a module that does not check)`);
  if (undocumented.length) {
    console.log(`\n${undocumented.length} modules have no checked interface and no page:`);
    for (const failure of undocumented) console.log(`  ${failure.module}: ${failure.error.split('\n')[0]}`);
  }
}
async function main() {
  const { values } = parseArgs({ options: {
    compiler: { type: 'string' }, interfaces: { type: 'string' }, 'save-interfaces': { type: 'string' }, check: { type: 'boolean' }, 'validate-docs': { type: 'boolean' }, help: { type: 'boolean' },
  } });
  if (values.help) {
    console.log('Usage: node scripts/generate-library-reference.mjs [--compiler PATH] [--interfaces DIR | --save-interfaces DIR] [--check | --validate-docs]');
    return 0;
  }
  function compilerPath() {
    const compiler = values.compiler ?? which('cinch');
    if (!compiler) throw new Error('supply --compiler with a built cinch executable');
    return path.resolve(compiler);
  }
  if (values['validate-docs']) {
    const compiler = compilerPath(), allSources = sources();
    let diagnostics = 0, orphans = 0;
    for (const [name, file] of Object.entries(allSources)) {
      const parsed = doc_json(compiler, file, name, undefined, true);
      for (const item of parsed.diagnostics) { diagnostics++; console.log(`${file}:${item.line}: ${item.code}: ${item.message}`); }
      for (const item of parsed.orphans) { orphans++; console.log(`${file}:${item.line}: orphan ${item.kind} doc: ${[...item.text].slice(0, 80).join('')}`); }
    }
    console.log(`Validated documentation comments in ${Object.keys(allSources).length} module sources: ${diagnostics} diagnostics, ${orphans} orphan docs`);
    return diagnostics || orphans ? 1 : 0;
  }
  if (values.check) {
    const recorded = readJson(MANIFEST), actual = sources();
    // Every module is either documented (a page and a download) or recorded
    // as undocumented with the compiler's reason. A module that moved
    // between the two is drift just like a changed source hash.
    const documented = new Set(recorded.modules.map((entry) => entry.module));
    const undocumented = new Set((recorded.undocumented ?? []).map((entry) => entry.module));
    assert.deepEqual(new Set(Object.keys(actual)), new Set([...documented, ...undocumented]), 'Library source set changed; regenerate reference');
    assert.equal(recorded.stdlib_manifest_sha256, digest(MANIFEST_PATH), 'Stdlib manifest changed; regenerate reference');
    for (const entry of recorded.modules) {
      assert.equal(entry.sha256, digest(actual[entry.module]), `${entry.module}: source changed; regenerate reference`);
      assert(existsSync(path.join(OUTPUT, entry.module + '.md')), `Missing module page: ${entry.module}`);
      assert(existsSync(REDIRECTS) || !recorded.format || recorded.format < 4, 'Missing redirect table: website/src/data/stdlib-redirects.json');
      assert(readFileSync(path.join(SITE, 'public/reference-sources', entry.module + '.cinch')).equals(readFileSync(actual[entry.module])), `Stale source download: ${entry.module}`);
    }
    assert(existsSync(SEARCH_INDEX), 'Missing Hoogle search index: website/public/stdlib-search-index.json');
    console.log(`Standard library (cinch/stdlib) reference matches ${documented.size} documented module sources (${undocumented.size} recorded as undocumented by the compiler), the stdlib manifest, and the Hoogle search index`);
    return 0;
  }
  const compiler = compilerPath();
  let collected;
  try {
    const interfaces = values.interfaces ?? (collected = await collect_interfaces(compiler, values['save-interfaces'])).interfaces;
    generate(interfaces, compiler, collected?.failures ?? []);
  } finally { if (collected) rmSync(collected.work, { recursive: true, force: true }); }
  return 0;
}
if (process.argv[1] === fileURLToPath(import.meta.url)) main().then((code) => { process.exitCode = code; }, (error) => { console.error(error.message); process.exitCode = 1; });
