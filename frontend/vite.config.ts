import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { loadEnv } from 'vite';
import { defineConfig } from 'vitest/config';
import { backendUrl } from './config/backendUrl';

export default defineConfig(({ mode }) => {
  // Reads .env as well as the terminal. The terminal wins.
  const env = loadEnv(mode, import.meta.dirname, ['BACKEND_URL', 'VITE_API_URL']);
  if (env.VITE_API_URL) {
    console.warn('VITE_API_URL does nothing any more. Set BACKEND_URL instead.');
  }
  // For `npm run dev` and `npm run preview`. The built files don't contain it.
  const proxy = { '/api': backendUrl(env.BACKEND_URL || 'http://localhost:3001') };
  return {
    plugins: [react(), tailwindcss()],
    // The bundle budget reads which file belongs to which screen.
    build: { manifest: true },
    server: { port: 5173, proxy },
    preview: { proxy },
    test: { include: ['src/**/*.test.ts', 'config/**/*.test.ts'] },
  };
});
