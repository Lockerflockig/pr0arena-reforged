import { fileURLToPath, URL } from 'node:url'

import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import vueDevTools from 'vite-plugin-vue-devtools'

// https://vite.dev/config/
export default defineConfig({
  plugins: [vue(), vueDevTools()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  server: {
    // Wie im Docker-Image: /ws geht an das Backend → gleiche Origin
    proxy: {
      // VITE_BACKEND_URL: anderes Backend, z.B. für die Ende-zu-Ende-Tests (e2e/)
      '/ws': { target: process.env.VITE_BACKEND_URL ?? 'ws://localhost:8080', ws: true },
      // Live-Daten des Backends (Patchnotes, Kartenlayouts, Assets)
      '/live': { target: (process.env.VITE_BACKEND_URL ?? 'ws://localhost:8080').replace(/^ws/, 'http') },
      // Kartenbilder eigener Konten
      '/cards': { target: (process.env.VITE_BACKEND_URL ?? 'ws://localhost:8080').replace(/^ws/, 'http') },
      // eigene Profilbilder
      '/avatars': { target: (process.env.VITE_BACKEND_URL ?? 'ws://localhost:8080').replace(/^ws/, 'http') },
    },
  },
})
