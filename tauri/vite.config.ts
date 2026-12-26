import { resolve } from 'node:path'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

const root = resolve(import.meta.dirname, '../src/renderer')

// Builds the unmodified Astra renderer. The only addition is bridge.ts, loaded first,
// which provides the window.electronAPI / window.nativeAudioAPI that Electron's preload
// normally exposes.
export default defineConfig({
  root,
  base: './',
  plugins: [
    react(),
    {
      name: 'astra-tauri-bridge',
      transformIndexHtml: {
        order: 'pre',
        handler: (html) => html.replace(
          '<script type="module" src="./main.tsx"></script>',
          `<script type="module" src="/@fs${resolve(import.meta.dirname, 'entry.ts')}"></script>`
        )
      }
    }
  ],
  server: { port: 5199, strictPort: true, fs: { allow: [resolve(root, '../..')] } },
  build: { outDir: resolve(import.meta.dirname, 'dist'), emptyOutDir: true, target: 'es2022' }
})
