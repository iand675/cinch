import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { DIST, asciiJson, sourceJson, parsePage, resolveLocal } from './website-tools.mjs';
import { tokenize, pretty_scheme, scheme_to_html, extract_instance_heads, format_type_params } from './cinch-type-format.mjs';
import { anchor, summarize, resolve_symbol_links, render_entry_block } from './generate-library-reference.mjs';

test('canonical type schemes preserve binders, kinds, effects, multiplicity and links', () => {
  const scheme = 'forall (r :: Region) (a :: Type). using (io :: Io r) => (Effect.Clock.Duration -> ((Unit ->{Cancel r, IO r} a) %1 ->{Async r, Cancel r, Diverge, IO r} (Effect.Clock.Timeout a)))';
  assert.equal(pretty_scheme(scheme), 'forall (r :: Region) a. using (io :: Io r) => Duration -> (Unit ->{Cancel r, IO r} a) %1 ->{Async r, Cancel r, Diverge, IO r} Timeout a');
  const html = scheme_to_html(scheme, { 'Effect.Clock.Duration': '/duration/', IO: '/io/' });
  assert(html.includes('href="/duration/" title="Effect.Clock.Duration">Duration</a>'));
  assert(html.includes('href="/io/" title="IO">IO</a>'));
  assert(html.includes('<span class="tok-keyword">%1</span>'));
  assert.equal(pretty_scheme('Sigma (n :: Nat). Data.Array.Array n'), 'Sigma (n :: Nat). Array n');
  assert.equal(pretty_scheme('refine (n :: Nat) with (n > 0)'), 'refine (n :: Nat) with (n > 0)');
  assert.deepEqual(extract_instance_heads('Category.Functor.Functor (Data.Core.Result e)'), ['Functor', 'Result']);
  assert.deepEqual(extract_instance_heads('bad syntax =>'), [null, null]);
  assert.deepEqual(format_type_params([{ name: 'a', kind: 'Type' }, { name: 'f', kind: 'Type -> Type' }])[0], 'a (f :: Type -> Type)');
  assert(scheme_to_html('a :: <&', {}).includes('&lt;'));
  assert.equal(tokenize('𝒜.Type α-value')[0].val, '𝒜.Type');
});

test('generator anchors, source links and symbol comments retain their contracts', () => {
  assert.equal(anchor('value', '++'), 'v-op-2b2b');
  assert.equal(anchor('method', 'Eq-=='), 'm-Eq-op-3d3d');
  assert.equal(anchor('value', 'a.b'), 'v-a_2e_b');
  assert.equal(summarize('Read [`values`](symbol:Data.Array.Array). More text.'), 'Read values.');
  assert.equal(resolve_symbol_links('[known](symbol:X) [unknown](symbol:Y)', { X: '/x/' }), '[known](/x/) unknown');
  const block = render_entry_block('v-x', '<b>x</b>', 'Prose.', 'Data.X', 12, '<details>extra</details>');
  assert(block.includes('href="/packages/stdlib/Data.X/source/#L12" title="View source at line 12"'));
  assert(block.includes('\n\nProse.\n\n<details>extra</details>\n'));
});

test('JSON retains recorded Python-compatible source hash inputs', () => {
  assert.equal(sourceJson({ 'β.cinch': '𝄞\n', 'A.cinch': '"' }), '{"A.cinch": "\\\"", "\\u03b2.cinch": "\\ud834\\udd1e\\n"}');
  assert.equal(asciiJson({ message: 'é →' }), '{"message":"\\u00e9 \\u2192"}');
});

test('HTML audits inspect real tags, decode references and ignore raw script markup', () => {
  const directory = mkdtempSync(path.join(os.tmpdir(), 'cinch-website-html-'));
  try {
    const file = path.join(directory, 'index.html');
    writeFileSync(file, '<!doctype html><!-- <a id="fake" href="/fake/"> -->' +
      '<h1 ID="a&amp;b">Caf&eacute; &NotEqualTilde;</h1><a href="../next/?x=1&amp;y=2#caf%C3%A9">next</a>' +
      '<script>const source = \'<a id="fake-script" href="/fake-script/">\';</script>' +
      '<style>.x::after{content:"<a id=wrong>"}</style><p id=a&amp;b>duplicate</p><br id=last />');
    const parsed = parsePage(file);
    assert.deepEqual([...parsed.ids], ['a&b', 'last']);
    assert.deepEqual(parsed.duplicates, ['a&b']);
    assert.deepEqual(parsed.links, ['../next/?x=1&y=2#caf%C3%A9']);
    assert(parsed.text.join('').includes('Café ≂̸'));
    const local = resolveLocal(path.join(DIST, 'packages/stdlib/Data.X/index.html'), '../Data.Y/#a%26b');
    assert.equal(local.target, path.join(DIST, 'packages/stdlib/Data.Y/index.html'));
    assert.equal(local.fragment, 'a&b');
    assert.equal(resolveLocal(file, 'https://example.com/'), null);
    assert.equal(resolveLocal(file, '//example.com/'), null);
  } finally { rmSync(directory, { recursive: true, force: true }); }
});
