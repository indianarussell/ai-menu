// Fails when the JavaScript a diner downloads grows past the limit, or when
// staff screens slip into it. Run after `npm run build`.

import { readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';

const LIMIT_KB = 127;
const GUEST = ['index.html', 'src/features/guest-menu/MenuPage.tsx'];
/** Words that only staff code contains. */
const STAFF_ONLY = ['/staff/sign-in', '/admin/settings', '/menu/photos'];

const manifest = JSON.parse(readFileSync('dist/.vite/manifest.json', 'utf8'));

/** A screen's file and everything it always loads with it. */
const files = new Set();
function follow(key) {
  const chunk = manifest[key];
  if (!chunk) throw new Error(`${key} is not in the build`);
  if (files.has(chunk.file)) return;
  files.add(chunk.file);
  chunk.imports?.forEach(follow);
}
GUEST.forEach(follow);

const problems = [];
let total = 0;
for (const file of files) {
  const code = readFileSync(`dist/${file}`);
  const size = gzipSync(code).length / 1000;
  total += size;
  console.log(`${file}  ${size.toFixed(1)} kB gzip`);
  // The router has to name the settings address, so the entry file may.
  for (const word of STAFF_ONLY) {
    const allowed = file === manifest['index.html'].file && word === '/admin/settings';
    if (!allowed && code.includes(word)) problems.push(`${file} contains staff code (${word})`);
  }
}
console.log(`Guest JavaScript: ${total.toFixed(1)} kB gzip (limit ${LIMIT_KB} kB)`);
if (total > LIMIT_KB) problems.push('Over the limit.');
if (problems.length > 0) {
  console.error(problems.join('\n'));
  process.exit(1);
}
