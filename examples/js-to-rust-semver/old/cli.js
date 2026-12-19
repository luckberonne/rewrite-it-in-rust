// Reference program: node-semver behind a line protocol shared with the Rust ports.
// Each input line is TAB separated: op, args...   One output line per input line.
const semver = require(process.env.NODE_SEMVER || 'semver')
const fs = require('fs')
const out = []
for (const line of fs.readFileSync(process.argv[2], 'utf8').split('\n')) {
  if (line === '') continue
  const [op, a, b] = line.split('\t')
  let r
  try {
    switch (op) {
      case 'valid': r = semver.valid(a); break
      case 'cmp': r = semver.compare(a, b); break
      case 'sat': r = semver.satisfies(a, b); break
      case 'range': r = semver.validRange(a); break
      default: r = 'unknown-op'
    }
  } catch (e) { r = 'error' }
  out.push(`${op}\t${JSON.stringify(a)}\t${JSON.stringify(b ?? null)}\t=> ${r === null ? 'null' : r}`)
}
console.log(out.join('\n'))
