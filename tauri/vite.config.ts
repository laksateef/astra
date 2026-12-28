import { resolve } from 'node:path'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

const nodeModules = resolve(import.meta.dirname, 'lyricsNode.ts')
const root = resolve(import.meta.dirname, '../src/renderer')

// Builds the unmodified Astra renderer. The only addition is bridge.ts, loaded first,
// which provides the window.electronAPI / window.nativeAudioAPI that Electron's preload
// normally exposes. The bridge runs Astra's lyrics service, whose Node imports go to
// lyricsNode.ts.
export default defineConfig({
  root,
  base: './',
  plugins: [
    react(),
    {
      name: 'astra-tauri-bridge',
      enforce: 'pre',
      resolveId: (source, importer) =>
        importer?.endsWith('/main/services/lyrics.ts') && ['crypto', 'music-metadata', './library', './lyricsSidecar'].includes(source)
          ? nodeModules
          : null,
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
