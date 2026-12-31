/**
 * Checks BACKEND_URL, the one setting that says where the API runs. The browser
 * never sees it: whatever serves the pages passes `/api` on to this address, so
 * cookies work and CORS never applies.
 */
export function backendUrl(raw: string | undefined): string {
  const example = 'Example: https://api.example.com';
  const text = raw?.trim();
  if (!text) throw new Error(`BACKEND_URL is not set. ${example}`);
  if (!/^https?:\/\//.test(text) || !URL.canParse(text)) {
    throw new Error(`BACKEND_URL must be a full address, not "${text}". ${example}`);
  }
  const url = new URL(text);
  if (url.pathname !== '/' || url.search || url.hash || url.username) {
    throw new Error(`BACKEND_URL must stop after the domain, without /api. ${example}`);
  }
  return url.origin;
}
