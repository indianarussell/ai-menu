export const API_BASE = (import.meta.env.VITE_API_URL || '').replace(/\/$/, '')
let declined = false
export async function api(path, { method = 'GET', body, staff = false } = {}) {
  const res = await fetch(`${API_BASE}/api${path}`, {
    method,
    headers: { 'Content-Type': 'application/json', ...(staff && { 'x-counter-key': sessionStorage.getItem('counterKey') || '' }) },
    body: body && JSON.stringify(body),
  })
  if (res.status === 401 && staff && !declined) {
    const key = window.prompt('Enter the counter key')
    if (key) {
      sessionStorage.setItem('counterKey', key)
      return api(path, { method, body, staff })
    }
    declined = true
  }
  const data = await res.json().catch(() => null)
  if (!res.ok || data === null) throw new Error(data?.error || `API not reachable (${res.status}). Is the backend running?`)
  return data
}

export function poll(load, ms) {
  let timer, stopped = false
  const run = async () => {
    await load().catch(console.error)
    if (!stopped) timer = setTimeout(run, ms)
  }
  run()
  return () => { stopped = true; clearTimeout(timer) }
}
