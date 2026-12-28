// Stands in for Electron's preload: provides the window.electronAPI and
// window.nativeAudioAPI that the React interface expects, backed by the Rust core.
// Anything the prototype does not implement rejects with an explicit message.
import type {
  NativeAudioCapabilities,
  NativeAudioEvent,
  NativeAudioOutputStatus,
  NativeAudioPlaybackSnapshot,
  NativeAudioTrackLoadResult
} from '../src/types/nativeAudio'
import type { DbTrack, LibraryTrackPage } from '../src/preload/index'
import { STATIC_TRACK_WAVEFORM_RESULT_VERSION, type StaticTrackWaveformResult } from '../src/shared/localPcmStream'
import { mergeMiniPlayerSnapshots } from '../src/types/miniPlayer'
import { lyricsApi } from './lyrics'
import { PLAYBACK_OUTPUT_MODE_STORAGE_KEY } from '../src/renderer/constants/settingsStorageKeys'

interface TauriGlobal {
  core: { invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T> }
  event: {
    listen: <T>(name: string, handler: (event: { payload: T }) => void) => Promise<() => void>
    emitTo: (window: string, name: string, payload?: unknown) => Promise<void>
  }
  window: {
    getCurrentWindow: () => {
      minimize: () => Promise<void>
      toggleMaximize: () => Promise<void>
      isMaximized: () => Promise<boolean>
      close: () => Promise<void>
      startDragging: () => Promise<void>
    }
  }
}

const tauri = (window as unknown as { __TAURI__: TauriGlobal }).__TAURI__
const { invoke } = tauri.core
const appWindow = tauri.window.getCurrentWindow()
const isMainWindow = !new URLSearchParams(location.search).has('window')

const platform = navigator.userAgent.includes('Windows')
  ? 'win32'
  : navigator.userAgent.includes('Mac') ? 'darwin' : 'linux'

// Interface errors go to the terminal, where they can be read without developer tools.
const logError = (error: unknown) => {
  const text = error instanceof Error ? `${error.message}\n${error.stack ?? ''}` : String(error)
  void invoke('log_error', { text })
}
window.addEventListener('error', (event) => logError(event.error ?? event.message))
window.addEventListener('unhandledrejection', (event) => logError(event.reason))

// The page may only talk to the application itself, so web requests (lyrics) go through Rust.
const pageFetch = window.fetch.bind(window)
window.fetch = async (input, init) => {
  const url = new URL(input instanceof Request ? input.url : input, location.href)
  if (!/^https?:$/.test(url.protocol) || url.origin === location.origin || url.hostname.endsWith('localhost')) {
    return pageFetch(input, init)
  }
  const { status, body } = await invoke<{ status: number; body: string }>('http_get', { url: url.href })
  return new Response(body, { status })
}

// --- Audio -----------------------------------------------------------------------------

interface CoreSnapshot {
  playbackSequence: number | null
  playbackState: 'stopped' | 'playing' | 'paused'
  currentTime: number
  duration: number
  sampleRate: number | null
  channels: number | null
  resampling: boolean
  outputRate: number | null
  outputFormat: string | null
  deviceLabel: string | null
}

const DEVICE_ID = 'default'

// The interface only streams from native code in its "exclusive" mode, so the prototype
// always uses that path. The output itself is shared with other applications, and the
// status below says so: exclusiveAcquired and exclusiveActive stay false.
localStorage.setItem(PLAYBACK_OUTPUT_MODE_STORAGE_KEY, 'exclusive')

const capabilities: NativeAudioCapabilities = {
  processedExclusiveAvailable: true,
  reasonProcessedExclusiveUnavailable: null,
  bitPerfectAvailable: false,
  reasonUnavailable: 'Not available in the Tauri prototype.',
  activeBackend: 'unavailable',
  selectedDeviceId: DEVICE_ID,
  selectedDeviceMaxChannels: 2,
  devices: [{ deviceId: DEVICE_ID, label: 'System default', maxChannels: 2, isDefault: true }]
}

const pcmFormat = (sampleRate: number | null, channels: number | null) => ({
  sampleRate,
  channels,
  sampleFormat: 'f32' as const,
  containerBits: 32,
  validBits: null,
  channelMask: 0,
  channelLayout: null,
  representation: null
})

