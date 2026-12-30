#!/usr/bin/env node
// Proves the B0 deployment: health, live streams that outlast the platform's
// 300-second limit by reconnecting, and events that cross server instances.
//
//   node scripts/staging-check.mjs https://your-staging-site.vercel.app
//
// Options: --seconds 330   --streams 4   --ping-every 3
//          --ping-url URL  send pings to another deployment on the same Redis
//
// Needs Node 22. No packages.

import { parseArgs } from 'node:util';

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    seconds: { type: 'string', default: '330' },
    streams: { type: 'string', default: '4' },
    'ping-every': { type: 'string', default: '3' },
    'ping-url': { type: 'string' },
  },
});
const base = positionals[0]?.replace(/\/$/, '');
if (!base) {
  console.error('Usage: node scripts/staging-check.mjs https://your-staging-site');
  process.exit(2);
}
const pingBase = (values['ping-url'] ?? base).replace(/\/$/, '');
const runMs = Number(values.seconds) * 1000;
const streamCount = Number(values.streams);
const pingEveryMs = Number(values['ping-every']) * 1000;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const startedAt = Date.now();
const deadline = startedAt + runMs;
const done = new AbortController();

const instances = new Set();
const closed = []; // { seconds, clean }
const refused = [];
const pings = new Map(); // eventId -> { sentAt, instanceId, expected:Set, seen:Map }
let pingFailures = 0;

/** One screen: keeps a stream open and reconnects the way a browser does. */
async function screen(id, state) {
  while (Date.now() < deadline) {
    const openedAt = Date.now();
    let clean = false;
    try {
      const response = await fetch(`${base}/api/staging/stream`, {
        headers: { accept: 'text/event-stream' },
        signal: done.signal,
      });
      if (!response.ok) {
        refused.push(response.status);
        await sleep(2000);
        continue;
      }
      const decoder = new TextDecoder();
      let buffer = '';
      for await (const chunk of response.body) {
        buffer += decoder.decode(chunk, { stream: true });
        let end;
        while ((end = buffer.indexOf('\n\n')) !== -1) {
          const block = buffer.slice(0, end);
          buffer = buffer.slice(end + 2);
          const name = /^event: ?(.*)$/m.exec(block)?.[1];
          const data = /^data: ?(.*)$/m.exec(block)?.[1];
          if (name === 'hello') {
            state.instanceId = JSON.parse(data).instanceId;
            instances.add(state.instanceId);
            state.connected = true;
          } else if (name === 'update') {
            pings.get(JSON.parse(data).id)?.seen.set(id, Date.now());
            state.early.set(JSON.parse(data).id, Date.now());
          } else if (name === 'bye') {
            clean = true;
          }
        }
      }
    } catch (error) {
      if (done.signal.aborted) return;
      state.lastError = error.message;
    }
    state.connected = false;
    state.drops += 1;
    closed.push({ seconds: (Date.now() - openedAt) / 1000, clean });
    await sleep(1000);
  }
}

const ready = await fetch(`${base}/api/health/ready`).catch((e) => ({ ok: false, statusText: e.message }));
const readyBody = ready.json ? await ready.json().catch(() => null) : null;
console.log(`Health: ${ready.ok ? 'ready' : `NOT READY (${ready.status ?? ready.statusText})`}`);
if (readyBody) {
  console.log(`  database ${readyBody.database.kind}: ${readyBody.database.connected} (${readyBody.database.latencyMs} ms)`);
  console.log(`  event bus ${readyBody.eventBus.kind}: ${readyBody.eventBus.connected} (${readyBody.eventBus.latencyMs} ms)`);
}
if (!ready.ok) process.exit(1);

const states = Array.from({ length: streamCount }, () => ({
  connected: false, instanceId: null, drops: 0, early: new Map(),
}));
const screens = states.map((state, id) => screen(id, state));
await sleep(3000);

let nextProgress = Date.now() + 60_000;
while (Date.now() < deadline - 3000) {
  const expected = states.map((s, id) => [id, s]).filter(([, s]) => s.connected);
  const dropsBefore = expected.map(([, s]) => s.drops);
  const sentAt = Date.now();
  try {
    const response = await fetch(`${pingBase}/api/staging/ping`, { method: 'POST' });
    if (!response.ok) throw new Error(String(response.status));
    const { eventId, instanceId } = await response.json();
    instances.add(instanceId);
    const seen = new Map();
    // The update can arrive before the reply to the ping does.
    states.forEach((s, id) => s.early.has(eventId) && seen.set(id, s.early.get(eventId)));
    pings.set(eventId, { sentAt, instanceId, expected, dropsBefore, seen });
  } catch {
    pingFailures += 1;
  }
  if (Date.now() > nextProgress) {
    console.log(`  ${Math.round((Date.now() - startedAt) / 1000)} s: ${pings.size} pings, ${closed.length} stream(s) closed so far`);
    nextProgress += 60_000;
  }
  await sleep(pingEveryMs);
}
await sleep(2000);

const latencies = [];
let missed = 0;
let crossed = 0;
for (const ping of pings.values()) {
  ping.expected.forEach(([id, state], i) => {
    const arrived = ping.seen.get(id);
    if (arrived) {
      latencies.push(arrived - ping.sentAt);
      if (state.instanceId !== ping.instanceId) crossed += 1;
    } else if (state.drops === ping.dropsBefore[i]) {
      missed += 1; // The stream stayed open and still didn't get it.
    }
  });
}
done.abort();
await Promise.allSettled(screens);

latencies.sort((a, b) => a - b);
const at = (p) => latencies[Math.min(latencies.length - 1, Math.floor(latencies.length * p))] ?? NaN;
const unclean = closed.filter((c) => !c.clean);
const longest = Math.max(0, ...closed.map((c) => c.seconds));

console.log(`\nPings: ${pings.size} sent, ${pingFailures} failed`);
console.log(`Delivery: ${latencies.length} arrivals, ${missed} missed, p50 ${at(0.5)} ms, p95 ${at(0.95)} ms`);
console.log(`Streams: ${closed.length} closed, ${unclean.length} not cleanly, longest ${longest.toFixed(0)} s, refused ${refused.length}`);
console.log(`Server instances seen: ${instances.size}. Deliveries between two instances: ${crossed}`);

const checks = [
  ['every event arrived on every open stream', latencies.length > 0 && missed === 0 && pingFailures === 0],
  ['95% of events arrived within 1 second', at(0.95) <= 1000],
  ['streams closed cleanly and reconnected', closed.length >= streamCount && unclean.length === 0 && refused.length === 0],
  ['an event crossed between instances', crossed > 0],
];
console.log('');
for (const [name, ok] of checks) console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}`);
if (crossed === 0) {
  console.log('\nOnly one instance answered. Use --ping-url with a second deployment that shares the same Redis.');
}
process.exit(checks.every(([, ok]) => ok) ? 0 : 1);
