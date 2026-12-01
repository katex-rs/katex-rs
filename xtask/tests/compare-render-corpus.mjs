// Run after building the pinned KaTeX and perf_corpus for both Rust revisions:
// node xtask/tests/compare-render-corpus.mjs BEFORE AFTER [--explain]
import {execFileSync} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {resolve} from 'node:path';
import {parseArgs} from 'node:util';

const {positionals, values} = parseArgs({allowPositionals: true, options: {explain: {type: 'boolean'}}});
if (positionals.length !== 2) throw new Error('Usage: compare-render-corpus.mjs BEFORE AFTER [--explain]');
const requireKatex = createRequire(new URL('../../KaTeX/package.json', import.meta.url));
const katex = requireKatex('./dist/katex.js');
const read = name => readFileSync(new URL(name, import.meta.url), 'utf8');
const screenshotter = requireKatex('js-yaml').load(read('../../KaTeX/test/screenshotter/ss_data.yaml'));
const cases = Object.entries(screenshotter).map(([name, c]) => typeof c === 'string'
    ? {name, expression: c}
    : {name, expression: c.tex, displayMode: !!c.display, macros: c.macros})
    .filter(c => typeof c.expression === 'string')
    .concat(JSON.parse(read('./render-corpus-extra.json')));

// Compare generated markup modulo attribute order and style declaration order;
// not a general-purpose DOM or CSS equivalence check. Errors compare as text.
function canonical(result) {
    if (result.html === undefined) return {kind: 'error', text: result.error};
    const text = result.html.replace(/style="([^"]*)"/g, (_, style) => {
        const declarations = style.split(';').map(s => s.trim()).filter(Boolean).sort();
        return `style="${declarations.join(';')}${style.trimEnd().endsWith(';') ? ';' : ''}"`;
    }).replace(/<([a-zA-Z0-9]+)([^>]*)>/g, (_, tag, attributes) => {
        const attrs = [...attributes.matchAll(/([^\s"'=<>]+)\s*=\s*"([^"]*)"/g)]
            .map(m => [m[1], m[2]]).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
        return `<${tag}${attrs.map(([k, v]) => ` ${k}="${v}"`).join('')}${attributes.trimEnd().endsWith('/') ? '/' : ''}>`;
    });
    return {kind: 'markup', text};
}

function reference(c) {
    try {
        return canonical({html: katex.renderToString(c.expression, {
            displayMode: !!c.displayMode, trust: true, strict: 'ignore', macros: {...c.macros},
        })});
    } catch (error) {
        return canonical({error: error.message});
    }
}

function witness(native, js) {
    let at = 0;
    while (at < native.text.length && native.text[at] === js.text[at]) at++;
    const excerpt = r => ({kind: r.kind, text: r.text.slice(Math.max(0, at - 45), at + 110)});
    return {at, native: excerpt(native), reference: excerpt(js)};
}

const input = JSON.stringify(cases);
const [before, after] = positionals.map(binary => {
    const rows = JSON.parse(execFileSync(resolve(binary), {
        input, encoding: 'utf8', maxBuffer: 128 * 1024 * 1024,
    }));
    return new Map(rows.map(row => [row.input.name, canonical(row.result)]));
});
let matchedBefore = 0, matchedAfter = 0;
const gained = [], lost = [], remaining = [], differences = [];
for (const c of cases) {
    const js = reference(c), old = before.get(c.name), current = after.get(c.name);
    const matches = r => r.kind === js.kind && r.text === js.text;
    const was = matches(old), now = matches(current);
    if (was) matchedBefore++;
    if (now) matchedAfter++;
    if (!was && now) gained.push(c.name);
    if (was && !now) lost.push(c.name);
    if (!now) remaining.push(c.name);
    if (values.explain && (!was || !now)) {
        differences.push({name: c.name, ...(!was && {before: witness(old, js)}),
            ...(!now && {after: witness(current, js)})});
    }
}
console.log(JSON.stringify({katex: katex.version, cases: cases.length, matchedBefore, matchedAfter,
    gained, lost, remaining, ...(values.explain && {differences})}, null, 2));
process.exitCode = lost.length ? 1 : 0;
