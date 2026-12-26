// Astra's own lyrics service, with the prototype's storage: imported lyrics and offsets are
// kept in localStorage, and what was found is remembered until the application closes.
import { LyricsService, type LyricsServiceLibraryApi } from '../src/main/services/lyrics'
import { LRCLIB_OFFICIAL_BASE_URL, type LyricsFormat, type LyricsStatus, type LyricsTrackQuery } from '../src/types/lyrics'

const SETTINGS_KEY = 'tauri-lyrics-settings'
const OVERRIDES_KEY = 'tauri-lyrics-overrides'
const MAX_REMEMBERED = 200

type Override = NonNullable<ReturnType<LyricsServiceLibraryApi['getLyricsTrackOverride']>>
type CacheEntry = NonNullable<ReturnType<LyricsServiceLibraryApi['getLyricsCache']>>

const read = <T>(key: string, fallback: T): T => {
  try {
    return { ...fallback, ...JSON.parse(localStorage.getItem(key) ?? '{}') }
  } catch {
    return fallback
  }
}
const overrides = read<Record<string, Override>>(OVERRIDES_KEY, {})
const remembered = new Map<string, CacheEntry>()

function updateOverrides(paths: string[], change: Partial<Override>): number {
  for (const path of paths) {
    const next: Override = {
      format: 'plain', plainLyrics: null, syncedLyrics: null, syncedLines: [], syncOffsetMs: 0,
      ...(overrides[path] as Override | undefined), ...change, trackPath: path, updatedAt: Date.now()
    }
    if (next.plainLyrics || next.syncedLyrics || next.syncedLines.length || next.syncOffsetMs) overrides[path] = next
    else delete overrides[path]
  }
  localStorage.setItem(OVERRIDES_KEY, JSON.stringify(overrides))
  return paths.length
}

const libraryApi: LyricsServiceLibraryApi = {
  getLyricsTrackOverride: (path) => overrides[path] ?? null,
  upsertLyricsTrackManual: async (paths, lyrics) => updateOverrides(paths, lyrics as Partial<Override>),
  clearLyricsTrackManual: async (paths) => updateOverrides(
    paths.filter((path) => overrides[path]),
    { format: 'plain', plainLyrics: null, syncedLyrics: null, syncedLines: [] }
  ),
  setLyricsTrackSyncOffset: async (paths, syncOffsetMs) => updateOverrides(paths, { syncOffsetMs }),
  getLyricsCache: (path, signature) => {
    const entry = remembered.get(path)
    return entry?.metadataSignature === signature ? entry : null
  },
  upsertLyricsCache: async (entry) => {
    remembered.delete(entry.trackPath)
    remembered.set(entry.trackPath, { format: 'lrc', updatedAt: Date.now(), ...entry } as CacheEntry)
    if (remembered.size > MAX_REMEMBERED) remembered.delete(remembered.keys().next().value!)
  }
}

const settings = read(SETTINGS_KEY, { enabled: false, lrclibBaseUrl: LRCLIB_OFFICIAL_BASE_URL })
const statusListeners = new Set<(status: LyricsStatus) => void>()
const service = new LyricsService({
  ...settings,
  appVersion: 'tauri-prototype',
  libraryApi,
  onStatusChange: (status) => { for (const listener of statusListeners) listener(status) }
})

function apply(enabled: boolean, baseUrl: string): LyricsStatus {
  const status = service.applyConfig(enabled, baseUrl)
  localStorage.setItem(SETTINGS_KEY, JSON.stringify({ enabled: status.enabled, lrclibBaseUrl: status.lrclibBaseUrl }))
  return status
}

export const lyricsApi = {
  getStatus: async () => service.getStatus(),
  setEnabled: async (enabled: boolean) => apply(enabled, service.getStatus().lrclibBaseUrl),
  setLrclibBaseUrl: async (baseUrl: string) => apply(service.getStatus().enabled, baseUrl),
  resetToDefaults: async () => {
    remembered.clear()
    return apply(false, LRCLIB_OFFICIAL_BASE_URL)
  },
  getForTrack: (query: LyricsTrackQuery) => service.getForTrack(query),
  refreshForTrack: (query: LyricsTrackQuery) => service.getForTrack(query, { forceRefresh: true }),
  getTrackOverride: async (path: string) => service.getTrackOverride(path),
  importManualLyrics: (paths: string[], text: string, format?: LyricsFormat) => service.importManualLyrics(paths, text, format),
  clearManualLyrics: (paths: string[]) => service.clearManualLyrics(paths),
  setTrackOffset: (paths: string[], offsetMs: number) => service.setTrackOffset(paths, offsetMs),
  onStatus: (callback: (status: LyricsStatus) => void) => {
    statusListeners.add(callback)
    return () => { statusListeners.delete(callback) }
  }
}
