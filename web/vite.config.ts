import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
export default defineConfig({
  base: '/ui/app/',
  plugins: [react()],
  build: { outDir: '../ui/app', emptyOutDir: true },
});
