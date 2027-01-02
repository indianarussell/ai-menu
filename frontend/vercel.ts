import { deploymentEnv, routes, type VercelConfig } from '@vercel/config/v1';
import { backendUrl } from './config/backendUrl';

// Vercel validates this file before project environment variables are
// available, so the destination must not be built from process.env: there it
// comes out empty and schema validation fails with `rewrites[0]` missing
// `destination`. deploymentEnv() leaves a $BACKEND_URL placeholder instead,
// which Vercel's routing layer fills in per deployment.
// When the variable is present (real builds), still check it here so a
// malformed or non-https address stops the build with a clear message.
const raw = process.env.BACKEND_URL?.trim();
if (raw) {
  const backend = backendUrl(raw);
  if (!backend.startsWith('https://')) {
    throw new Error(`On Vercel, BACKEND_URL must start with https://, not "${backend}"`);
  }
}

export const config: VercelConfig = {
  bunVersion: '1.x',
  rewrites: [
    routes.rewrite('/api/(.*)', `${deploymentEnv('BACKEND_URL')}/api/$1`),
    routes.rewrite('/((?!api/).*)', '/index.html'),
  ],
};
