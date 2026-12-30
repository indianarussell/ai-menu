import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    // Port 3000 is the old backend. Use API_TARGET=http://localhost:3001 for the Rust one.
    proxy: { '/api': process.env.API_TARGET || 'http://localhost:3000' },
    port: 5173,
    open: false,
  },
});
