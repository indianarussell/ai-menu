// Fails when the JavaScript a diner downloads grows past the limit.
// Run after `npm run build`.

import { readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';

// B0 only holds the line: today every visitor downloads one bundle with the
// staff screens in it. B1 splits the routes, and this limit drops with it.
const LIMIT_KB = 129;

const html = readFileSync('dist/index.html', 'utf8');
// The entry script and everything the page preloads with it.
const files = [...html.matchAll(/(?:src|href)="(\/assets\/[^"]+\.js)"/g)].map((m) => m[1]);
if (files.length === 0) {
  console.error('No scripts found in dist/index.html. Run `npm run build` first.');
  process.exit(1);
}

let total = 0;
for (const file of files) {
  const size = gzipSync(readFileSync(`dist${file}`)).length / 1000;
  total += size;
  console.log(`${file}  ${size.toFixed(1)} kB gzip`);
}
console.log(`Guest JavaScript: ${total.toFixed(1)} kB gzip (limit ${LIMIT_KB} kB)`);
if (total > LIMIT_KB) {
  console.error('Over the limit.');
  process.exit(1);
}
