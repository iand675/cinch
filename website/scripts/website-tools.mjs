/** Node-standard-library helpers shared by the website's offline tooling. */
import { readFileSync, readdirSync, existsSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import os from 'node:os';

export const SITE = fileURLToPath(new URL('..', import.meta.url));
export const ROOT = path.dirname(SITE);
export const DIST = path.join(SITE, 'dist');
export const readText = (file) => readFileSync(file, 'utf8').replaceAll('\r\n', '\n').replaceAll('\r', '\n');
export const readJson = (file) => JSON.parse(readText(file));
export const sha256 = (data) => createHash('sha256').update(data).digest('hex');
export const digest = (file) => sha256(readFileSync(file));
export function filesUnder(directory, suffix) {
  if (!existsSync(directory)) return [];
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(directory, entry.name);
    return entry.isDirectory() ? filesUnder(file, suffix) : entry.name.endsWith(suffix) ? [file] : [];
  }).sort();
}
export function run(command, args, options = {}) {
  const result = spawnSync(command, args, { encoding: 'utf8', maxBuffer: Number.MAX_SAFE_INTEGER, ...options });
  if (result.error) throw result.error;
  // Match subprocess's negative signal return codes, rather than treating a killed
  // process as a successful null status.
  result.status ??= -(os.constants.signals[result.signal] ?? 1);
  result.stdout = result.stdout.replaceAll('\r\n', '\n').replaceAll('\r', '\n');
  result.stderr = result.stderr.replaceAll('\r\n', '\n').replaceAll('\r', '\n');
  return result;
}
export function which(name) {
  for (const directory of (process.env.PATH ?? '').split(path.delimiter)) {
    const file = path.join(directory, name);
    try { if (statSync(file).isFile() && (statSync(file).mode & 0o111)) return file; } catch {}
  }
  return undefined;
}
export function escapeHtml(text, apostrophes = false) {
  let escaped = String(text).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
  if (apostrophes) escaped = escaped.replaceAll("'", '&#x27;');
  return escaped;
}
export function asciiJson(value, indent) {
  return JSON.stringify(value, null, indent).replace(/[\u007f-\uffff]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`);
}
// The example report hashes retain Python json.dumps(sort_keys=True)'s byte
// representation so previously recorded source identities remain comparable.
export function sourceJson(files) {
  return `{${Object.keys(files).sort().map((key) => `${asciiJson(key)}: ${asciiJson(files[key])}`).join(', ')}}`;
}

let entities;
function unescapeHtml(text) {
  entities ??= readJson(path.join(ROOT, 'tooling/data/html-entities.json')).entities;
  return text.replace(/&(#(?:x[0-9a-f]+|[0-9]+);?|[a-z][a-z0-9]*;?)/gi, (whole, name) => {
    if (name.startsWith('#')) {
      const number = /^#x/i.test(name) ? parseInt(name.slice(2), 16) : parseInt(name.slice(1), 10);
      const controls = { 128: 0x20ac, 130: 0x201a, 131: 0x192, 132: 0x201e, 133: 0x2026, 134: 0x2020, 135: 0x2021, 136: 0x2c6, 137: 0x2030, 138: 0x160, 139: 0x2039, 140: 0x152, 142: 0x17d, 145: 0x2018, 146: 0x2019, 147: 0x201c, 148: 0x201d, 149: 0x2022, 150: 0x2013, 151: 0x2014, 152: 0x2dc, 153: 0x2122, 154: 0x161, 155: 0x203a, 156: 0x153, 158: 0x17e, 159: 0x178 };
      if (!number || number > 0x10ffff || (number >= 0xd800 && number <= 0xdfff)) return '\ufffd';
      if ((number >= 1 && number <= 8) || number === 11 || (number >= 14 && number <= 31) || number === 127 || (number >= 0xfdd0 && number <= 0xfdef) || (number & 0xffff) >= 0xfffe) return '';
      return String.fromCodePoint(controls[number] ?? number);
    }
    // HTMLParser uses html.unescape, including legacy references without ';'.
    for (let length = name.length; length > 0; length--) {
      const value = entities[name.slice(0, length)];
      if (value !== undefined) return value + name.slice(length);
    }
    return whole;
  });
}

/** Extract precisely the HTML surface the audits inspect (not a DOM renderer).
 * Quotes, comments, raw script/style contents and entity references are handled
 * explicitly, so markup inside code or scripts cannot invent links or IDs.
 */
export function parsePage(file) {
  const source = readText(file);
  const page = { ids: new Set(), links: [], duplicates: [], text: [] };
  let position = 0;
  let rawTag;
  while (position < source.length) {
    if (rawTag) {
      const close = new RegExp(`</${rawTag}\\s*>`, 'ig');
      close.lastIndex = position;
      const match = close.exec(source);
      page.text.push(source.slice(position, match ? match.index : source.length));
      position = match ? close.lastIndex : source.length;
      rawTag = undefined;
      continue;
    }
    if (source.startsWith('<!--', position)) {
      const end = source.indexOf('-->', position + 4);
      position = end < 0 ? source.length : end + 3;
      continue;
    }
    if (source[position] !== '<' || !/^<\/?[A-Za-z!?]/.test(source.slice(position, position + 3))) {
      const end = source.indexOf('<', position + 1);
      page.text.push(unescapeHtml(source.slice(position, end < 0 ? source.length : end)));
      position = end < 0 ? source.length : end;
      continue;
    }
    let end = position + 1;
    let quote;
    for (; end < source.length; end++) {
      const ch = source[end];
      if (quote) { if (ch === quote) quote = undefined; }
      else if (ch === '"' || ch === "'") quote = ch;
      else if (ch === '>') break;
    }
    const token = source.slice(position + 1, end);
    position = Math.min(end + 1, source.length);
    const start = /^([A-Za-z][^\s/>]*)/.exec(token);
    if (!start) continue;
    const tag = start[1].toLowerCase();
    const attributes = new Map();
    const attribute = /([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]*)))?/g;
    attribute.lastIndex = start[0].length;
    for (let match; (match = attribute.exec(token));) attributes.set(match[1].toLowerCase(), unescapeHtml(match[2] ?? match[3] ?? match[4] ?? ''));
    if (attributes.has('id')) {
      const id = attributes.get('id');
      if (page.ids.has(id)) page.duplicates.push(id);
      page.ids.add(id);
    }
    if (tag === 'a' && attributes.get('href')) page.links.push(attributes.get('href'));
    if ((tag === 'script' || tag === 'style') && !token.endsWith('/')) rawTag = tag;
  }
  return page;
}
export function resolveLocal(file, href) {
  if (/^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith('//')) return null;
  const base = '/' + path.relative(DIST, file).split(path.sep).join('/').replace(/index\.html$/, '');
  const url = new URL(href, `https://cinch.invalid${base}`);
  let target = path.join(DIST, decodeURIComponent(url.pathname));
  if (url.pathname.endsWith('/') || !path.extname(target) || (existsSync(target) && statSync(target).isDirectory())) target = path.join(target, 'index.html');
  return { target, fragment: decodeURIComponent(url.hash.slice(1)) };
}