function toSnapshot(core: CoreSnapshot): NativeAudioPlaybackSnapshot {
  const open = core.outputRate !== null
  const running = core.playbackState === 'playing'
  const shared = {
    outputPolicy: 'processed' as const,
    exclusiveActive: false,
    processingActive: running,
    resamplingActive: core.resampling
  }
  const outputStatus: NativeAudioOutputStatus = {
    ...shared,
    outputOpen: open,
    deviceResolved: open,
    formatNegotiated: open,
    streamInitialized: open,
    streamStarted: running,
    streamRunning: running,
    exclusiveRequested: false,
    exclusiveAcquired: false,
    systemMixerBypassed: false,
    sourceSamplesModified: true,
    wireFormatCanCarrySourceExactly: false,
    bitPerfectActive: false,
    processing: {
      ...shared,
      resamplerName: core.resampling ? 'rubato' : null,
      resamplerQuality: null,
      sourceSampleRate: core.sampleRate,
      targetSampleRate: core.outputRate,
      requestedSampleRate: null,
      rateSelectionMode: 'auto',
      rateSelectionReason: null,
      processingLatencyFrames: 0,
      gainMode: 'off',
      trackGainDb: 0,
      preampDb: 0,
      volume: 1,
      muted: false,
      eqEnabled: false,
      eqBandCount: 0,
      limiterEnabled: false,
      limiterGainReductionDb: 0,
      dither: null,
      clippedSamples: 0
    },
    sourceFormat: pcmFormat(core.sampleRate, core.channels),
    processingFormat: pcmFormat(core.outputRate, 2),
    wireFormat: pcmFormat(core.outputRate, 2),
    backend: 'unavailable',
    deviceId: DEVICE_ID,
    deviceLabel: core.deviceLabel,
    transport: core.outputFormat,
    requestedPeriodMs: 0,
    actualPeriodMs: 0,
    requestedPeriodFrames: 0,
    actualPeriodFrames: 0,
    bufferFrames: 0,
    failureStage: null,
    osErrorSymbol: null,
    osErrorCode: 0,
    failureSummary: null,
    attempts: []
  }
  return {
    playbackSequence: core.playbackSequence ?? undefined,
    playbackState: core.playbackState,
    currentTime: core.currentTime,
    duration: core.duration,
    sampleRate: core.sampleRate,
    channels: core.channels,
    sampleFormat: 'f32',
    deviceId: DEVICE_ID,
    deviceLabel: core.deviceLabel,
    outputStatus
  }
}

const audio = <T>(action: string, path?: string, value?: number) => invoke<T>('audio', { action, path, value })
const audioSnapshot = async (action: string, value?: number) =>
  toSnapshot(await audio<CoreSnapshot>(action, undefined, value))
const load = async (action: string, path: string, gainDb?: number) => {
  const result = await audio<NativeAudioTrackLoadResult>(action, path, gainDb)
  void sendWaveform(path)
  return result
}

const waveformListeners = new Set<(result: StaticTrackWaveformResult) => void>()

/** Computed beside playback, in Rust. The interface keeps it for a track loaded in advance. */
async function sendWaveform(trackPath: string): Promise<void> {
  const startedAt = performance.now()
  const levels = await invoke<number[]>('waveform', { path: trackPath })
  for (const listener of waveformListeners) {
    listener({
      version: STATIC_TRACK_WAVEFORM_RESULT_VERSION,
      requestId: 0,
      trackPath,
      waveformAnalysisMs: performance.now() - startedAt,
      status: 'ready',
      waveformData: new Float32Array(levels).buffer
    })
  }
}

const audioListeners = new Set<(event: NativeAudioEvent) => void>()
if (isMainWindow) {
  void tauri.event.listen<NativeAudioEvent>('native-audio', ({ payload }) => {
    for (const listener of audioListeners) listener(payload)
  })
}

const nativeAudioAPI: Partial<Window['nativeAudioAPI']> = {
  initialize: async () => capabilities,
  getCapabilities: async () => capabilities,
  setOutputDevice: async () => capabilities,
  configureNativeOutput: async () => capabilities,
  setNativeDspConfig: async (config) => toSnapshot(await invoke<CoreSnapshot>('audio_dsp', { config })),
  setNativeTrackGain: (gain) => audioSnapshot('gain', gain.gainDb),
  probeDeviceFormats: async () => ({
    deviceId: DEVICE_ID, deviceLabel: 'System default', supported: false, reason: 'Not available in the Tauri prototype.', formats: []
  }),
  loadTrack: (path, _metadata, gain) => load('load', path, gain?.gainDb),
  preloadNextTrack: (path, _metadata, gain) => load('preload', path, gain?.gainDb),
  promoteNextTrack: (path) => load('promote', path),
  cancelPendingDecode: async () => {},
  play: () => audioSnapshot('play'),
  pause: () => audioSnapshot('pause'),
  stop: () => audioSnapshot('stop'),
  seek: (seconds) => audioSnapshot('seek', seconds),
  clearNextTrack: async () => { await audio('clearNext') },
  getPlaybackSnapshot: () => audioSnapshot('snapshot'),
  // The core streams: only its one-second ring buffer holds decoded audio.
  getBufferMemoryStats: async () => {
    const { outputRate, playbackState } = await audio<CoreSnapshot>('snapshot')
    const currentBytes = playbackState === 'stopped' ? 0 : (outputRate ?? 0) * 2 * Float32Array.BYTES_PER_ELEMENT
    return { currentBytes, nextBytes: 0, totalBytes: currentBytes }
  },
  onEvent: (callback) => {
    audioListeners.add(callback)
    return () => { audioListeners.delete(callback) }
  }
}

