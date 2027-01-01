// Fails when the JavaScript a diner downloads grows past the limit, or when
// staff screens slip into it. Run after `npm run build`.

import { readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';

const LIMIT_KB = 127;
const GUEST = ['index.html', 'src/features/guest-menu/MenuPage.tsx'];
/** Loaded right after the menu has appeared. Reported, and checked for staff code. */
const LATER = [
  'src/features/ai-waiter/AiWaiterDrawer.tsx',
  'src/features/basket/CartDrawer.tsx',
  'src/features/basket/CustomizeItemSheet.tsx',
  'src/features/guest-menu/BillSheet.tsx',
];
/** Words that only staff code contains. */
const STAFF_ONLY = ['/staff/sign-in', '/admin/settings', '/menu/photos', '/admin/tables', '/kitchen/tickets', '/shifts/current', '/admin/reports'];
const ROUTES = ['/admin/settings', '/admin/tables', '/admin/reports'];

const manifest = JSON.parse(readFileSync('dist/.vite/manifest.json', 'utf8'));

/** A screen's file and everything it always loads with it. */
const files = new Set();
function follow(key) {
  // A page that another file also uses is listed under its name instead.
  const name = key.split('/').at(-1).replace('.tsx', '');
  const chunk = manifest[key] ?? Object.values(manifest).find((other) => other.name === name);
  if (!chunk) throw new Error(`${key} is not in the build`);
  if (files.has(chunk.file)) return;
  files.add(chunk.file);
  chunk.imports?.forEach(follow);
}
GUEST.forEach(follow);
const first = files.size;
LATER.forEach(follow);

const problems = [];
let total = 0;
let later = 0;
for (const [index, file] of [...files].entries()) {
  const code = readFileSync(`dist/${file}`);
  const size = gzipSync(code).length / 1000;
  if (index < first) total += size;
  else later += size;
  console.log(`${file}  ${size.toFixed(1)} kB gzip${index < first ? '' : ', after the menu'}`);
  // The router has to name the staff addresses, so the entry file may.
  for (const word of STAFF_ONLY) {
    const allowed = file === manifest['index.html'].file && ROUTES.includes(word);
    if (!allowed && code.includes(word)) problems.push(`${file} contains staff code (${word})`);
  }
}
console.log(`Guest JavaScript: ${total.toFixed(1)} kB gzip (limit ${LIMIT_KB} kB)`);
console.log(`Loaded after the menu: ${later.toFixed(1)} kB gzip`);
if (total > LIMIT_KB) problems.push('Over the limit.');
if (problems.length > 0) {
  console.error(problems.join('\n'));
  process.exit(1);
}
