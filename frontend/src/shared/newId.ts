/**
 * A random name nobody else has. `crypto.randomUUID` would do, but browsers
 * hide it on plain http, which is how a phone opens a developer's computer.
 */
export const newId = () =>
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) =>
    byte.toString(16).padStart(2, '0'),
  ).join('');