// --- Everything else -------------------------------------------------------------------

type ApiFunction = (...args: never[]) => unknown
type Api = { [name: string]: ApiFunction | Api | string }

/** Fills the gaps of a partial API: subscriptions and notifications do nothing, calls reject. */
function withGaps(name: string, api: Api): Api {
  for (const [key, value] of Object.entries(api)) {
    if (typeof value === 'object') api[key] = withGaps(`${name}.${key}`, value)
  }
  return new Proxy(api, {
    get(target, key) {
      if (typeof key !== 'string' || key in target) return target[key as string]
      if (/^on[A-Z]/.test(key)) return () => () => {}
      if (/^(mark|publish|send|set.*(DataUrl|UIScale)$)/.test(key)) return () => {}
      return () => Promise.reject(new Error(`Not available in the Tauri prototype: ${name}.${key}`))
    }
  })
}

const filterTracks = (field: string, ...values: string[]) => invoke<DbTrack[]>('library_filter', { field, values })
const list = (kind: string) => invoke('library_list', { kind })
const nothing = async () => []
const nullResult = async () => null
const idleSources = { listSources: nothing, getStatus: async () => ({ isSyncing: false, updatedAt: 0, sources: [] }) }

interface WindowState { isOpen: boolean; alwaysOnTop: boolean }

/**
 * A small window driven by the main one: it receives snapshots and sends commands back.
 * Snapshots are only sent while it is open; when it starts, it asks for the latest.
 */
function secondaryWindow<Snapshot>(label: string, merge: (previous: Snapshot | null, next: Snapshot) => Snapshot) {
  let latest: Snapshot | null = null
  let isOpen = false
  const on = <T>(name: string) => (callback: (payload: T) => void) => {
    const stop = tauri.event.listen<T>(`${label}:${name}`, ({ payload }) => callback(payload))
    return () => { void stop.then((unlisten) => unlisten()) }
  }
  const send = () => { if (latest) void tauri.event.emitTo(label, `${label}:snapshot`, latest) }
  if (isMainWindow) {
    on('ready')(send)
    on<WindowState>('state')((state) => { isOpen = state.isOpen })
  }
  return {
    open: () => invoke<void>('secondary_open', { label }),
    close: () => invoke<void>('secondary_close', { label }),
    getWindowState: () => invoke<WindowState>('secondary_state', { label }),
    toggleAlwaysOnTop: () => invoke<WindowState>('mini_toggle_on_top'),
    getSnapshot: async () => {
      if (!isMainWindow) await tauri.event.emitTo('main', `${label}:ready`)
      return latest
    },
    publishSnapshot: (snapshot: Snapshot) => {
      latest = merge(latest, snapshot)
      if (isOpen) void tauri.event.emitTo(label, `${label}:snapshot`, snapshot)
    },
    sendCommand: (command: unknown) => { void tauri.event.emitTo('main', `${label}:command`, command) },
    onSnapshot: on<Snapshot>('snapshot'),
    onCommand: on('command'),
    onWindowState: on<WindowState>('state')
  }
}

const diagnosticsOff = {
  getStatus: async () => ({
    enabled: false, schemaVersion: 1, sampleIntervalMs: 0, currentLogPath: '', previousLogPath: '',
    hasCurrentLog: false, hasPreviousLog: false, sessionStartedAt: null
  })
}

const noHistory = { generation: 'tauri-prototype', startedAt: null }

