import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: { '@pos': new URL('../frontend/src', import.meta.url).pathname },
    // One copy of each, also for the files of the main app.
    dedupe: ['react', 'react-dom', 'lucide-react', 'zustand'],
  },
  server: { port: 5180, strictPort: true, fs: { allow: ['..'] } },
  build: { target: 'es2022' },
  clearScreen: false,
});
