import { afterEach, expect, test, vi } from 'vitest';
import { backendUrl } from './backendUrl';

test('tidies a good address', () => {
  expect(backendUrl(' https://api.example.com/ ')).toBe('https://api.example.com');
  expect(backendUrl('http://10.0.0.5:3001')).toBe('http://10.0.0.5:3001');
});

test('names the mistake', () => {
  expect(() => backendUrl(undefined)).toThrow('not set');
  expect(() => backendUrl('  ')).toThrow('not set');
  expect(() => backendUrl('api.example.com')).toThrow('full address');
  expect(() => backendUrl('localhost:3001')).toThrow('full address');
  expect(() => backendUrl('https://api.example.com/api')).toThrow('without /api');
});

afterEach(() => {
  vi.unstubAllEnvs();
  vi.resetModules();
});

test('Vercel sends /api to the backend and every other page to the app', async () => {
  vi.stubEnv('BACKEND_URL', 'https://api.example.com/');
  const { config } = await import('../vercel');
  // $BACKEND_URL is filled in by Vercel's routing layer per deployment, so
  // the config stays valid even where no environment variables are present.
  expect(config.rewrites).toEqual([
    { source: '/api/(.*)', destination: '$BACKEND_URL/api/$1', env: ['BACKEND_URL'] },
    { source: '/((?!api/).*)', destination: '/index.html' },
  ]);
});

test('a Vercel build stops on an unsafe address, but not on a missing one', async () => {
  vi.stubEnv('BACKEND_URL', '');
  await expect(import('../vercel')).resolves.toBeDefined();
  vi.resetModules();
  vi.stubEnv('BACKEND_URL', 'http://localhost:3001');
  await expect(import('../vercel')).rejects.toThrow('https://');
});
