import { Hono } from 'hono'
import { cors } from 'hono/cors'
import knex from 'knex'
import config from '../knexfile.js'

const db = knex(config)
export const app = new Hono().basePath('/api')
app.use('*', cors({ origin: process.env.CORS_ORIGIN?.split(',') || '*' }))
const round2 = (n) => Math.round((n + Number.EPSILON) * 100) / 100
const STATUSES = ['new', 'preparing', 'ready', 'completed', 'cancelled']
const parse = (row) => JSON.parse(row.data)
const fail = (c, error, code = 400) => c.json({ error }, code)

const staff = async (c, next) => {
  const key = process.env.COUNTER_KEY
  if (!key || c.req.header('x-counter-key') !== key) return fail(c, 'Unauthorized', 401)
  await next()
}

async function priceItems(items, orderId, allowSoldOut) {
  if (!Array.isArray(items) || !items.length || items.length > 50) return null
  const lines = []
  for (const [i, item] of items.entries()) {
    const row = await db('menu').where({ id: String(item.menuItemId || item.id) }).first()
    const quantity = Number(item.quantity)
    if (!row || !Number.isInteger(quantity) || quantity < 1 || quantity > 50) return null
    const dish = parse(row)
    if (!allowSoldOut && dish.available === false) return null
    lines.push({
      lineId: item.lineId || `${orderId}-L${Date.now().toString(36)}-${i}`,
      menuItemId: row.id, name: dish.name, unitPrice: Number(dish.price), quantity,
      note: String(item.note || '').slice(0, 200), lineTotal: round2(dish.price * quantity),
      swappedFrom: item.swappedFrom || null,
    })
  }
  const subtotal = round2(lines.reduce((s, l) => s + l.lineTotal, 0))
  const tax = round2(subtotal * 0.06)
  return { items: lines, subtotal, tax, serviceCharge: 0, total: round2(subtotal + tax) }
}

app.get('/menu', async (c) => c.json((await db('menu').orderBy('position')).map(parse)))

app.put('/menu/:id', staff, async (c) => {
  const id = c.req.param('id')
  const dish = { ...(await c.req.json()), id }
  if (!String(dish.name || '').trim() || !(Number(dish.price) >= 0)) return fail(c, 'Invalid dish')
  const data = JSON.stringify(dish)
  if (await db('menu').where({ id }).first()) await db('menu').where({ id }).update({ data })
  else await db('menu').insert({ id, data, position: -Math.floor(Date.now() / 1000) })
  return c.json(dish)
})

app.delete('/menu/:id', staff, async (c) => {
  await db('menu').where({ id: c.req.param('id') }).del()
  return c.json({ ok: true })
})

app.post('/orders', async (c) => {
  const body = await c.req.json()
  const priced = await priceItems(body.items, 'KH', false)
  if (!priced) return fail(c, 'Some items are unavailable or invalid')
  const token = crypto.randomUUID()
  const order = await db.transaction(async (trx) => {
    const [row] = await trx('orders').insert({ token, data: '{}' }).returning('id')
    const id = row?.id ?? row
    const now = new Date().toISOString()
    const created = {
      orderId: `KH-${103 + id}`, orderNumber: 103 + id, tableNumber: Number(body.tableNumber) || 1,
      ...priced, currency: 'MYR', status: 'new',
      source: body.source === 'AI Waiter Assisted' ? 'AI Waiter Assisted' : 'QR Self-Order',
      createdAt: now, updatedAt: now, posSynced: false,
    }
    await trx('orders').where({ id }).update({ data: JSON.stringify(created) })
    return created
  })
  return c.json({ ...order, token }, 201)
})

// customers can read only the orders whose secret token they hold
app.get('/my-orders', async (c) => {
  const tokens = (c.req.query('t') || '').split(',').filter(Boolean).slice(0, 20)
  return c.json((await db('orders').whereIn('token', tokens).orderBy('id', 'desc')).map(parse))
})

app.get('/orders', staff, async (c) => c.json((await db('orders').orderBy('id', 'desc').limit(200)).map(parse)))

app.patch('/orders/:orderId', staff, async (c) => {
  const id = Number(c.req.param('orderId').replace('KH-', '')) - 103
  const row = Number.isInteger(id) && (await db('orders').where({ id }).first())
  if (!row) return fail(c, 'Order not found', 404)
  const body = await c.req.json()
  const old = parse(row)
  const status = body.status || old.status
  if (!STATUSES.includes(status)) return fail(c, 'Invalid status')
  let next = { ...old, status, updatedAt: new Date().toISOString() }
  if (body.items) {
    const priced = await priceItems(body.items, old.orderId, true)
    if (!priced) return fail(c, 'Invalid items')
    const note = String(body.counterNote || '').trim()
    next = {
      ...next, ...priced, modifiedByCounter: true, counterNote: note,
      overrideHistory: [...(old.overrideHistory || []), { at: next.updatedAt, previousTotal: old.total,
        newTotal: priced.total, summary: body.changeSummary || 'Order adjusted by counter', note }],
    }
  }
  await db('orders').where({ id }).update({ data: JSON.stringify(next) })
  return c.json(next)
})

app.post('/gemini', async (c) => {
  const key = process.env.GEMINI_API_KEY
  if (!key) return c.json({ error: { message: 'API key not valid: not configured' } }, 403)
  const body = await c.req.text()
  if (body.length > 60000) return fail(c, 'Request too large', 413)
  const res = await fetch('https://generativelanguage.googleapis.com/v1beta/models/gemini-3.5-flash-lite:generateContent', {
    method: 'POST', headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key }, body,
  })
  return new Response(await res.text(), { status: res.status, headers: { 'Content-Type': 'application/json' } })
})
