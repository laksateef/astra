// Stands in for the Node modules that Astra's lyrics service imports (see vite.config.ts),
// so that the service itself runs unmodified in the interface. Files are read in Rust.
import { parseLyricsText } from '../src/main/services/lyricsParsing'
import type { LyricsFormat, LyricsLookupResult } from '../src/types/lyrics'

const { invoke } = (window as unknown as {
  __TAURI__: { core: { invoke: <T>(command: string, args: Record<string, unknown>) => Promise<T> } }
}).__TAURI__.core

/** `crypto`: the service only builds a cache key with it, so the text itself does the job. */
export function createHash() {
  let text = ''
  return { update: (part: string) => { text += part }, digest: () => text }
}

/** `music-metadata`: only the lyrics tags are needed. */
export async function parseFile(path: string) {
  const texts = await invoke<string[]>('lyrics_tags', { path })
  return { native: { tags: texts.map((value) => ({ id: 'LYRICS', value })) }, common: {} }
}

/** `./lyricsSidecar`: a .xlrc or .lrc file beside the track. */
export async function lookupSidecarLyrics(path: string): Promise<Extract<LyricsLookupResult, { status: 'hit' }> | null> {
  const files = await invoke<Partial<Record<LyricsFormat, string>>>('lyrics_sidecar', { path })
  for (const format of ['xlrc', 'lrc'] as const) {
    const lyrics = files[format] ? parseLyricsText(files[format], format, format) : null
    if (lyrics) return { status: 'hit', lyrics, cached: false }
  }
  return null
}
