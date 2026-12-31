import { backendUrl } from './config/backendUrl';

// Vercel runs this file at each build. A missing or wrong BACKEND_URL stops the
// build here, instead of giving a site whose menu never loads.
const backend = backendUrl(process.env.BACKEND_URL);
if (!backend.startsWith('https://')) {
  throw new Error(`On Vercel, BACKEND_URL must start with https://, not "${backend}"`);
}

export const config = {
  bunVersion: '1.x',
  rewrites: [
    { source: '/api/(.*)', destination: `${backend}/api/$1` },
    { source: '/((?!api/).*)', destination: '/index.html' },
  ],
};
