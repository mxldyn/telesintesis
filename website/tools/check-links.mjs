// Revisa que cada enlace e imagen interna del sitio exista:
// `node tools/check-links.mjs` (no hace falta el servidor andando).
import { build } from '../server.js'

const app = build()
const seen = new Map()
const queue = ['/']
let bad = 0
while (queue.length) {
  const url = queue.shift()
  const path = url.split('#')[0]
  if (seen.has(path)) continue
  const res = await app.inject({ method: 'GET', url: path })
  seen.set(path, res.statusCode)
  if (res.statusCode !== 200) continue
  if (!String(res.headers['content-type']).includes('text/html')) continue
  const ids = new Set([...res.body.matchAll(/ id="([^"]+)"/g)].map((m) => m[1]))
  for (const m of res.body.matchAll(/(?:href|src|poster)="([^"]+)"/g)) {
    const to = m[1]
    if (to.startsWith('#')) {
      if (to.length > 1 && !ids.has(decodeURIComponent(to.slice(1)))) (bad++, console.log(`${path}: no existe el ancla ${to}`))
      continue
    }
    if (!to.startsWith('/')) continue
    const target = to.split('#')[0]
    if (!seen.has(target)) {
      const r = await app.inject({ method: 'GET', url: target })
      if (r.statusCode !== 200) (bad++, console.log(`${path}: ${to} → ${r.statusCode}`))
      if (r.statusCode === 200 && String(r.headers['content-type']).includes('text/html')) queue.push(target)
      else seen.set(target, r.statusCode)
    } else if (seen.get(target) !== 200) (bad++, console.log(`${path}: ${to} → ${seen.get(target)}`))
  }
}
console.log(`${seen.size} direcciones revisadas, ${bad} rotas`)
await app.close()
process.exit(bad ? 1 : 0)
