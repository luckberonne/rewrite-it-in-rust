// Grammar-based generator: composes versions and ranges from the pieces that
// node-semver's regexes care about. Deterministic (seeded).
let s = Number(process.argv[3] || 1) >>> 0
const rnd = () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 2 ** 32
const pick = (a) => a[Math.floor(rnd() * a.length)]
const chance = (p) => rnd() < p
const MILD = process.argv[5] === 'mild'
const num = () => MILD ? pick(['0','0','1','1','1','2','2','3']) : pick(['0', '0', '1', '1', '2', '3', '9', '10', '99', '9007199254740990', '9007199254740991', '9007199254740992', '01', '007', '1'.repeat(30)])
const part = () => MILD ? pick([num(), num(), num(), 'x']) : pick([num(), num(), num(), 'x', 'X', '*'])
const ws = () => MILD ? pick(['', '', '', ' ']) : pick(['', '', ' ', '  ', '\t', ' ', ' ', '﻿', '\u0085', '\n'])
const preId = () => MILD ? pick(['alpha','beta','0','1','2','rc']) : pick(['alpha', 'beta', '0', '1', '2', '10', '00', '01', 'x', '-', 'a-b', '9007199254740991', '9007199254740992', '1'.repeat(25), '0a', 'Z'])
const pre = () => '-' + Array.from({ length: 1 + Math.floor(rnd() * 3) }, preId).join('.')
const build = () => '+' + Array.from({ length: 1 + Math.floor(rnd() * 2) }, () => pick(MILD ? ['b','1','sha'] : ['b', '1', 'sha', '001', 'a-b', ''])).join('.')
const version = () => (chance(MILD ? 0.05 : 0.15) ? pick(['v', '=', 'v ', '= ', ' ']) : '') + [num(), num(), num()].join('.') + (chance(0.35) ? pre() : '') + (chance(0.2) ? build() : '')
const partial = () => {
  const n = 1 + Math.floor(rnd() * 3)
  let t = Array.from({ length: n }, part).join('.')
  if (n === 3 && chance(0.3)) t += pre()
  if (n === 3 && chance(0.1)) t += build()
  return (chance(0.1) ? 'v' : '') + t
}
const op = () => MILD ? pick(['', '=', '<', '<=', '>', '>=', '~', '~>', '^', '^']) : pick(['', '', '=', '<', '<=', '>', '>=', '~', '~>', '^', '^', '!', '=>', '=<', '>>'])
const comp = () => op() + ws() + (chance(0.6) ? partial() : version())
const set = () => {
  if (chance(0.15)) return partial() + pick([' - ', '  -  ', ' -', '- ', '\t-\t']) + partial()
  return Array.from({ length: 1 + Math.floor(rnd() * 3) }, comp).join(pick([' ', ' ', '  ', '\t']))
}
const range = () => ws() + Array.from({ length: 1 + Math.floor(rnd() * 3) }, set).join(pick([' || ', '||', ' ||', '|| '])) + ws()
const lines = []
const N = Number(process.argv[2] || 3000)
for (let i = 0; i < N; i++) {
  const k = rnd()
  if (k < 0.35) lines.push(['range', range()])
  else if (k < 0.75) lines.push(['sat', chance(0.7) ? version() : partial(), range()])
  else if (k < 0.9) lines.push(['cmp', version(), version()])
  else lines.push(['valid', version()])
}
const fs = require('fs'); const dir = process.argv[4] || 'corpus_gen'
fs.rmSync(dir, { recursive: true, force: true }); fs.mkdirSync(dir)
const clean = (x) => x.replace(/[\t\n]/g, ' ') // tabs/newlines are protocol separators
for (let i = 0; i < lines.length; i += 50) {
  fs.writeFileSync(`${dir}/g${String(i / 50).padStart(4, '0')}.tsv`, lines.slice(i, i + 50).map((l) => l.map((x, j) => (j ? clean(x) : x)).join('\t')).join('\n') + '\n')
}
console.log(lines.length, 'generated')
