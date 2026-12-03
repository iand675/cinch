/** Pretty-print and hyperlink canonical .cinchif schemes without losing their
 * fully-qualified identities. Unknown syntax remains escaped and readable.
 */
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { escapeHtml } from './website-tools.mjs';
const escape = (text) => escapeHtml(text, true);
export const short_name = (name) => name.slice(name.lastIndexOf('.') + 1);
const alpha = (ch) => ch !== undefined && /\p{L}/u.test(ch);
const alnum = (ch) => ch !== undefined && /[\p{L}\p{N}]/u.test(ch);
const upper = (ch) => ch !== undefined && /\p{Lu}/u.test(ch);
export function tokenize(text) {
  const chars = [...text];
  const slice = (start, end) => chars.slice(start, end).join('');
  const starts = (token, index) => slice(index, index + token.length) === token;
  const out = [];
  const push = (kind, val = kind) => out.push({ kind, val });
  let i = 0;
  while (i < chars.length) {
    const ch = chars[i];
    if (/\s/u.test(ch)) { i++; continue; }
    if ('(),.'.includes(ch)) { push(ch); i++; continue; }
    if (starts('::', i) || starts('=>', i)) { push(slice(i, i + 2)); i += 2; continue; }
    if (starts('->', i)) {
      i += 2;
      if (chars[i] === '{') {
        const start = ++i;
        let depth = 1;
        while (i < chars.length && depth > 0) {
          if (chars[i] === '{') depth++; else if (chars[i] === '}') depth--;
          i++;
        }
        push('->eff', slice(start, depth === 0 ? i - 1 : i).trim());
      } else push('->');
      continue;
    }
    if (ch === '%') {
      const start = i++;
      while (i < chars.length && (alnum(chars[i]) || chars[i] === '_')) i++;
      push('mult', slice(start, i));
      continue;
    }
    if (ch === '{' || ch === '[') {
      const start = i++, close = ch === '{' ? '}' : ']';
      let depth = 1;
      while (i < chars.length && depth > 0) {
        if (chars[i] === ch) depth++; else if (chars[i] === close) depth--;
        i++;
      }
      push('other', slice(start, i));
      continue;
    }
    if (alpha(ch) || ch === '_') {
      const start = i++, startsUpper = upper(ch);
      while (i < chars.length) {
        const c = chars[i];
        if (alnum(c) || "_'".includes(c)) i++;
        else if (c === '-' && (alnum(chars[i + 1]) || chars[i + 1] === '_')) i++;
        else if (startsUpper && c === '.' && (alpha(chars[i + 1]) || chars[i + 1] === '_')) i++;
        else break;
      }
      const word = slice(start, i);
      push(['forall', 'using', 'Sigma', 'refine', 'with'].includes(word) ? word : 'ident', word);
      continue;
    }
    if (/\p{N}/u.test(ch)) {
      const start = i;
      while (i < chars.length && (alnum(chars[i]) || chars[i] === '_')) i++;
      push('num', slice(start, i));
      continue;
    }
    const start = i++;
    while (i < chars.length && !/\s/u.test(chars[i]) && !'(),.{}[]'.includes(chars[i]) && !alnum(chars[i]) && chars[i] !== '_') {
      if (['->', '=>', '::'].some((token) => starts(token, i))) break;
      i++;
    }
    push('other', slice(start, i));
  }
  return out;
}
function joinRaw(parts) {
  return parts.map((part, index) => (index > 0 && parts[index - 1] !== '(' && ![')', ',', '.'].includes(part) ? ' ' : '') + part).join('');
}
class Parser {
  constructor(tokens) { this.tokens = tokens; this.pos = 0; }
  peek(offset = 0) { return this.tokens[this.pos + offset]; }
  kind(kind, offset = 0) { return this.peek(offset)?.kind === kind; }
  next() { return this.tokens[this.pos++]; }
  parse() {
    const result = this.type();
    return result && this.pos === this.tokens.length ? result : null;
  }
  type() {
    switch (this.peek()?.kind) {
      case undefined: return null;
      case 'forall': return this.forall();
      case 'using': return this.using();
      case 'Sigma': return this.sigma();
      case 'refine': return this.refine();
      default: return this.arrow();
    }
  }
  forall() {
    this.next();
    const binders = [];
    while (this.peek()) {
      const p = this.peek();
      if (p.kind === '.') { this.next(); break; }
      if (p.kind === '(') {
        const save = this.pos;
        this.next();
        const first = this.next();
        if (first?.kind === 'ident' && this.kind('::')) {
          this.next();
          const kind = this.type();
          if (kind && this.kind(')')) { this.next(); binders.push([first.val, kind]); continue; }
        }
        this.pos = save;
        break;
      }
      if (p.kind === 'ident') { this.next(); binders.push([p.val, null]); continue; }
      break;
    }
    const body = this.type();
    return body ? (binders.length ? ['forall', binders, body] : body) : null;
  }
  using() {
    this.next();
    const constraints = [];
    if (this.kind('(')) {
      this.next();
      while (this.peek() && !this.kind(')')) {
        let binder = null;
        if (this.kind('ident') && this.kind('::', 1)) { binder = this.next().val; this.next(); }
        const ty = this.type();
        if (!ty) break;
        constraints.push([binder, ty]);
        if (this.kind(',')) this.next(); else break;
      }
      if (this.kind(')')) this.next();
    }
    if (this.kind('=>')) this.next();
    const body = this.type();
    return body ? (constraints.length ? ['qual', constraints, body] : body) : null;
  }
  sigma() {
    this.next();
    let name = '_', ty = ['con', 'Type'];
    if (this.kind('(')) {
      this.next();
      const token = this.next();
      if (token?.kind === 'ident') name = token.val;
      if (this.kind('::')) { this.next(); ty = this.type() || ty; }
      if (this.kind(')')) this.next();
    }
    if (this.kind('.')) this.next();
    const body = this.type();
    return body ? ['sigma', name, ty, body] : null;
  }
  refine() {
    this.next();
    let binder = 'x', carrier = ['var', 'a'];
    if (this.kind('(')) {
      this.next();
      const token = this.next();
      if (token?.kind === 'ident') binder = token.val;
      if (this.kind('::')) { this.next(); carrier = this.type() || carrier; }
      if (this.kind(')')) this.next();
    }
    if (this.kind('with')) this.next();
    const parts = [];
    let depth = 0;
    while (this.peek()) {
      if (depth === 0 && [')', ','].includes(this.peek().kind)) break;
      const token = this.next();
      if (token.kind === '(') depth++;
      else if (token.kind === ')') depth = Math.max(0, depth - 1);
      parts.push(token.kind === '->eff' ? `->{${token.val}}` : token.val);
    }
    return ['refine', binder, carrier, joinRaw(parts)];
  }
  arrow() {
    if (this.kind('(') && this.kind('ident', 1) && this.kind('::', 2)) {
      const save = this.pos;
      this.next();
      const name = this.next();
      this.next();
      const from = this.type();
      if (from && this.kind(')')) {
        this.next();
        const mult = this.kind('mult') ? this.next().val : null;
        const arrow = this.peek();
        if (arrow && ['->', '->eff'].includes(arrow.kind)) {
          this.next();
          const to = this.type();
          if (to) return ['arrow', name.val, mult, arrow.kind === '->eff' ? arrow.val : null, from, to];
        }
      }
      this.pos = save;
    }
    const lhs = this.app();
    if (!lhs) return null;
    if (this.kind('=>')) {
      this.next();
      const body = this.type();
      if (!body) return null;
      return ['qual', (lhs[0] === 'tuple' ? lhs[1] : [lhs]).map((ty) => [null, ty]), body];
    }
    const mult = this.kind('mult') ? this.next().val : null;
    const arrow = this.peek();
    if (arrow && ['->', '->eff'].includes(arrow.kind)) {
      this.next();
      const rhs = this.type();
      return rhs ? ['arrow', null, mult, arrow.kind === '->eff' ? arrow.val : null, lhs, rhs] : null;
    }
    return lhs;
  }
  app() {
    const items = [];
    for (let atom; (atom = this.atom());) items.push(atom);
    return items.length === 0 ? null : items.length === 1 ? items[0] : ['app', items];
  }
  atom() {
    const p = this.peek();
    if (!p) return null;
    if (p.kind === '(') {
      this.next();
      if (this.kind(')')) { this.next(); return ['con', 'Unit']; }
      const first = this.type();
      if (!first) return null;
      if (this.kind(',')) {
        const elements = [first];
        while (this.kind(',')) {
          this.next();
          const next = this.type();
          if (!next) return null;
          elements.push(next);
        }
        if (this.kind(')')) this.next();
        return ['tuple', elements];
      }
      if (this.kind(')')) this.next();
      return first;
    }
    if (p.kind === 'ident') { this.next(); return [upper([...p.val][0]) ? 'con' : 'var', p.val]; }
    if (p.kind === 'num' || p.kind === 'other') { this.next(); return ['raw', p.val]; }
    return null;
  }
}
function needsParens(node, context) {
  if (context === 'arrow_lhs') return ['forall', 'qual', 'arrow', 'sigma', 'refine'].includes(node[0]);
  if (context === 'app_arg') return ['forall', 'qual', 'arrow', 'sigma', 'refine', 'app'].includes(node[0]);
  return false;
}
function linkCon(fullName, links, shorten = true) {
  const display = shorten ? short_name(fullName) : fullName;
  const href = (Object.hasOwn(links, fullName) ? links[fullName] : undefined) || (Object.hasOwn(links, display) ? links[display] : undefined);
  return href ? `<a class="doc-type-link tok-constructor" href="${escape(href)}" title="${escape(fullName)}">${escape(display)}</a>` : `<span class="tok-constructor">${escape(display)}</span>`;
}
const linkCaps = (text, links, shorten = true) => escape(text).replace(/\b[A-Z][A-Za-z0-9_.]*\b/g, (word) => linkCon(word, links, shorten));
function format(node, links, context, shorten, html) {
  const plain = (text) => html ? escape(text) : text;
  const keyword = (text) => html ? `<span class="tok-keyword">${escape(text)}</span>` : text;
  const variable = (text) => html ? `<span class="tok-variable">${escape(text)}</span>` : text;
  const operator = (text) => html ? `<span class="tok-operator">${escape(text)}</span>` : text;
  const fmt = (child, ctx = 'top') => format(child, links, ctx, shorten, html);
  let inner;
  switch (node[0]) {
    case 'forall': {
      const binders = node[1].map(([name, kind]) => kind && !(kind[0] === 'con' && kind[1] === 'Type') ? `(${variable(name)} :: ${fmt(kind)})` : variable(name));
      inner = `${keyword('forall')} ${binders.join(' ')}. ${fmt(node[2])}`;
      break;
    }
    case 'qual': {
      const rendered = node[1].map(([binder, type]) => binder ? `${variable(binder)} :: ${fmt(type)}` : fmt(type));
      const named = node[1].some(([binder]) => binder !== null);
      const constraints = named ? `${keyword('using')} (${rendered.join(', ')})` : rendered.length === 1 ? rendered[0] : `(${rendered.join(', ')})`;
      inner = `${constraints} ${operator('=>')} ${fmt(node[2])}`;
      break;
    }
    case 'arrow': {
      const [, name, mult, effect, lhs, rhs] = node;
      const from = name ? `(${variable(name)} :: ${fmt(lhs)})` : fmt(lhs, 'arrow_lhs');
      const arrow = effect !== null ? `${operator('->')}{${html ? linkCaps(effect, links) : effect}}` : operator('->');
      inner = `${from}${mult ? ` ${keyword(mult)}` : ''} ${arrow} ${fmt(rhs)}`;
      break;
    }
    case 'sigma': inner = `${keyword('Sigma')} (${variable(node[1])} :: ${fmt(node[2])}). ${fmt(node[3])}`; break;
    case 'refine': inner = `${keyword('refine')} (${variable(node[1])} :: ${fmt(node[2])}) ${keyword('with')} ${html ? linkCaps(node[3], links) : node[3]}`; break;
    case 'tuple': inner = `(${node[1].map((element) => fmt(element)).join(', ')})`; break;
    case 'app': inner = node[1].map((element, index) => fmt(element, index === 0 && element[0] === 'app' ? 'top' : 'app_arg')).join(' '); break;
    case 'con': inner = html ? linkCon(node[1], links, shorten) : shorten ? short_name(node[1]) : node[1]; break;
    case 'var': inner = variable(node[1]); break;
    default: inner = plain(node[1]);
  }
  return needsParens(node, context) ? `(${inner})` : inner;
}
export const format_plain = (node, context = 'top', shorten = true) => format(node, {}, context, shorten, false);
export const format_html = (node, links, context = 'top', shorten = true) => format(node, links, context, shorten, true);
export function parse_type(scheme) {
  const tokens = tokenize(scheme.trim());
  return tokens.length ? new Parser(tokens).parse() : null;
}
export function pretty_scheme(scheme, shorten = true) {
  const ast = parse_type(scheme);
  return ast ? format_plain(ast, 'top', shorten) : scheme.trim();
}
export function scheme_to_html(scheme, links, shorten = true) {
  const ast = parse_type(scheme);
  return ast ? format_html(ast, links, 'top', shorten) : linkCaps(scheme.trim(), links, shorten);
}
export function format_type_params(params) {
  const plain = [], html = [];
  for (const parameter of params || []) {
    if (parameter !== null && typeof parameter === 'object' && !Array.isArray(parameter)) {
      const name = parameter.name ?? '', kind = parameter.kind ?? 'Type';
      if (kind && kind !== 'Type') {
        plain.push(`(${name} :: ${kind})`);
        html.push(`(<span class="tok-variable">${escape(name)}</span> :: <span class="tok-constructor">${escape(kind)}</span>)`);
      } else { plain.push(name); html.push(`<span class="tok-variable">${escape(name)}</span>`); }
    } else { plain.push(String(parameter)); html.push(`<span class="tok-variable">${escape(String(parameter))}</span>`); }
  }
  return [plain.join(' '), html.join(' ')];
}
export function link_instance_target(target, links) {
  const ast = parse_type(target);
  return ast ? [format_plain(ast), format_html(ast, links)] : [target.replace(/\b(?:[A-Z][A-Za-z0-9_]*\.)+([A-Z][A-Za-z0-9_]*)\b/g, '$1'), linkCaps(target, links)];
}
export function extract_instance_heads(target) {
  const ast = parse_type(target);
  if (!ast) {
    const caps = target.match(/\b[A-Z][A-Za-z0-9_.]*\b/g) || [];
    return [caps.length ? short_name(caps[0]) : null, caps.length >= 2 ? short_name(caps[1]) : null];
  }
  function head(node) {
    if (node[0] === 'con') return short_name(node[1]);
    if (node[0] === 'app' && node[1].length) return head(node[1][0]);
    return null;
  }
  if (ast[0] === 'app' && ast[1].length >= 2) return [head(ast[1][0]), head(ast[1][1])];
  if (ast[0] === 'con') return [short_name(ast[1]), null];
  return [null, null];
}
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const s1 = 'forall (e :: Type) (a :: Type) (b :: Type). ((e -> b) -> ((a -> b) -> ((Data.Core.Result e a) -> b)))';
  assert.equal(pretty_scheme(s1), 'forall e a b. (e -> b) -> (a -> b) -> Result e a -> b');
  const s2 = 'forall (r :: Region) (a :: Type). using (io :: Io r) => (Effect.Clock.Duration -> ((Unit ->{Cancel r, IO r} a) %1 ->{Async r, Cancel r, Diverge, IO r} (Effect.Clock.Timeout a)))';
  assert.equal(pretty_scheme(s2), 'forall (r :: Region) a. using (io :: Io r) => Duration -> (Unit ->{Cancel r, IO r} a) %1 ->{Async r, Cancel r, Diverge, IO r} Timeout a');
  const s3 = 'forall (t :: Type -> Type) (f :: Type -> Type) (a :: Type) (b :: Type). using (dict :: Category.Traversable.Traversable t, app :: Category.Applicative.Applicative f) => ((a -> (f b)) -> ((t a) -> (f (t b))))';
  assert.equal(pretty_scheme(s3), 'forall (t :: Type -> Type) (f :: Type -> Type) a b. using (dict :: Traversable t, app :: Applicative f) => (a -> f b) -> t a -> f (t b)');
  assert.deepEqual(extract_instance_heads('Category.Functor.Functor (Data.Core.Result e)'), ['Functor', 'Result']);
  console.log('cinch-type-format.mjs self-tests passed');
}
