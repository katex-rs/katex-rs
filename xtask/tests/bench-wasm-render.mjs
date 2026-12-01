// node xtask/tests/bench-wasm-render.mjs A.js B.js [--extras] [--preflight] [--output results.json]
// A/B can be the KaTeX dist bundle or wasm-bindgen --target web glue with its adjacent *_bg.wasm.
// Pin Node externally for single-core comparisons; startup and initialization are not timed.
import {readFileSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {cpus} from 'node:os';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {parseArgs} from 'node:util';
import {normalizeMarkup} from './normalize-markup.mjs';

const {values, positionals} = parseArgs({allowPositionals: true, options: {
    extras: {type: 'boolean'}, preflight: {type: 'boolean'}, output: {type: 'string'},
}});
if (positionals.length !== 2) throw new Error('Expected two engine module paths: A.js B.js');

async function load(path) {
    const module = await import(pathToFileURL(resolve(path)).href);
    if (module.initSync) {
        module.initSync({module: readFileSync(resolve(path).replace(/\.m?js$/, '_bg.wasm'))});
        return module;
    }
    return module.default ?? module;
}
const engines = {A: await load(positionals[0]), B: await load(positionals[1])};
const requireKatex = createRequire(new URL('../../KaTeX/package.json', import.meta.url));
const corpus = requireKatex('js-yaml').load(readFileSync(new URL('../../KaTeX/test/screenshotter/ss_data.yaml', import.meta.url), 'utf8'));
const standard = ['AccentsText', 'ArrayMode', 'GroupMacros', 'MathBb', 'SqrtRoot', 'StretchyAccent', 'Units'];

function make(name, tex, displayMode = false, macros = {}) {
    const options = () => ({output: 'htmlAndMathml', strict: 'ignore', displayMode, macros: {...macros}});
    return {name, tex, options: {A: options(), B: options()}};
}
const cases = standard.map(name => {
    const c = corpus[name];
    return make(name, c.tex ?? c, !!c.display, c.macros);
});
if (values.extras) {
    let nested = 'x+y'.repeat(16);
    for (let i = 0; i < 8; i++) nested = String.raw`\frac{${nested}}{2}`;
    cases.push(make('short-frac', String.raw`\frac{x}{2}`), make('nested-frac', nested));
}
const meta = cases.map(c => {
    const a = engines.A.renderToString(c.tex, c.options.A), b = engines.B.renderToString(c.tex, c.options.B);
    const normalizedMatch = normalizeMarkup(a) === normalizeMarkup(b);
    if (!normalizedMatch) throw new Error(`Output mismatch for ${c.name}`);
    return {name: c.name, kind: standard.includes(c.name) ? 'screenshotter' : 'synthetic', normalizedMatch, rawMatch: a === b};
});

let last;
function run(v, c, n) {
    const render = engines[v].renderToString, opt = c.options[v];
    let result;
    const start = process.hrtime.bigint(), cpu = process.cpuUsage();
    for (let i = 0; i < n; i++) result = render(c.tex, opt);
    const used = process.cpuUsage(cpu), ns = Number(process.hrtime.bigint() - start);
    last = result;
    return {wallNs: ns, userUs: used.user, systemUs: used.system};
}
const batches = [];
if (!values.preflight) {
    for (const [i, c] of cases.entries()) {
        const per = {};
        for (const v of ['A', 'B']) {
            let n = 1, elapsed = 0;
            while (elapsed < 350e6) {
                const {wallNs} = run(v, c, n);
                elapsed += wallNs;
                per[v] = wallNs / n;
                n = Math.max(1, Math.min(n * 2, Math.round(120e6 / per[v])));
            }
        }
        c.iters = Math.max(1, Math.round(Math.min(250e6 / Math.max(per.A, per.B), 110e6 / Math.min(per.A, per.B))));
        meta[i].iters = c.iters;
    }
    for (let epoch = 0; epoch < 4; epoch++) {
        const seq = epoch % 2 === 0 ? cases : [...cases].reverse();
        for (const [i, c] of seq.entries()) {
            const order = (epoch + i) % 2 === 0 ? 'ABBA' : 'BAAB';
            for (const version of order) batches.push({epoch, case: c.name, version, iters: c.iters, ...run(version, c, c.iters)});
        }
    }
}
const output = JSON.stringify({
    engines: {A: resolve(positionals[0]), B: resolve(positionals[1])}, node: process.version, pid: process.pid,
    execPath: process.execPath, v8: process.versions.v8, cpu: cpus()[0].model,
    options: {output: 'htmlAndMathml', strict: 'ignore', displayMode: 'per fixture', macros: 'per fixture (separate objects)'},
    cases: meta, batches,
}, null, 2) + '\n';
if (values.output) writeFileSync(values.output, output);
else process.stdout.write(output);