const electronAPI = withGaps('electronAPI', {
  platform,
  minimize: () => appWindow.minimize(),
  maximize: () => appWindow.toggleMaximize(),
  isMaximized: () => appWindow.isMaximized(),
  close: () => appWindow.close(),
  getAppVersion: async () => '0.8.0-beta (Tauri)',
  getAppBuildInfo: async () => ({ version: '0.8.0-beta (Tauri)', commitHash: null, shortCommitHash: null, isDirty: false }),
  getAppPerformanceStats: () => invoke('app_usage'),
  openFileDialog: () => invoke('choose_text_file'),
  readTextFile: (path: string) => invoke('read_text_file', { path }),
  openAudioFolder: () => invoke('choose_folder'),
  getAudioMetadata: (path: string) => invoke('track_metadata', { path }),
  onStaticTrackWaveformResult: (callback: (result: StaticTrackWaveformResult) => void) => {
    waveformListeners.add(callback)
    return () => { waveformListeners.delete(callback) }
  },
  getAudioFileStat: nullResult,
  analyzeTrackLoudness: nullResult,
  warmupTrackLoudness: nullResult,
  supersedeTrackLoudness: async () => {},
  getReplayGainScanEnabled: async () => false,
  associatedOpenFiles: {
    markReady: () => {},
    onOpenFiles: (callback: (paths: string[]) => void) => {
      let active = true
      // Delivered once the interface has finished restoring its session.
      setTimeout(async () => {
        const paths = active ? await invoke<string[]>('launch_files') : []
        if (active && paths.length > 0) callback(paths)
      }, 1000)
      return () => { active = false }
    }
  },
  desktopIntegration: { getPrefs: async () => ({ trayEnabled: false, closeToTray: false }) },
  inputBindings: { configureGlobal: nothing },
  diagnostics: { ...diagnosticsOff, getBlinkResourceUsage: () => null, clearRendererCache: () => {}, logEvent: async () => false },
  libraryDiagnostics: { ...diagnosticsOff, logRendererTiming: async () => false },
  trayControls: {},
  theme: {},
  statsShare: {},
  miniPlayer: secondaryWindow('mini', mergeMiniPlayerSnapshots),
  lyricsPopout: secondaryWindow('lyrics-popout', (_previous, next) => next),
  hrtfProfiles: { list: nothing },
  subsonic: { ...idleSources },
  jellyfin: { ...idleSources },
  lyrics: lyricsApi,
  library: {
    getTracksPage: (request?: { offset?: number; limit?: number }) =>
      invoke<LibraryTrackPage>('library_page', { offset: request?.offset ?? 0, limit: request?.limit ?? 500 }),
    getTracksByPaths: (paths: string[]) => filterTracks('path', ...paths),
    getTracksByArtist: (artist: string) => filterTracks('artist', artist),
    getTracksByGenre: (genre: string) => filterTracks('genre', genre),
    getTracksByYear: (year: number | null) => filterTracks('year', year === null ? '' : String(year)),
    getTracksByAlbum: (album: string, _artist?: string, key?: string) =>
      key ? filterTracks('albumKey', key) : filterTracks('album', album),
    search: (query: string) => filterTracks('search', query),
    getAlbums: () => list('albums'),
    getArtists: () => list('artists'),
    getGenres: () => list('genres'),
    getFolders: () => list('folders'),
    getTrackCount: () => list('count'),
    getTotalTrackDuration: () => list('duration'),
    getFolderSubfolderSummary: async () => ({ totalSubfolders: 0, excludedSubfolders: 0 }),
    listFolderSubdirectories: nothing,
    addFolder: (path: string) => invoke('library_add_folder', { path }),
    addFolderWithoutScan: (path: string) => invoke('library_add_folder', { path }),
    removeFolder: async (path: string) => {
      await invoke('library_remove_folder', { path })
      return { success: true }
    },
    rescan: () => invoke('library_rescan'),
    rescanFolder: () => invoke('library_rescan'),
    forceRescanAll: () => invoke('library_rescan'),
    getArtworkThumbnailDataUrl: (hash: string) => invoke('artwork', { hash, maxEdge: 96 }),
    getArtworkCardDataUrl: (hash: string) => invoke('artwork', { hash, maxEdge: 320 }),
    getArtworkDataUrl: (hash: string) => invoke('artwork', { hash }),
    // Not stored by the prototype.
    getFavorites: nothing,
    getFavoritePaths: nothing,
    getPlaylists: nothing,
    getRecentlyPlayed: nothing,
    addRecentlyPlayed: async () => {},
    getTrackRatings: nothing,
    getMetadataOverridePaths: nothing,
    getPlaylistsContainingTrack: nothing,
    getPlaylistsContainingTracks: nothing,
    getTrackOverrideFields: async () => ({}),
    getTrackOverrideSnapshots: async () => ({}),
    getListeningHistoryStatus: async () => noHistory,
    checkpointListeningSession: async () => ({ accepted: false, qualifiedNow: false, status: noHistory })
  }
} as Api)

Object.assign(window, { electronAPI, nativeAudioAPI })

// Electron drags the window through CSS (app-region); here it has to be asked for.
document.addEventListener('mousedown', (event) => {
  const target = event.target as Element
  const bar = target.closest('.titlebar, .mini-player-header, .lyrics-popout-top')
  if (event.button !== 0 || !bar || target.closest('button, input, a')) return
  void (event.detail === 2 && isMainWindow ? appWindow.toggleMaximize() : appWindow.startDragging())
})
