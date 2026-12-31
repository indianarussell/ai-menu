import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  // The bundle budget reads which file belongs to which screen.
  build: { manifest: true },
  server: {
    port: 5173,
    proxy: { '/api': process.env.API_TARGET || 'http://localhost:3001' },
  },
  test: { include: ['src/**/*.test.ts'] },
});
