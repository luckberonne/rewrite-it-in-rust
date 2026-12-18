// Builds corpus/ from the test fixtures of npm/node-semver (ISC).
// usage: node gen_corpus.js <path to a node-semver checkout>   (20 cases per file)
const fx = require('path').resolve(process.argv[2], 'test/fixtures') + '/'
const f = (n) => require(fx + n + '.js')
const cases = []
for (const [v] of f('valid-versions')) cases.push(['valid', v])
for (const [v] of f('invalid-versions')) cases.push(['valid', v])
for (const [a, b] of f('comparisons')) cases.push(['cmp', a, b])
for (const [a, b] of f('equality')) cases.push(['cmp', a, b])
for (const [r, v] of f('range-include')) cases.push(['sat', v, r])
for (const [r, v] of f('range-exclude')) cases.push(['sat', v, r])
for (const [r] of f('range-parse')) cases.push(['range', r])
const fs = require('fs')
fs.rmSync('corpus', { recursive: true, force: true }); fs.mkdirSync('corpus')
const clean = (s) => String(s).replace(/[\t\n]/g, ' ')
for (let i = 0; i < cases.length; i += 20) {
  const body = cases.slice(i, i + 20).map((c) => c.map((x, k) => (k ? clean(x) : x)).join('\t')).join('\n') + '\n'
  fs.writeFileSync(`corpus/c${String(i / 20).padStart(3, '0')}.tsv`, body)
}
console.log(cases.length, 'cases in', Math.ceil(cases.length / 20), 'files')
