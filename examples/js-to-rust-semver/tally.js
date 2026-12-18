// usage: node tally.js '<new command with {}>' [corpus dir] [match|differ]
// Per-case divergence table. `match` exits 1 on any difference, `differ` exits 1 if there is none.
const { execSync } = require('child_process'); const fs = require('fs')
const DIR = process.argv[3] || 'corpus'; const EXPECT = process.argv[4]; const newCmd = process.argv[2]; const stat = {}; const ex = {}
for (const f of fs.readdirSync(DIR).sort()) {
  const p = DIR + '/' + f
  const o = execSync(`node old/cli.js ${p}`).toString().trimEnd().split('\n')
  const n = execSync(newCmd.replace('{}', p)).toString().trimEnd().split('\n')
  o.forEach((l, i) => {
    const op = l.split('\t')[0]; const s = (stat[op] ??= { total: 0, differ: 0 })
    s.total++
    if (l !== n[i]) { s.differ++; (ex[op] ??= []).push([l, n[i]]) }
  })
}
let T = 0, D = 0
for (const [op, s] of Object.entries(stat)) { T += s.total; D += s.differ; console.log(op.padEnd(6), `${s.differ}/${s.total} differ`) }
console.log('TOTAL ', `${D}/${T} differ (${(100 * D / T).toFixed(0)}%)`)
if (process.env.EXAMPLES_JSON) fs.writeFileSync(process.env.EXAMPLES_JSON, JSON.stringify(ex))
if ((EXPECT === 'match' && D > 0) || (EXPECT === 'differ' && D === 0)) process.exit(1)
