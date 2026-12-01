// Requires: wasm-pack build crates/wasm-binding --target web --no-opt --dev
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
import test from 'node:test';
import {initSync, renderToString} from '../../crates/wasm-binding/pkg/katex.js';

initSync({module: readFileSync(new URL('../../crates/wasm-binding/pkg/katex_bg.wasm', import.meta.url))});
const {cases} = JSON.parse(readFileSync(new URL('../../crates/katex/tests/fixtures/upstream.json', import.meta.url), 'utf8'));

// Attribute and CSS declaration order are insignificant; preserve all content.
function normalize(markup) {
  return markup.replace(/<([a-zA-Z0-9]+)([^>]*)>/g, (_, tag, attrs) => {
    const attributes = [...attrs.matchAll(/([^\s"'=<>]+)\s*=\s*"([^"]*)"/g)].map(([, key, value]) => {
      if (key === 'style') {
        const trailing = value.trimEnd().endsWith(';');
        value = value.split(';').map(s => s.trim()).filter(Boolean).sort().join(';') + (trailing ? ';' : '');
      }
      return [key, value];
    }).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
    return `<${tag}${attributes.map(([key, value]) => ` ${key}="${value}"`).join('')}${attrs.trimEnd().endsWith('/') ? '/' : ''}>`;
  });
}

for (const {expression, output, displayMode, expected} of cases) {
  test(`${output}, display=${displayMode}: ${expression}`, () => {
    assert.equal(normalize(renderToString(expression, {output, displayMode, strict: 'ignore', trust: true})), normalize(expected));
  });
}

test('options ignore inherited values and getters, including shadowed hasOwnProperty', () => {
  const defaults = renderToString('x');
  const prototype = {displayMode: true, output: 'html', trust: true};
  Object.defineProperty(prototype, 'strict', {get() { throw new Error('inherited getter invoked'); }});
  const options = Object.create(prototype);
  options.hasOwnProperty = null;
  assert.equal(normalize(renderToString('x', options)), normalize(defaults));
  const own = Object.assign(Object.create(null), {output: 'mathml', displayMode: true});
  assert.equal(normalize(renderToString('x', own)), normalize(renderToString('x', {output: 'mathml', displayMode: true})));
});

test('strict callback receives a Unicode token and UTF-16 source offsets', () => {
  const input = '𝑥+漢';
  const calls = [];
  const html = renderToString(input, {strict(code, message, token) {
    if (code === 'unicodeTextInMathMode') calls.push({message, token});
    return false;
  }});
  assert.equal(html, renderToString(input, {strict: 'ignore'}));
  assert.equal(calls.length, 1);
  const {message, token} = calls[0];
  assert.match(message, /漢/);
  assert.equal(token.text, '漢');
  assert.deepEqual([token.loc.start, token.loc.end, token.loc.lexer.input], [3, 4, input]);
});

test('strict reporting rethrows the original JS value, even when a parse error would render', () => {
  const input = 'x% comment';
  const failure = new Error('report callback');
  for (const throwOnError of [false, true]) {
    assert.throws(() => renderToString(input, {throwOnError, strict(code) {
      assert.equal(code, 'commentAtEnd');
      // A nested render has its own callback and pending exception slot.
      assert.equal(renderToString(input, {strict: () => false}), renderToString(input, {strict: false}));
      throw failure;
    }}), err => err === failure);
  }
  assert.equal(renderToString(input, {strict: () => 'ignore'}), renderToString(input, {strict: false}));
});

test('a thrown strict predicate selects strict layout rather than escaping', () => {
  const input = 'a\\\\b';
  const expected = renderToString(input, {displayMode: true, strict: true});
  assert.notEqual(expected, renderToString(input, {displayMode: true, strict: false}));
  const seen = [];
  assert.equal(renderToString(input, {displayMode: true, strict(code, _message, token) {
    seen.push([code, token]);
    throw new Error('choose LaTeX layout');
  }}), expected);
  assert.deepEqual(seen, [['newLineInDisplayMode', undefined]]);
});

test('an undefined strict result uses the same console.warn as warn mode', t => {
  const warnings = t.mock.method(console, 'warn', () => {});
  const input = 'x% comment';
  const expected = renderToString(input, {strict: 'warn'});
  assert.equal(renderToString(input, {strict: () => undefined}), expected);
  assert.equal(warnings.mock.callCount(), 2);
  assert.deepEqual(warnings.mock.calls[0].arguments, warnings.mock.calls[1].arguments);
  assert.match(warnings.mock.calls[0].arguments[0], /\[commentAtEnd\]/);
});

test('command and font diagnostics without an upstream token pass undefined', () => {
  const seen = [];
  renderToString(String.raw`\htmlClass{x}{y}+\origof+\'{a}`, {
    trust: true, strict(code, _msg, token) {
      seen.push([code, token]);
      return false;
    },
  });
  assert.deepEqual(seen, [['htmlExtension', undefined], ['mathVsTextAccents', undefined], ['symbolNotInFont', undefined]]);
});

test('each render reads current own settings and macro values', () => {
  const macros = {'\\m': 'x'};
  const opts = {output: 'MaThMl', strict: 'IgNoRe', macros};
  assert.match(renderToString('\\m', opts), /<mi>x<\/mi>/);
  macros['\\m'] = 'y';
  Object.defineProperty(opts, 'output', {get() { return 'html'; }});
  assert.equal(renderToString('\\m', opts), renderToString('y', {output: 'html'}));
});
