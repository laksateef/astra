
import { app, BrowserWindow, ipcMain, shell, dialog, nativeImage, clipboard, screen, safeStorage, powerMonitor, protocol, session, globalShortcut, Menu, Tray, type MenuItemConstructorOptions } from 'electron'
import { join, basename, extname } from 'path'
import { installFixedWindowZoom } from './fixedWindowZoom'
import { readFile, writeFile, mkdtemp, rm, access, mkdir, stat } from 'fs/promises'
import { existsSync, readFileSync } from 'fs'
import { cpus, tmpdir, setPriority, constants as osConstants } from 'os'
import { execFile, execFileSync, spawn, type ChildProcessWithoutNullStreams, type ExecFileOptions } from 'child_process'
import { createHash, randomUUID } from 'crypto'
import * as mm from 'music-metadata'
import * as library from './services/library'
import { isAllowedArtworkProtocolHash } from './services/artworkProtocol'
import type { DynamicPlaylistRules } from '../shared/playlists/dynamicPlaylist'
import type {
  ListeningSessionCheckpoint,
  ListeningStatsApplyRequest,
  ListeningStatsExportRequest,
  ListeningStatsQuery
} from '../types/listeningStats'
import { collectIamfStreamStats } from '../shared/iamf/obuWalker'
import { mp4HasIamfTrack, readMp4DurationSeconds } from '../shared/iamf/mp4'
import {
  deepScanFlacIntegrityTrack,
  isFlacTarget,
  isIntegrityScanCancelledError,
  quickScanIntegrityTrack,
  resolveIntegrityWorkerCount,
  runIntegrityWithConcurrency,
  scanIntegrityDuplicates,
  type IntegrityDuplicateSnapshotMember,
  type IntegrityFindingInput,
  type IntegrityScanTrackTarget
} from './services/libraryIntegrity'
import { LibraryLatestSyncCoordinator } from './services/libraryLatestSync'
import { createThrottledLibraryScanProgressReporter } from './libraryScanProgress'
import {
  buildEbur128Args,
  LoudnessAnalysisJobQueue,
  LOUDNESS_FFMPEG_MAX_STDERR_BYTES,
  parseEbur128Summary,
  type LoudnessAnalysisPriority,
  type LoudnessJobRunContext
} from './services/loudnessAnalysis'
import {
  buildSubsonicStreamUrl,
  fetchSubsonicCoverArt,
  fetchSubsonicStarredTrackIds,
  fetchSubsonicTrackBytes,
  normalizeSubsonicBaseUrl,
  parseSubsonicArtworkHash,
  parseSubsonicTrackPath,
  syncSubsonicCatalog,
  syncSubsonicPlaylists,
  testSubsonicConnection,
  type SubsonicDownloadProgress
} from './services/subsonic'
import {
  authenticateJellyfin,
  buildJellyfinStreamRequestHeaders,
  buildJellyfinStreamUrl,
  buildJellyfinTranscodeStreamUrl,
  fetchJellyfinCoverArt,
  fetchJellyfinTrackBytes,
  normalizeJellyfinBaseUrl,
  parseJellyfinTrackPath,
  syncJellyfinCatalog,
  testJellyfinConnection,
  type JellyfinDownloadProgress
} from './services/jellyfin'
import type {
  RemoteAudioLoadProgress,
  RemoteStreamChunk,
  RemoteStreamEvent,
  RemoteStreamInfo,
  RemoteStreamSourceType
} from '../types/remoteStream'
import {
  discordRpcService,
  type DiscordPresenceUpdate,
  type DiscordRpcConfigureOptions
} from './services/discordRpc'
import { resolveDiscordCoverArtUrl } from './services/discordCoverArtLookup'
import { checkForUpdates, RELEASES_PAGE_URL } from './services/updates'
import { LastFmService, sanitizePendingScrobbles } from './services/lastFm'
import { LyricsService } from './services/lyrics'
import { MemoryDiagnosticsService } from './services/memoryDiagnostics'
import { LibraryDiagnosticsService } from './services/libraryDiagnostics'
import { collectAppMemoryFootprint } from './services/appMemoryFootprint'
import { HrtfProfileService } from './services/hrtfProfiles'
import { normalizeStatsShareFileName, validateStatsSharePng } from './services/statsShareImage'
import { normalizeSignalShareFileName, validateSignalSharePng } from './services/signalShareImage'
import {
  analyzeNativeStaticTrackWaveformAsync,
  getNativeStaticTrackWaveformError,
  getNativeStaticTrackWaveformFailureKind,
  warmNativeStaticTrackWaveformAddon,
} from './nativeTrackWaveform'
import {
  HRTF_PROFILE_MAX_BYTES,
  type HrtfProfileCandidateResult,
  type HrtfProfileCommitResult,
} from '../types/hrtfProfiles'
import { getMusicMetadataParseOptions } from './utils/musicMetadata'
import { extractReplayGainDb } from './utils/replayGain'
import {
  MINI_WINDOW_MAX_HEIGHT,
  MINI_WINDOW_MAX_WIDTH,
  MINI_WINDOW_MIN_HEIGHT,
  MINI_WINDOW_MIN_WIDTH,
  loadMiniWindowPrefs,
  normalizeMiniPlayerVisualizerMode,
  saveMiniWindowPrefs,
} from './services/miniWindowPrefs'
import {
  loadLyricsPopoutWindowPrefs,
  saveLyricsPopoutWindowPrefs,
} from './services/lyricsPopoutWindowPrefs'
import {
  MAIN_WINDOW_DEFAULT_HEIGHT,
  MAIN_WINDOW_DEFAULT_WIDTH,
  MAIN_WINDOW_MIN_HEIGHT,
  MAIN_WINDOW_MIN_WIDTH,
  loadMainWindowPrefs,
  saveMainWindowPrefs,
  type MainWindowPrefs
} from './services/mainWindowPrefs'
import {
  loadDesktopIntegrationPrefs,
  normalizeDesktopIntegrationPrefs,
  resolveMainWindowCloseDisposition,
  saveDesktopIntegrationPrefs,
} from './services/desktopIntegrationPrefs'
import {
  buildTrayMenuModel,
  createTrayMenuStateKey,
} from './services/trayMenu'
import { TrayRendererCommandQueue } from './services/trayRendererCommandQueue'
import {
  mergeMiniPlayerSnapshots,
  type MiniPlayerCommand,
  type MiniPlayerSnapshot,
  type MiniPlayerVisualizerStreamChunk,
  type MiniPlayerWindowPrefs,
  type MiniPlayerWindowState,
} from '../types/miniPlayer'
import {
  formatArtistNames,
  normalizeArtistNames
} from '../shared/library/artistCredits'
import {
  LOCAL_PCM_DECODE_LIMIT_EXCEEDED_CODE,
  LOCAL_PCM_STREAM_CHUNK_BYTES,
  LOCAL_PCM_STREAM_MAX_CREDITS,
  LOCAL_PCM_STREAM_MAX_BYTES,
  LOCAL_PCM_STREAM_VERSION,
  STATIC_TRACK_WAVEFORM_RESULT_IPC_CHANNEL,
  STATIC_TRACK_WAVEFORM_RESULT_VERSION,
  isLocalPcmStreamRendererMessage,
  validateLocalPcmStreamOpenRequest,
  type StaticTrackWaveformResult,
} from '../shared/localPcmStream'
import {
  LYRICS_POPOUT_WINDOW_MIN_HEIGHT,
  LYRICS_POPOUT_WINDOW_MIN_WIDTH,
  type LyricsPopoutCommand,
  type LyricsPopoutSnapshot,
  type LyricsPopoutWindowPrefs,
  type LyricsPopoutWindowState,
} from '../types/lyricsPopout'
import {
  DEFAULT_SCOPE_POPOUT_STATE,
  SCOPE_KINDS,
  isScopeKind,
  type ScopeKind,
  type ScopePopoutChunk,
  type ScopePopoutState
} from '../types/scopePopout'
import {
  LASTFM_OFFICIAL_API_BASE_URL,
  LASTFM_OFFICIAL_PROFILE_ID,
  isLastFmCustomEndpoint,
  normalizeLastFmApiBaseUrl,
  normalizeLastFmScrobbleProtocol,
  parseListenBrainzApiBaseUrl,
  parseLastFmApiBaseUrl,
  lastFmProfileRequiresApiCredentials,
  type LastFmCustomProfileInput,
  type LastFmProfileConfig,
  type LastFmServiceConfig
} from '../types/lastFm'
import {
  LRCLIB_OFFICIAL_BASE_URL,
  parseLrclibBaseUrl,
  type LyricsFormat,
  type LyricsTrackQuery
} from '../types/lyrics'
import type {
  JellyfinSource,
  JellyfinSourceCreateInput,
  JellyfinSourceLastStatus,
  JellyfinSourceSyncProgress,
  JellyfinSourceTestInput,
  JellyfinSourceTestResult,
  JellyfinSyncPhase,
  JellyfinSourceUpdateInput,
  JellyfinStatusSnapshot,
  SubsonicSource,
  SubsonicSourceCreateInput,
  SubsonicSourceLastStatus,
  SubsonicSourceSyncProgress,
  SubsonicSourceTestInput,
  SubsonicSourceTestResult,
  SubsonicSyncPhase,
  SubsonicSourceUpdateInput,
  SubsonicStatusSnapshot
} from '../types/subsonic'
import type {
  LocalAudioPcmTransportTimings,
  MemoryDiagnosticsEventPayload,
  MemoryDiagnosticsRendererSnapshot,
  MemoryDiagnosticsSnapshotRequest,
  PcmTransferBenchmarkProbeResult
} from '../types/diagnostics'
import {
  PCM_TRANSFER_BENCHMARK_STREAM_IPC_CHANNEL,
  PCM_TRANSFER_BENCHMARK_STREAM_VERSION,
  createPcmTransferBenchmarkProbe,
  validatePcmTransferBenchmarkStreamOpenRequest
} from '../shared/pcmTransferBenchmark'
import { normalizeMemoryDiagnosticsLogEventOptions } from './diagnosticsIpc'
import {
  PcmTransferBenchmarkStreamCoordinator,
  type PcmTransferBenchmarkStreamPort
} from './pcmTransferBenchmarkStream'
import type { AppBuildInfo } from '../types/appBuildInfo'
import type {
  IntegrityDuplicateGroup,
  IntegrityDuplicateTrashRequest,
  IntegrityDuplicateTrashResult,
  IntegrityFinding,
  IntegrityScanMode,
  IntegrityScanProgress,
  IntegrityScanResult,
  IntegrityScanScope,
  IntegrityScanSummary
} from '../types/libraryIntegrity'
import {
  resolveInterceptedKeyboardInput,
  resolveMouseAppCommand,
  sanitizeGlobalShortcutRegistrationRequests
} from './inputBindings'
import { GlobalInputShortcutService } from './services/globalInputShortcuts'
import type { InputActionId } from '../types/inputBindings'
import { checkSettingsTransferWrite } from './utils/settingsTransferWrite'
import { parseListeningImportFile } from '../shared/stats/listeningImportFile'
import type {
  LibraryDiagnosticsOperationKind,
  LibraryDiagnosticsRendererTimingEvent,
  LibraryReloadStep
} from '../types/libraryDiagnostics'
import {
  DEFAULT_DESKTOP_INTEGRATION_PREFS,
  DEFAULT_TRAY_RENDERER_STATE,
  type DesktopIntegrationPrefs,
  type TrayRendererCommand,
  type TrayRendererState,
} from '../types/desktopIntegration'
import { resolveLocalProgressiveBackpressureAction } from './progressiveStreamBackpressure'

// Check if running in development
const isDev = process.env.NODE_ENV === 'development'
if (process.platform === 'linux') {
  app.commandLine.appendSwitch('enable-features', 'GlobalShortcutsPortal')
}

const globalInputShortcutService = new GlobalInputShortcutService(globalShortcut)
const GLOBAL_ACTIONS_THAT_FOCUS_MAIN_WINDOW = new Set<InputActionId>([
  'quick-launch-open',
  'keybinds-open',
  'jump-to-now-playing',
  'focus-search-field',
  'navigate-back',
  'navigate-forward'
])

interface ResolvedBuildMetadata {
  commitHash: string | null
  isDirty: boolean
}

const DIRTY_ENV_TRUE_VALUES = new Set(['1', 'true', 'yes', 'dirty'])
const DIRTY_ENV_FALSE_VALUES = new Set(['0', 'false', 'no', 'clean'])
let cachedBuildMetadata: ResolvedBuildMetadata | null = null

let mainWindow: BrowserWindow | null = null
let hrtfProfileService: HrtfProfileService | null = null
let miniWindow: BrowserWindow | null = null
let lyricsPopoutWindow: BrowserWindow | null = null
let appTray: Tray | null = null
const scopePopoutWindows: Record<ScopeKind, BrowserWindow | null> = {
  spectrum: null,
  oscilloscope: null,
  vectorscope: null,
  spectrogram: null,
  vumeter: null,
  lufsmeter: null,
  waveform: null,
}
let scopePopoutState: ScopePopoutState = { ...DEFAULT_SCOPE_POPOUT_STATE }
let mainWindowPrefs: MainWindowPrefs | null = null
let miniWindowPrefs: MiniPlayerWindowPrefs | null = null
let lyricsPopoutWindowPrefs: LyricsPopoutWindowPrefs | null = null
let desktopIntegrationPrefs: DesktopIntegrationPrefs = { ...DEFAULT_DESKTOP_INTEGRATION_PREFS }
let latestTrayRendererState: TrayRendererState = { ...DEFAULT_TRAY_RENDERER_STATE }
let trayRendererReady = false
let latestTrayMenuStateKey: string | null = null
let trayMinuteRefreshTimer: ReturnType<typeof setTimeout> | null = null
const pendingTrayRendererCommands = new TrayRendererCommandQueue()
let latestMiniPlayerSnapshot: MiniPlayerSnapshot | null = null
let latestMiniVisualizerChunk: MiniPlayerVisualizerStreamChunk | null = null
let latestLyricsPopoutSnapshot: LyricsPopoutSnapshot | null = null
const latestScopePopoutChunks: Partial<Record<ScopeKind, ScopePopoutChunk>> = {}
let mainWindowPersistTimer: ReturnType<typeof setTimeout> | null = null
let miniWindowPersistTimer: ReturnType<typeof setTimeout> | null = null
let lyricsPopoutWindowPersistTimer: ReturnType<typeof setTimeout> | null = null
let fileCreatedAtBackfillTimer: ReturnType<typeof setTimeout> | null = null
let audioMetadataBackfillTimer: ReturnType<typeof setTimeout> | null = null
let artistCreditsBackfillTimer: ReturnType<typeof setTimeout> | null = null
let genreMetadataBackfillTimer: ReturnType<typeof setTimeout> | null = null
let replayGainBackfillTimer: ReturnType<typeof setTimeout> | null = null
let subsonicSyncTimer: ReturnType<typeof setInterval> | null = null
let jellyfinSyncTimer: ReturnType<typeof setInterval> | null = null
let replayGainScanEnabled: boolean = false
let subsonicSyncInFlight = false
let jellyfinSyncInFlight = false
let associatedOpenRendererReady = false
const associatedOpenPendingPaths: string[] = []
const latestLibrarySyncCoordinator = new LibraryLatestSyncCoordinator({
  getCurrentAlbumIdentityKeys: () => library.listAlbumIdentityKeys(),
  publishSummary: (summary) => library.setLatestLibrarySyncSummary(summary)
})

function getHrtfProfileService(): HrtfProfileService {
  if (!hrtfProfileService) {
    const resourceRoot = app.isPackaged ? process.resourcesPath : join(app.getAppPath(), 'resources')
    hrtfProfileService = new HrtfProfileService(app.getPath('userData'), join(resourceRoot, 'hrtf'))
  }
  return hrtfProfileService
}

function normalizeBuildCommitHash(value: unknown): string | null {
  if (typeof value !== 'string') return null
  const trimmed = value.trim()
  return trimmed.length > 0 ? trimmed : null
}

function parseDirtyEnvValue(value: unknown): boolean | null {
  if (typeof value !== 'string') return null

  const normalized = value.trim().toLowerCase()
  if (!normalized) return null
  if (DIRTY_ENV_TRUE_VALUES.has(normalized)) return true
  if (DIRTY_ENV_FALSE_VALUES.has(normalized)) return false
  return null
}

function normalizeLatestSyncSessionKey(value: unknown): string | null {
  if (typeof value !== 'string') return null
  const normalized = value.trim()
  return normalized.length > 0 ? normalized : null
}

async function finalizeLatestLibrarySyncSession(
  sessionKey: string,
  success: boolean,
  contextLabel: string
): Promise<void> {
  try {
    await latestLibrarySyncCoordinator.endOperation(sessionKey, success)
  } catch (error) {
    console.warn(`Failed to finalize latest library sync session for ${contextLabel}:`, error)
  }
}

function tryReadBuildMetadataFile(filePath: string): ResolvedBuildMetadata | null {
  try {
    const payload = JSON.parse(readFileSync(filePath, 'utf8')) as { commitHash?: unknown; isDirty?: unknown }
    const commitHash = normalizeBuildCommitHash(payload.commitHash)
    const isDirty = payload.isDirty === true

    if (!commitHash) {
      return {
        commitHash: null,
        isDirty: false
      }
    }

    return {
      commitHash,
      isDirty
    }
  } catch {
    return null
  }
}

function tryResolveGitBuildMetadataFromDirectory(directory: string): ResolvedBuildMetadata | null {
  if (!existsSync(join(directory, '.git'))) {
    return null
  }

  try {
    const commitHash = normalizeBuildCommitHash(execFileSync('git', ['rev-parse', 'HEAD'], {
      cwd: directory,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore']
    }))

    if (!commitHash) {
      return null
    }

    const isDirty = execFileSync('git', ['status', '--porcelain'], {
      cwd: directory,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore']
    }).trim().length > 0

    return {
      commitHash,
      isDirty
    }
  } catch {
    return null
  }
}

function resolveBuildMetadata(): ResolvedBuildMetadata {
  if (cachedBuildMetadata) {
    return cachedBuildMetadata
  }

  const envCommitHash = normalizeBuildCommitHash(
    process.env.ASTRA_GIT_COMMIT ?? process.env.ASTRA_BUILD_COMMIT_HASH
  )
  const envDirty = parseDirtyEnvValue(
    process.env.ASTRA_GIT_DIRTY ?? process.env.ASTRA_BUILD_DIRTY
  )

  if (envCommitHash) {
    cachedBuildMetadata = {
      commitHash: envCommitHash,
      isDirty: envDirty ?? false
    }
    return cachedBuildMetadata
  }

  const metadataFileCandidates = Array.from(new Set([
    join(__dirname, '..', 'build-metadata.json'),
    join(process.cwd(), 'out', 'build-metadata.json'),
    join(app.getAppPath(), 'out', 'build-metadata.json')
  ]))

  for (const candidate of metadataFileCandidates) {
    const metadata = tryReadBuildMetadataFile(candidate)
    if (metadata) {
      cachedBuildMetadata = {
        commitHash: metadata.commitHash,
        isDirty: envDirty ?? metadata.isDirty
      }
      return cachedBuildMetadata
    }
  }

  const gitDirectoryCandidates = Array.from(new Set([
    process.cwd(),
    app.getAppPath(),
    join(__dirname, '../..')
  ]))

  for (const candidate of gitDirectoryCandidates) {
    const metadata = tryResolveGitBuildMetadataFromDirectory(candidate)
    if (metadata) {
      cachedBuildMetadata = {
        commitHash: metadata.commitHash,
        isDirty: envDirty ?? metadata.isDirty
      }
      return cachedBuildMetadata
    }
  }

  cachedBuildMetadata = {
    commitHash: null,
    isDirty: false
  }
  return cachedBuildMetadata
}

const MINI_WINDOW_PERSIST_DEBOUNCE_MS = 220
const MINI_WINDOW_TITLE = 'Astra Mini Player'
const MAIN_WINDOW_PERSIST_DEBOUNCE_MS = MINI_WINDOW_PERSIST_DEBOUNCE_MS
const FILE_CREATED_AT_BACKFILL_STARTUP_DELAY_MS = 13_000
const FILE_CREATED_AT_BACKFILL_MIGRATION_KEY = 'file_created_at_backfill_v1_done'
const AUDIO_METADATA_BACKFILL_STARTUP_DELAY_MS = 15_000
const AUDIO_METADATA_BACKFILL_MIGRATION_KEY = 'audio_metadata_backfill_v2_done'
const ARTIST_CREDITS_BACKFILL_STARTUP_DELAY_MS = 16_000
const ARTIST_CREDITS_BACKFILL_MIGRATION_KEY = 'artist_credits_backfill_v1_done'
const GENRE_METADATA_BACKFILL_STARTUP_DELAY_MS = 16_500
const GENRE_METADATA_BACKFILL_MIGRATION_KEY = 'genre_metadata_backfill_v1_done'
const REPLAYGAIN_BACKFILL_STARTUP_DELAY_MS = 17_000
const REPLAYGAIN_SCAN_ENABLED_META_KEY = 'replaygain_scan_enabled_v1'
const REPLAYGAIN_BACKFILL_MIGRATION_KEY = 'replaygain_backfill_v3_done'
const RUNTIME_ICON_DATA_URL_PREFIX = 'data:image/'
const MAX_RUNTIME_ICON_DATA_URL_LENGTH = 2_000_000
const MAX_RUNTIME_ICON_IMAGE_SET_DATA_URL_LENGTH = 3_500_000
const MAX_RUNTIME_ICON_IMAGE_SET_IMAGES = 10
const MIN_RUNTIME_ICON_IMAGE_SIZE = 16
const MAX_RUNTIME_ICON_IMAGE_SIZE = 2048
const LASTFM_ENABLED_META_KEY = 'lastfm_enabled_v1'
const LASTFM_API_BASE_URL_META_KEY = 'lastfm_api_base_url_v1'
const LASTFM_SESSION_KEY_META_KEY = 'lastfm_session_key_v1'
const LASTFM_SESSION_USERNAME_META_KEY = 'lastfm_session_username_v1'
const LASTFM_PENDING_SCROBBLES_META_KEY = 'lastfm_pending_scrobbles_v1'
const LASTFM_ACTIVE_PROFILE_ID_META_KEY = 'lastfm_active_profile_id_v1'
const LASTFM_PROFILES_META_KEY = 'lastfm_profiles_v1'
const LYRICS_ONLINE_ENABLED_META_KEY = 'lyrics_online_enabled_v1'
const LYRICS_LRCLIB_BASE_URL_META_KEY = 'lyrics_lrclib_base_url_v1'
const TRACKLIST_THUMB_MAX_EDGE_PX = 96
const CARD_ARTWORK_MAX_EDGE_PX = 320
const TRACKLIST_THUMB_JPEG_QUALITY = 78
const CARD_ARTWORK_JPEG_QUALITY = 84
const ARTWORK_THUMB_CACHE_VERSION = 'v2'
const RELEASES_URL_HOSTNAME = 'github.com'
const RELEASES_URL_PATH_PREFIX = '/boof2015/astra/releases'
const MEMORY_DIAGNOSTICS_ENABLED_META_KEY = 'memory_diagnostics_enabled_v1'
const MEMORY_DIAGNOSTICS_SAMPLE_INTERVAL_MS = 15_000
const LIBRARY_DIAGNOSTICS_ENABLED_META_KEY = 'library_diagnostics_enabled_v1'
const SUBSONIC_SYNC_INTERVAL_MS = 20 * 60 * 1000
const SUBSONIC_STREAM_MAX_BITRATE_KBPS = 256
const JELLYFIN_STREAM_MAX_BITRATE_KBPS = 256
const SUBSONIC_DOWNLOAD_PROGRESS_EMIT_INTERVAL_MS = 80
const REMOTE_STREAM_PLAYABLE_SECONDS = 0.75
const REMOTE_STREAM_CHUNK_FRAMES = 4096
const LOCAL_STREAM_STARTUP_CHUNK_FRAMES = 8192
const LOCAL_STREAM_STEADY_CHUNK_FRAMES = 65_536
const LOCAL_STREAM_STEADY_AFTER_SECONDS = 1
const JELLYFIN_AUTH_CACHE_TTL_MS = 30 * 60 * 1000

// Artwork is served to renderers over a custom protocol instead of base64
// data URLs over IPC: bytes go through Chromium's network pipeline, images
// get short stable URL keys with real cache semantics, and the renderer
// needs no blob bookkeeping. Must be registered before app ready.
const ARTWORK_PROTOCOL_SCHEME = 'astra-artwork'
protocol.registerSchemesAsPrivileged([{
  scheme: ARTWORK_PROTOCOL_SCHEME,
  privileges: {
    standard: true,
    secure: true,
    supportFetchAPI: true,
    stream: true,
    corsEnabled: true
  }
}])

let artworkThumbnailCacheDir = ''
interface ArtworkBytes {
  bytes: Buffer
  mimeType: string
}
const artworkThumbnailRequestCache = new Map<string, Promise<ArtworkBytes | null>>()
const subsonicArtworkResolveRequestCache = new Map<string, Promise<string | null>>()
let subsonicStatusCache: SubsonicStatusSnapshot = {
  isSyncing: false,
  updatedAt: Date.now(),
  sources: []
}
const subsonicSyncProgressBySourceId = new Map<number, SubsonicSourceSyncProgress>()
let jellyfinStatusCache: JellyfinStatusSnapshot = {
  isSyncing: false,
  updatedAt: Date.now(),
  sources: []
}
const jellyfinSyncProgressBySourceId = new Map<number, JellyfinSourceSyncProgress>()
const jellyfinAuthCacheBySourceId = new Map<number, { authContext: { accessToken: string; userId: string }; expiresAt: number }>()
const remoteStreamSessions = new Map<number, RemoteStreamSession>()
let nextRemoteStreamSessionId = 1

function getActiveMemoryFootprintChildProcessPids(): number[] {
  const pids: number[] = []
  const seen = new Set<number>()
  for (const session of remoteStreamSessions.values()) {
    if (session.done || session.cancelled) continue
    const pid = session.ffmpeg.pid
    if (typeof pid !== 'number' || !Number.isFinite(pid) || pid <= 0 || seen.has(pid)) continue
    seen.add(pid)
    pids.push(pid)
  }
  for (const session of localPcmDecodeSessions.values()) {
    if (session.settled || session.cancelled) continue
    const pid = session.ffmpeg?.pid
    if (typeof pid !== 'number' || !Number.isFinite(pid) || pid <= 0 || seen.has(pid)) continue
    seen.add(pid)
    pids.push(pid)
  }
  return pids
}

interface ProgressiveStreamStartOptions {
  startTimeSeconds?: number | null
}
let lastFmConfig: LastFmServiceConfig = {
  enabled: false,
  activeProfileId: LASTFM_OFFICIAL_PROFILE_ID,
  profiles: [{
    id: LASTFM_OFFICIAL_PROFILE_ID,
    kind: 'official',
    protocol: 'lastfm2',
    name: 'Official Last.fm',
    apiBaseUrl: LASTFM_OFFICIAL_API_BASE_URL,
    enabled: false,
    sessionKey: null,
    username: null,
    pendingScrobbles: []
  }]
}
let lyricsOnlineEnabled = false
let lyricsLrclibBaseUrl = LRCLIB_OFFICIAL_BASE_URL
let memoryDiagnosticsService: MemoryDiagnosticsService | null = null
let libraryDiagnosticsService: LibraryDiagnosticsService | null = null
let isAppQuitting = false

function getLibraryRootKindCounts(): Record<string, number> {
  const counts: Record<string, number> = {
    drive_letter: 0,
    unc: 0,
    posix: 0,
    relative_or_other: 0
  }
  for (const folder of library.getLibraryFolders()) {
    if (/^\\\\/.test(folder.path)) counts.unc += 1
    else if (/^[a-zA-Z]:[\\/]/.test(folder.path)) counts.drive_letter += 1
    else if (folder.path.startsWith('/')) counts.posix += 1
    else counts.relative_or_other += 1
  }
  return counts
}

function getLibraryDiagnosticsSessionDetails(): Record<string, unknown> {
  const buildInfo = getAppBuildInfo()
  const sourceCounts = library.getTrackSourceCounts()
  let onBattery = false
  try {
    onBattery = powerMonitor.isOnBatteryPower()
  } catch {
    // powerMonitor can be unavailable during very early startup.
  }
  return {
    appVersion: buildInfo.version,
    commitHash: buildInfo.commitHash,
    buildDirty: buildInfo.isDirty,
    platform: process.platform,
    arch: process.arch,
    cpuCount: cpus().length,
    onBattery,
    replayGainScanEnabled,
    totalTrackCount: sourceCounts.total,
    localTrackCount: sourceCounts.local,
    remoteTrackCount: sourceCounts.remote,
    folderCount: library.getLibraryFolders().length,
    rootKindCounts: getLibraryRootKindCounts()
  }
}

function broadcastLibraryDiagnosticsStatus(): void {
  if (!libraryDiagnosticsService || !mainWindow || mainWindow.isDestroyed()) return
  mainWindow.webContents.send('library-diagnostics:status', libraryDiagnosticsService.getStatus())
}

function syncLibraryQueryDiagnosticsReporter(): void {
  if (!libraryDiagnosticsService?.getStatus().enabled) {
    library.setLibraryQueryDiagnosticsReporter(null)
    return
  }
  library.setLibraryQueryDiagnosticsReporter((diagnostics) => {
    void libraryDiagnosticsService?.logEvent('library_query_finished', { ...diagnostics })
  })
}

function getLibraryDiagnosticsStatusSnapshot() {
  if (libraryDiagnosticsService) return libraryDiagnosticsService.getStatus()
  const logsDir = join(app.getPath('userData'), 'logs')
  return {
    enabled: false,
    schemaVersion: 1,
    currentLogPath: join(logsDir, 'library-diagnostics-current.jsonl'),
    previousLogPath: join(logsDir, 'library-diagnostics-prev.jsonl'),
    hasCurrentLog: false,
    hasPreviousLog: false,
    sessionStartedAt: null
  }
}

function getMemoryDiagnosticsProcessLabels(): Record<number, string> {
  const labels: Record<number, string> = {
    [process.pid]: 'browser'
  }

  const registerWindowProcess = (label: string, window: BrowserWindow | null): void => {
    if (!window || window.isDestroyed()) return
    const pid = window.webContents.getOSProcessId()
    if (Number.isInteger(pid) && pid > 0) {
      labels[pid] = label
    }
  }

  registerWindowProcess('main_window', mainWindow)
  registerWindowProcess('mini_window', miniWindow)
  registerWindowProcess('lyrics_popout_window', lyricsPopoutWindow)
  for (const scope of SCOPE_KINDS) {
    registerWindowProcess(`scope_${scope}`, scopePopoutWindows[scope])
  }

  return labels
}

function getMemoryDiagnosticsWindowRoleSummary(): Record<string, unknown> {
  return {
    mainWindowOpen: Boolean(mainWindow && !mainWindow.isDestroyed()),
    miniWindowOpen: Boolean(miniWindow && !miniWindow.isDestroyed()),
    lyricsPopoutWindowOpen: Boolean(lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed()),
    scopeOpenCount: SCOPE_KINDS.reduce((count, scope) => {
      const scopeWindow = getScopePopoutWindow(scope)
      return count + (scopeWindow && !scopeWindow.isDestroyed() ? 1 : 0)
    }, 0),
    scopePopouts: getScopePopoutState()
  }
}

function sendToWindow(window: BrowserWindow | null, channel: string, ...args: unknown[]): boolean {
  if (isAppQuitting || !window || window.isDestroyed() || window.webContents.isDestroyed()) {
    return false
  }

  try {
    const frame = window.webContents.mainFrame
    if (frame.isDestroyed() || frame.detached) {
      return false
    }
    frame.send(channel, ...args)
    return true
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    if (!message.includes('Render frame was disposed')) {
      console.warn(`Failed to send ${channel}:`, error)
    }
    return false
  }
}

function broadcastMemoryDiagnosticsStatus(): void {
  if (!memoryDiagnosticsService || !mainWindow || mainWindow.isDestroyed()) {
    return
  }
  mainWindow.webContents.send('diagnostics:status', memoryDiagnosticsService.getStatus())
}

function sendRendererSnapshotRequest(request: MemoryDiagnosticsSnapshotRequest): boolean {
  if (!mainWindow || mainWindow.isDestroyed()) {
    return false
  }
  mainWindow.webContents.send('diagnostics:requestRendererSnapshot', request)
  return true
}

function logMemoryDiagnosticsMainEvent(
  name: string,
  details?: Record<string, unknown>,
  options: { captureSample?: boolean } = {}
): void {
  if (!memoryDiagnosticsService) return
  void memoryDiagnosticsService.logEvent({
    name,
    source: 'main',
    details: details ?? null
  }, options)
}

function getMemoryDiagnosticsStatusSnapshot() {
  if (memoryDiagnosticsService) {
    return memoryDiagnosticsService.getStatus()
  }
  const logsDir = join(app.getPath('userData'), 'logs')
  return {
    enabled: false,
    sampleIntervalMs: MEMORY_DIAGNOSTICS_SAMPLE_INTERVAL_MS,
    currentLogPath: join(logsDir, 'memory-diagnostics-current.csv'),
    previousLogPath: join(logsDir, 'memory-diagnostics-prev.csv'),
    hasCurrentLog: false,
    hasPreviousLog: false,
    sessionStartedAt: null
  }
}

function normalizeMemoryDiagnosticsEventPayload(rawPayload: unknown): MemoryDiagnosticsEventPayload | null {
  if (!rawPayload || typeof rawPayload !== 'object') return null
  const payload = rawPayload as MemoryDiagnosticsEventPayload
  if (typeof payload.name !== 'string' || payload.name.trim().length === 0) return null
  if (payload.source !== 'main' && payload.source !== 'renderer') return null
  const details = payload.details
  return {
    name: payload.name.trim(),
    source: payload.source,
    details: details && typeof details === 'object' && !Array.isArray(details)
      ? details
      : null
  }
}

function stripEnvQuotes(value: string): string {
  if (value.length >= 2) {
    const first = value[0]
    const last = value[value.length - 1]
    if ((first === '"' && last === '"') || (first === '\'' && last === '\'')) {
      return value.slice(1, -1)
    }
  }
  return value
}

function stripInlineEnvComment(value: string): string {
  for (let index = 0; index < value.length; index += 1) {
    if (value[index] !== '#') continue
    if (index === 0) return ''
    if (/\s/.test(value[index - 1])) {
      return value.slice(0, index).trimEnd()
    }
  }
  return value
}

function parseEnvFile(content: string): Record<string, string> {
  const out: Record<string, string> = {}
  const lines = content.split(/\r?\n/)

  for (const rawLine of lines) {
    const line = rawLine.trim()
    if (!line || line.startsWith('#')) continue

    const equalsIndex = line.indexOf('=')
    if (equalsIndex <= 0) continue

    const key = line.slice(0, equalsIndex).trim()
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) continue

    const rawValue = line.slice(equalsIndex + 1).trim()
    const unquotedValue = stripEnvQuotes(rawValue)
    const value = rawValue === unquotedValue
      ? stripInlineEnvComment(unquotedValue)
      : unquotedValue
    out[key] = value
  }

  return out
}

function loadMainProcessEnvLocal(): void {
  const candidates = [
    join(process.cwd(), '.env.local'),
    join(__dirname, '../../.env.local')
  ]

  for (const envPath of candidates) {
    if (!existsSync(envPath)) continue

    try {
      const parsed = parseEnvFile(readFileSync(envPath, 'utf8'))
      for (const [key, value] of Object.entries(parsed)) {
        if (process.env[key] == null) {
          process.env[key] = value
        }
      }
      return
    } catch (error) {
      console.warn(`Failed to parse env file at ${envPath}:`, error)
    }
  }
}

loadMainProcessEnvLocal()
const LASTFM_API_KEY = (process.env.LASTFM_API_KEY ?? '').trim()
const LASTFM_SHARED_SECRET = (process.env.LASTFM_SHARED_SECRET ?? '').trim()

function resolveSafeReleaseUrl(candidateUrl: unknown): string {
  if (typeof candidateUrl !== 'string') {
    return RELEASES_PAGE_URL
  }

  const trimmed = candidateUrl.trim()
  if (trimmed.length === 0) {
    return RELEASES_PAGE_URL
  }

  try {
    const parsedUrl = new URL(trimmed)
    const normalizedPath = parsedUrl.pathname.replace(/\/+$/, '').toLowerCase()
    const isPathAllowed = normalizedPath === RELEASES_URL_PATH_PREFIX
      || normalizedPath.startsWith(`${RELEASES_URL_PATH_PREFIX}/`)

    if (parsedUrl.protocol !== 'https:') {
      return RELEASES_PAGE_URL
    }
    if (parsedUrl.hostname.toLowerCase() !== RELEASES_URL_HOSTNAME) {
      return RELEASES_PAGE_URL
    }
    if (parsedUrl.port.length > 0) {
      return RELEASES_PAGE_URL
    }
    if (!isPathAllowed) {
      return RELEASES_PAGE_URL
    }
    return parsedUrl.toString()
  } catch {
    return RELEASES_PAGE_URL
  }
}

function sendMiniPlayerCommand(command: MiniPlayerCommand): void {
  if (mainWindow && !mainWindow.isDestroyed()) {
    mainWindow.webContents.send('mini-player:command', command)
  }
}

const lastFmService = new LastFmService({
  config: lastFmConfig,
  apiKey: LASTFM_API_KEY,
  sharedSecret: LASTFM_SHARED_SECRET,
  openExternal: async (url: string) => {
    await shell.openExternal(url)
  },
  onConfigChange: async (config) => {
    lastFmConfig = {
      ...config,
      profiles: config.profiles.map((profile) => ({
        ...profile,
        pendingScrobbles: [...profile.pendingScrobbles]
      }))
    }
    await persistLastFmConfig(lastFmConfig)
  },
  onStatusChange: () => {
    broadcastLastFmStatus()
    const status = lastFmService.getStatus()
    logMemoryDiagnosticsMainEvent('lastfm_status_changed', {
      enabled: status.enabled,
      connected: status.connected,
      usingCustomEndpoint: status.usingCustomEndpoint,
      apiBaseUrl: status.apiBaseUrl,
      activeProfileId: status.activeProfileId,
      authPending: status.authPending,
      pendingScrobbles: status.pendingScrobbles,
      username: status.username,
      statusMessage: status.statusMessage,
      lastError: status.lastError
    })
  }
})

const lyricsService = new LyricsService({
  enabled: lyricsOnlineEnabled,
  appVersion: app.getVersion(),
  lrclibBaseUrl: lyricsLrclibBaseUrl,
  onStatusChange: () => {
    broadcastLyricsStatus()
    const status = lyricsService.getStatus()
    logMemoryDiagnosticsMainEvent('lyrics_status_changed', {
      enabled: status.enabled,
      provider: status.provider,
      lrclibBaseUrl: status.lrclibBaseUrl,
      statusMessage: status.statusMessage,
      lastError: status.lastError
    })
  }
})

const SCOPE_POPOUT_DEFAULTS: Record<ScopeKind, {
  title: string
  width: number
  height: number
  minWidth: number
  minHeight: number
}> = {
  spectrum: {
    title: 'Astra Spectrum',
    width: 760,
    height: 320,
    minWidth: 420,
    minHeight: 220,
  },
  oscilloscope: {
    title: 'Astra Oscilloscope',
    width: 760,
    height: 320,
    minWidth: 420,
    minHeight: 220,
  },
  vectorscope: {
    title: 'Astra Vectorscope',
    width: 440,
    height: 440,
    minWidth: 300,
    minHeight: 300,
  },
  spectrogram: {
    title: 'Astra Spectrogram',
    width: 760,
    height: 320,
    minWidth: 420,
    minHeight: 220,
  },
  vumeter: {
    title: 'Astra VU Meter',
    width: 480,
    height: 240,
    minWidth: 320,
    minHeight: 180,
  },
  lufsmeter: {
    title: 'Astra LUFS Meter',
    width: 480,
    height: 320,
    minWidth: 112,
    minHeight: 220,
  },
  waveform: {
    title: 'Astra Waveform',
    width: 760,
    height: 320,
    minWidth: 420,
    minHeight: 220,
  },
}

// Supported audio formats
const AUDIO_EXTENSIONS = ['mp3', 'flac', 'wav', 'ogg', 'aac', 'm4a', 'opus', 'wma', 'aiff', 'alac', 'ape', 'wv', 'iamf', 'mp4']
const AUDIO_EXTENSION_SET = new Set(AUDIO_EXTENSIONS.map((extension) => `.${extension}`))
const AUDIO_FILTERS = [
  {
    name: 'Audio Files',
    extensions: AUDIO_EXTENSIONS
  }
]

const hasSingleInstanceLock = app.requestSingleInstanceLock()
if (!hasSingleInstanceLock) {
  app.quit()
}

function normalizeAssociatedOpenPath(rawPath: unknown): string | null {
  if (typeof rawPath !== 'string') {
    return null
  }

  const trimmed = rawPath.trim()
  if (!trimmed || trimmed.startsWith('-')) {
    return null
  }

  let normalizedPath = trimmed
  if ((normalizedPath.startsWith('"') && normalizedPath.endsWith('"'))
    || (normalizedPath.startsWith('\'') && normalizedPath.endsWith('\''))) {
    normalizedPath = normalizedPath.slice(1, -1).trim()
  }
  if (!normalizedPath) {
    return null
  }

  const extension = extname(normalizedPath).toLowerCase()
  if (!AUDIO_EXTENSION_SET.has(extension)) {
    return null
  }
  if (!existsSync(normalizedPath)) {
    return null
  }
  return normalizedPath
}

function parseAssociatedOpenPathsFromArgv(argv: string[]): string[] {
  if (!Array.isArray(argv) || argv.length === 0) {
    return []
  }

  const uniquePaths = new Set<string>()
  for (const candidate of argv) {
    const normalizedPath = normalizeAssociatedOpenPath(candidate)
    if (normalizedPath) {
      uniquePaths.add(normalizedPath)
    }
  }
  return [...uniquePaths]
}

function canDispatchAssociatedOpenFiles(): boolean {
  if (!associatedOpenRendererReady) {
    return false
  }
  if (!mainWindow || mainWindow.isDestroyed()) {
    return false
  }
  if (mainWindow.webContents.isDestroyed()) {
    return false
  }
  return true
}

function flushAssociatedOpenFiles(): void {
  if (!canDispatchAssociatedOpenFiles()) {
    return
  }
  if (associatedOpenPendingPaths.length === 0) {
    return
  }

  const paths = [...associatedOpenPendingPaths]
  associatedOpenPendingPaths.length = 0
  mainWindow!.webContents.send('associated-open-files', paths)
}

function queueAssociatedOpenFiles(paths: string[]): void {
  if (paths.length === 0) {
    return
  }

  for (const path of paths) {
    if (associatedOpenPendingPaths.includes(path)) {
      continue
    }
    associatedOpenPendingPaths.push(path)
  }
  flushAssociatedOpenFiles()
}

function focusMainWindow(): void {
  if (!mainWindow || mainWindow.isDestroyed()) {
    return
  }
  if (mainWindow.isMinimized()) {
    mainWindow.restore()
  }
  mainWindow.show()
  mainWindow.focus()
}

function focusOrCreateMainWindow(): void {
  if (!mainWindow || mainWindow.isDestroyed()) {
    createWindow()
    return
  }
  focusMainWindow()
}

function getMiniWindowState(): MiniPlayerWindowState {
  const isOpen = Boolean(miniWindow && !miniWindow.isDestroyed())
  const alwaysOnTop = isOpen
    ? miniWindow!.isAlwaysOnTop()
    : miniWindowPrefs?.alwaysOnTop ?? true
  const visualizerMode = normalizeMiniPlayerVisualizerMode(miniWindowPrefs?.visualizerMode)

  return { isOpen, alwaysOnTop, visualizerMode }
}

function isTrayAvailable(): boolean {
  return Boolean(appTray && !appTray.isDestroyed())
}

function isMainWindowPresented(): boolean {
  return Boolean(
    mainWindow
    && !mainWindow.isDestroyed()
    && mainWindow.isVisible()
    && !mainWindow.isMinimized()
  )
}

function closeTransientPopoutWindows(): void {
  if (lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed()) {
    lyricsPopoutWindow.close()
  }
  closeAllScopePopoutWindows()
}

function hideMainWindowToTray(): void {
  if (!mainWindow || mainWindow.isDestroyed()) return
  if (mainWindowPersistTimer !== null) {
    clearTimeout(mainWindowPersistTimer)
    mainWindowPersistTimer = null
  }
  void persistMainWindowPrefs()
  closeTransientPopoutWindows()
  mainWindow.hide()
  refreshTrayMenu()
}

function toggleMainWindowFromTray(): void {
  if (isMainWindowPresented()) {
    hideMainWindowToTray()
    return
  }
  focusOrCreateMainWindow()
  refreshTrayMenu()
}

function sendTrayRendererCommand(command: TrayRendererCommand, showMainWindow = false): void {
  if (showMainWindow) {
    focusOrCreateMainWindow()
  }

  if (
    trayRendererReady
    && mainWindow
    && !mainWindow.isDestroyed()
    && !mainWindow.webContents.isDestroyed()
  ) {
    mainWindow.webContents.send('tray-controls:command', command)
    return
  }

  pendingTrayRendererCommands.enqueue(command)
}

function flushPendingTrayRendererCommands(): void {
  const targetWindow = mainWindow
  if (
    !trayRendererReady
    || !targetWindow
    || targetWindow.isDestroyed()
    || targetWindow.webContents.isDestroyed()
  ) {
    return
  }

  pendingTrayRendererCommands.flush((command) => {
    targetWindow.webContents.send('tray-controls:command', command)
  })
}

function requestTraySleepTimerRefresh(): void {
  if (trayMinuteRefreshTimer !== null) {
    clearTimeout(trayMinuteRefreshTimer)
    trayMinuteRefreshTimer = null
  }

  const expiresAtMs = latestTrayRendererState.sleepTimerExpiresAtMs
  const nowMs = Date.now()
  if (!isTrayAvailable() || expiresAtMs === null || expiresAtMs <= nowMs) return

  const displayedMinutes = Math.max(1, Math.ceil((expiresAtMs - nowMs) / 60_000))
  const nextBoundaryMs = expiresAtMs - ((displayedMinutes - 1) * 60_000)
  const delayMs = Math.max(250, nextBoundaryMs - nowMs + 50)
  trayMinuteRefreshTimer = setTimeout(() => {
    trayMinuteRefreshTimer = null
    refreshTrayMenu()
  }, delayMs)
}

function createNativeTrayMenu(model: ReturnType<typeof buildTrayMenuModel>): Electron.Menu {
  const playbackItems: MenuItemConstructorOptions[] = [
    {
      label: 'Previous',
      enabled: model.playbackEnabled,
      click: () => sendMiniPlayerCommand({ type: 'playPrevious' }),
    },
    {
      label: model.playbackToggleLabel,
      enabled: model.playbackEnabled,
      click: () => sendMiniPlayerCommand({ type: 'togglePlay' }),
    },
    {
      label: 'Next',
      enabled: model.playbackEnabled,
      click: () => sendMiniPlayerCommand({ type: 'playNext' }),
    },
    { type: 'separator' },
    {
      label: 'Favorite Current Track',
      type: 'checkbox',
      checked: model.favoriteChecked,
      enabled: model.playbackEnabled,
      click: () => sendMiniPlayerCommand({ type: 'toggleFavoriteCurrent' }),
    },
    {
      label: 'Shuffle',
      type: 'checkbox',
      checked: model.shuffleChecked,
      enabled: model.rendererReady,
      click: () => sendMiniPlayerCommand({ type: 'toggleShuffle' }),
    },
    {
      label: model.repeatLabel,
      enabled: model.rendererReady,
      click: () => sendMiniPlayerCommand({ type: 'toggleRepeat' }),
    },
  ]

  const template: MenuItemConstructorOptions[] = [
    {
      label: model.nowPlayingLabel,
      click: () => {
        if (model.hasCurrentTrack) {
          sendTrayRendererCommand({ type: 'reveal-current-track' }, true)
        } else {
          focusOrCreateMainWindow()
        }
      },
    },
    {
      label: model.mainWindowActionLabel,
      click: toggleMainWindowFromTray,
    },
    { type: 'separator' },
    {
      label: 'Playback',
      submenu: playbackItems,
    },
    {
      label: model.sleepTimerLabel,
      submenu: [
        ...([15, 30, 45, 60] as const).map((minutes): MenuItemConstructorOptions => ({
          label: `${minutes} minutes`,
          enabled: model.sleepTimerCanStart,
          click: () => sendTrayRendererCommand({ type: 'start-sleep-timer', minutes }),
        })),
        { type: 'separator' },
        {
          label: 'Cancel Timer',
          enabled: model.sleepTimerActive && model.rendererReady,
          click: () => sendTrayRendererCommand({ type: 'cancel-sleep-timer' }),
        },
      ],
    },
    { type: 'separator' },
    {
      label: 'Show Mini Player',
      type: 'checkbox',
      checked: model.miniPlayerOpen,
      enabled: model.miniPlayerEnabled,
      click: () => {
        if (model.miniPlayerOpen) {
          if (miniWindow && !miniWindow.isDestroyed()) miniWindow.close()
        } else {
          void createMiniPlayerWindow()
        }
      },
    },
    { type: 'separator' },
    {
      label: 'Pause Global Hotkeys',
      type: 'checkbox',
      checked: model.hotkeysPaused,
      enabled: model.hotkeysCanPause,
      click: () => sendTrayRendererCommand({
        type: 'set-global-hotkeys-suspended',
        suspended: !model.hotkeysPaused,
      }),
    },
    { type: 'separator' },
    {
      label: 'Settings…',
      click: () => sendTrayRendererCommand({
        type: 'open-settings',
        section: 'appearance',
      }, true),
    },
    {
      label: 'Quit Astra',
      click: () => {
        isAppQuitting = true
        app.quit()
      },
    },
  ]

  return Menu.buildFromTemplate(template)
}

function refreshTrayMenu(): void {
  if (!isTrayAvailable()) {
    requestTraySleepTimerRefresh()
    return
  }

  const model = buildTrayMenuModel({
    mainWindowVisible: isMainWindowPresented(),
    miniPlayerOpen: getMiniWindowState().isOpen,
    rendererReady: trayRendererReady,
    snapshot: latestMiniPlayerSnapshot,
    rendererState: latestTrayRendererState,
    nowMs: Date.now(),
  })
  const stateKey = createTrayMenuStateKey(model)

  appTray!.setToolTip(model.tooltip)
  if (stateKey !== latestTrayMenuStateKey) {
    appTray!.setContextMenu(createNativeTrayMenu(model))
    latestTrayMenuStateKey = stateKey
  }
  requestTraySleepTimerRefresh()
}

function resolveTrayAssetPath(): string {
  const fileName = process.platform === 'darwin'
    ? 'astraTrayTemplate.png'
    : process.platform === 'win32'
      ? 'astra-tray.ico'
      : 'astra-tray.png'
  const directory = app.isPackaged
    ? join(process.resourcesPath, 'tray')
    : join(app.getAppPath(), 'resources', 'tray')
  return join(directory, fileName)
}

function destroyAppTray(): void {
  if (trayMinuteRefreshTimer !== null) {
    clearTimeout(trayMinuteRefreshTimer)
    trayMinuteRefreshTimer = null
  }
  if (appTray && !appTray.isDestroyed()) {
    appTray.destroy()
  }
  appTray = null
  latestTrayMenuStateKey = null
}

function createAppTray(): void {
  if (isTrayAvailable()) {
    refreshTrayMenu()
    return
  }

  const image = nativeImage.createFromPath(resolveTrayAssetPath())
  if (image.isEmpty()) {
    console.warn('Astra tray icon asset is unavailable.')
    return
  }
  if (process.platform === 'darwin') {
    image.setTemplateImage(true)
  }

  appTray = new Tray(image)
  if (process.platform !== 'darwin') {
    appTray.on('click', toggleMainWindowFromTray)
  }
  refreshTrayMenu()
}

function syncAppTrayLifecycle(): void {
  if (desktopIntegrationPrefs.trayEnabled) {
    createAppTray()
  } else {
    destroyAppTray()
  }
}

async function updateDesktopIntegrationPrefs(
  patch: Partial<DesktopIntegrationPrefs>
): Promise<DesktopIntegrationPrefs> {
  desktopIntegrationPrefs = normalizeDesktopIntegrationPrefs({
    ...desktopIntegrationPrefs,
    ...patch,
  })
  desktopIntegrationPrefs = await saveDesktopIntegrationPrefs(desktopIntegrationPrefs)
  syncAppTrayLifecycle()
  return { ...desktopIntegrationPrefs }
}

function getLyricsPopoutWindowState(): LyricsPopoutWindowState {
  return {
    isOpen: Boolean(lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed())
  }
}

function getAppBuildInfo(): AppBuildInfo {
  const buildMetadata = resolveBuildMetadata()
  const commitHash = buildMetadata.commitHash

  return {
    version: app.getVersion(),
    commitHash,
    shortCommitHash: commitHash ? commitHash.slice(0, 7) : null,
    isDirty: commitHash ? buildMetadata.isDirty : false
  }
}

function normalizeScopeKind(value: unknown): ScopeKind | null {
  return isScopeKind(value) ? value : null
}

function getScopePopoutWindow(scope: ScopeKind): BrowserWindow | null {
  const candidate = scopePopoutWindows[scope]
  if (!candidate || candidate.isDestroyed()) {
    return null
  }
  return candidate
}

function getScopePopoutState(): ScopePopoutState {
  return { ...scopePopoutState }
}

function setScopePopoutOpenState(scope: ScopeKind, isOpen: boolean): void {
  if (scopePopoutState[scope] === isOpen) return
  scopePopoutState = {
    ...scopePopoutState,
    [scope]: isOpen
  }
  broadcastScopePopoutState()
}

function resolveScopePopoutPosition(scope: ScopeKind): Pick<Electron.BrowserWindowConstructorOptions, 'x' | 'y'> {
  const main = mainWindow
  if (!main || main.isDestroyed()) {
    return {}
  }

  const defaults = SCOPE_POPOUT_DEFAULTS[scope]
  const bounds = main.getBounds()
  const offsets: Record<ScopeKind, { x: number; y: number }> = {
    spectrum: { x: 52, y: 56 },
    oscilloscope: { x: 88, y: 88 },
    vectorscope: { x: 120, y: 120 },
    spectrogram: { x: 152, y: 152 },
    vumeter: { x: 184, y: 184 },
    lufsmeter: { x: 216, y: 216 },
    waveform: { x: 248, y: 248 },
  }

  const targetX = bounds.x + offsets[scope].x
  const targetY = bounds.y + offsets[scope].y
  const matchingDisplay = screen.getDisplayMatching({
    x: targetX,
    y: targetY,
    width: defaults.width,
    height: defaults.height,
  })
  const workArea = matchingDisplay.workArea

  return {
    x: Math.max(workArea.x, Math.min(targetX, workArea.x + workArea.width - defaults.width)),
    y: Math.max(workArea.y, Math.min(targetY, workArea.y + workArea.height - defaults.height)),
  }
}

function broadcastScopePopoutState(): void {
  const payload = getScopePopoutState()
  if (mainWindow && !mainWindow.isDestroyed()) {
    mainWindow.webContents.send('scope-popout:state', payload)
  }

  for (const scope of SCOPE_KINDS) {
    const scopeWindow = getScopePopoutWindow(scope)
    if (scopeWindow) {
      scopeWindow.webContents.send('scope-popout:state', payload)
    }
  }
}

function parseMetaBoolean(value: string | null, fallback: boolean): boolean {
  if (value === '1') return true
  if (value === '0') return false
  return fallback
}

async function loadMemoryDiagnosticsEnabledFromMeta(): Promise<boolean> {
  const enabled = parseMetaBoolean(library.getAppMeta(MEMORY_DIAGNOSTICS_ENABLED_META_KEY), false)
  const normalizedStoredValue = enabled ? '1' : '0'
  if (library.getAppMeta(MEMORY_DIAGNOSTICS_ENABLED_META_KEY) !== normalizedStoredValue) {
    try {
      await library.setAppMeta(MEMORY_DIAGNOSTICS_ENABLED_META_KEY, normalizedStoredValue)
    } catch (error) {
      console.warn('Failed to persist normalized memory diagnostics setting:', error)
    }
  }
  return enabled
}

async function loadLibraryDiagnosticsEnabledFromMeta(): Promise<boolean> {
  const enabled = parseMetaBoolean(library.getAppMeta(LIBRARY_DIAGNOSTICS_ENABLED_META_KEY), false)
  const normalizedStoredValue = enabled ? '1' : '0'
  if (library.getAppMeta(LIBRARY_DIAGNOSTICS_ENABLED_META_KEY) !== normalizedStoredValue) {
    try {
      await library.setAppMeta(LIBRARY_DIAGNOSTICS_ENABLED_META_KEY, normalizedStoredValue)
    } catch (error) {
      console.warn('Failed to persist normalized library diagnostics setting:', error)
    }
  }
  return enabled
}

async function loadReplayGainScanEnabledFromMeta(): Promise<boolean> {
  const enabled = parseMetaBoolean(library.getAppMeta(REPLAYGAIN_SCAN_ENABLED_META_KEY), false)
  library.setReplayGainScanEnabled(enabled)

  const normalizedStoredValue = enabled ? '1' : '0'
  if (library.getAppMeta(REPLAYGAIN_SCAN_ENABLED_META_KEY) !== normalizedStoredValue) {
    try {
      await library.setAppMeta(REPLAYGAIN_SCAN_ENABLED_META_KEY, normalizedStoredValue)
    } catch (error) {
      console.warn('Failed to persist normalized ReplayGain scan setting:', error)
    }
  }

  return enabled
}





function normalizeOptionalMetaText(value: string | null): string | null {
  if (value == null) return null
  const normalized = value.trim()
  return normalized.length > 0 ? normalized : null
}

function createOfficialLastFmProfile(
  sessionKey: string | null = null,
  username: string | null = null,
  pendingScrobbles = sanitizePendingScrobbles([]),
  enabled = false
): LastFmProfileConfig {
  return {
    id: LASTFM_OFFICIAL_PROFILE_ID,
    kind: 'official',
    protocol: 'lastfm2',
    name: 'Official Last.fm',
    apiBaseUrl: LASTFM_OFFICIAL_API_BASE_URL,
    enabled,
    sessionKey,
    username,
    pendingScrobbles
  }
}

function normalizeLastFmProfileName(value: unknown, fallback: string): string {
  if (typeof value !== 'string') return fallback
  const normalized = value.replace(/\s+/g, ' ').trim()
  return normalized.length > 0 ? normalized.slice(0, 80) : fallback
}

function normalizeLastFmProfileEnabled(record: Record<string, unknown>, defaultEnabled: boolean): boolean {
  return typeof record.enabled === 'boolean' ? record.enabled : defaultEnabled
}

function normalizeLastFmProfilesFromMeta(raw: unknown, legacyActiveProfileId: string): LastFmProfileConfig[] | null {
  if (!Array.isArray(raw)) return null

  const customProfiles: LastFmProfileConfig[] = []
  let officialProfile = createOfficialLastFmProfile(null, null, sanitizePendingScrobbles([]), legacyActiveProfileId === LASTFM_OFFICIAL_PROFILE_ID)
  const usedIds = new Set<string>([LASTFM_OFFICIAL_PROFILE_ID])

  for (const item of raw) {
    if (!item || typeof item !== 'object' || Array.isArray(item)) continue
    const record = item as Record<string, unknown>
    const sessionKey = normalizeOptionalMetaText(typeof record.sessionKey === 'string' ? record.sessionKey : null)
    const username = normalizeOptionalMetaText(typeof record.username === 'string' ? record.username : null)
    const pendingScrobbles = sanitizePendingScrobbles(record.pendingScrobbles)

    if (record.kind === 'official' || record.id === LASTFM_OFFICIAL_PROFILE_ID) {
      officialProfile = createOfficialLastFmProfile(
        sessionKey,
        username,
        pendingScrobbles,
        normalizeLastFmProfileEnabled(record, legacyActiveProfileId === LASTFM_OFFICIAL_PROFILE_ID)
      )
      continue
    }

    if (record.kind !== 'custom') continue
    const protocol = normalizeLastFmScrobbleProtocol(record.protocol)
    const apiBaseUrl = protocol === 'listenbrainz'
      ? parseListenBrainzApiBaseUrl(record.apiBaseUrl)
      : parseLastFmApiBaseUrl(record.apiBaseUrl)
    if (!apiBaseUrl) continue
    if (protocol === 'lastfm2' && apiBaseUrl === LASTFM_OFFICIAL_API_BASE_URL) continue

    const rawId = normalizeOptionalMetaText(typeof record.id === 'string' ? record.id : null)
    const id = rawId && rawId !== LASTFM_OFFICIAL_PROFILE_ID && !usedIds.has(rawId)
      ? rawId
      : `custom-profile-${customProfiles.length + 1}`
    usedIds.add(id)
    const defaultEnabled = id === legacyActiveProfileId || rawId === legacyActiveProfileId

    customProfiles.push({
      id,
      kind: 'custom',
      protocol,
      name: normalizeLastFmProfileName(record.name, 'Custom endpoint'),
      apiBaseUrl,
      enabled: normalizeLastFmProfileEnabled(record, defaultEnabled),
      sessionKey,
      username,
      pendingScrobbles
    })
  }

  return [officialProfile, ...customProfiles]
}

function getLegacyLastFmProfile(config: LastFmServiceConfig): LastFmProfileConfig {
  return config.profiles.find((profile) => profile.enabled) ??
    config.profiles.find((profile) => profile.id === config.activeProfileId) ??
    config.profiles[0]
}

async function persistLastFmConfig(config: LastFmServiceConfig): Promise<void> {
  const activeProfile = getLegacyLastFmProfile(config)
  await library.setAppMeta(LASTFM_ENABLED_META_KEY, config.enabled ? '1' : '0')
  await library.setAppMeta(LASTFM_ACTIVE_PROFILE_ID_META_KEY, config.activeProfileId)
  await library.setAppMeta(LASTFM_PROFILES_META_KEY, JSON.stringify(config.profiles))
  await library.setAppMeta(
    LASTFM_API_BASE_URL_META_KEY,
    activeProfile.protocol === 'listenbrainz'
      ? (parseListenBrainzApiBaseUrl(activeProfile.apiBaseUrl) ?? activeProfile.apiBaseUrl)
      : normalizeLastFmApiBaseUrl(activeProfile.apiBaseUrl)
  )
  await library.setAppMeta(LASTFM_SESSION_KEY_META_KEY, activeProfile.sessionKey ?? '')
  await library.setAppMeta(LASTFM_SESSION_USERNAME_META_KEY, activeProfile.username ?? '')
  await library.setAppMeta(
    LASTFM_PENDING_SCROBBLES_META_KEY,
    JSON.stringify(activeProfile.pendingScrobbles)
  )
}

async function loadLastFmConfigFromMeta(): Promise<LastFmServiceConfig> {
  let profiles: LastFmProfileConfig[] | null = null
  let activeProfileId = normalizeOptionalMetaText(library.getAppMeta(LASTFM_ACTIVE_PROFILE_ID_META_KEY)) ?? LASTFM_OFFICIAL_PROFILE_ID
  const rawProfiles = library.getAppMeta(LASTFM_PROFILES_META_KEY)
  if (rawProfiles) {
    try {
      profiles = normalizeLastFmProfilesFromMeta(JSON.parse(rawProfiles), activeProfileId)
    } catch {
      profiles = null
    }
  }

  if (!profiles) {
    const rawApiBaseUrl = library.getAppMeta(LASTFM_API_BASE_URL_META_KEY)
    const hasStoredApiBaseUrl = rawApiBaseUrl != null && rawApiBaseUrl.trim().length > 0
    const parsedStoredApiBaseUrl = hasStoredApiBaseUrl ? parseLastFmApiBaseUrl(rawApiBaseUrl) : null
    const apiBaseUrl = parsedStoredApiBaseUrl ?? LASTFM_OFFICIAL_API_BASE_URL
    const invalidStoredApiBaseUrl = hasStoredApiBaseUrl && parsedStoredApiBaseUrl == null
    const sessionKey = invalidStoredApiBaseUrl ? null : normalizeOptionalMetaText(library.getAppMeta(LASTFM_SESSION_KEY_META_KEY))
    const username = invalidStoredApiBaseUrl ? null : normalizeOptionalMetaText(library.getAppMeta(LASTFM_SESSION_USERNAME_META_KEY))

    let pendingScrobbles = sanitizePendingScrobbles([])
    const rawPendingScrobbles = library.getAppMeta(LASTFM_PENDING_SCROBBLES_META_KEY)
    if (rawPendingScrobbles) {
      try {
        pendingScrobbles = sanitizePendingScrobbles(JSON.parse(rawPendingScrobbles))
      } catch {
        pendingScrobbles = sanitizePendingScrobbles([])
      }
    }

    if (isLastFmCustomEndpoint(apiBaseUrl)) {
      activeProfileId = 'custom-lastfm-endpoint'
      profiles = [
        createOfficialLastFmProfile(),
        {
          id: activeProfileId,
          kind: 'custom',
          protocol: 'lastfm2',
          name: 'Custom Last.fm endpoint',
          apiBaseUrl,
          enabled: Boolean(sessionKey && username) && LASTFM_API_KEY.length > 0 && LASTFM_SHARED_SECRET.length > 0,
          sessionKey,
          username,
          pendingScrobbles
        }
      ]
    } else {
      activeProfileId = LASTFM_OFFICIAL_PROFILE_ID
      profiles = [createOfficialLastFmProfile(
        sessionKey,
        username,
        pendingScrobbles,
        Boolean(sessionKey && username) && LASTFM_API_KEY.length > 0 && LASTFM_SHARED_SECRET.length > 0
      )]
    }
  }

  if (!profiles.some((profile) => profile.id === activeProfileId)) {
    activeProfileId = LASTFM_OFFICIAL_PROFILE_ID
  }

  profiles = profiles.map((profile) => {
    const connected = profile.protocol === 'listenbrainz'
      ? Boolean(profile.sessionKey)
      : Boolean(profile.sessionKey && profile.username)
    const hasRequiredApiCredentials = !lastFmProfileRequiresApiCredentials(profile) ||
      (LASTFM_API_KEY.length > 0 && LASTFM_SHARED_SECRET.length > 0)

    return {
      ...profile,
      enabled: profile.enabled && connected && hasRequiredApiCredentials
    }
  })
  const enabledStored = parseMetaBoolean(library.getAppMeta(LASTFM_ENABLED_META_KEY), false)
  const normalized: LastFmServiceConfig = {
    enabled: enabledStored,
    activeProfileId,
    profiles
  }

  const needsPersistence =
    library.getAppMeta(LASTFM_ENABLED_META_KEY) !== (normalized.enabled ? '1' : '0') ||
    library.getAppMeta(LASTFM_ACTIVE_PROFILE_ID_META_KEY) !== normalized.activeProfileId ||
    library.getAppMeta(LASTFM_PROFILES_META_KEY) !== JSON.stringify(normalized.profiles)

  if (needsPersistence) {
    try {
      await persistLastFmConfig(normalized)
    } catch (error) {
      console.warn('Failed to persist normalized Last.fm settings:', error)
    }
  }

  return normalized
}

async function applyLastFmConfig(config: LastFmServiceConfig): Promise<ReturnType<typeof lastFmService.getStatus>> {
  const normalized: LastFmServiceConfig = {
    enabled: config.enabled,
    activeProfileId: config.activeProfileId,
    profiles: config.profiles.map((profile) => ({
      ...profile,
      protocol: normalizeLastFmScrobbleProtocol(profile.protocol),
      apiBaseUrl: profile.protocol === 'listenbrainz'
        ? (parseListenBrainzApiBaseUrl(profile.apiBaseUrl) ?? profile.apiBaseUrl)
        : normalizeLastFmApiBaseUrl(profile.apiBaseUrl),
      enabled: Boolean(profile.enabled),
      pendingScrobbles: [...profile.pendingScrobbles]
    }))
  }
  lastFmConfig = normalized
  await persistLastFmConfig(lastFmConfig)
  return lastFmService.applyConfig(lastFmConfig)
}

interface PersistedLyricsConfig {
  enabled: boolean
  lrclibBaseUrl: string
}

async function persistLyricsConfig(config: PersistedLyricsConfig): Promise<void> {
  await library.setAppMeta(LYRICS_ONLINE_ENABLED_META_KEY, config.enabled ? '1' : '0')
  await library.setAppMeta(LYRICS_LRCLIB_BASE_URL_META_KEY, config.lrclibBaseUrl)
}

async function loadLyricsConfigFromMeta(): Promise<PersistedLyricsConfig> {
  const enabled = parseMetaBoolean(library.getAppMeta(LYRICS_ONLINE_ENABLED_META_KEY), false)
  const lrclibBaseUrl = parseLrclibBaseUrl(library.getAppMeta(LYRICS_LRCLIB_BASE_URL_META_KEY))
    ?? LRCLIB_OFFICIAL_BASE_URL

  const normalizedStoredValue = enabled ? '1' : '0'
  if (
    library.getAppMeta(LYRICS_ONLINE_ENABLED_META_KEY) !== normalizedStoredValue
    || library.getAppMeta(LYRICS_LRCLIB_BASE_URL_META_KEY) !== lrclibBaseUrl
  ) {
    try {
      await persistLyricsConfig({ enabled, lrclibBaseUrl })
    } catch (error) {
      console.warn('Failed to persist normalized lyrics integration setting:', error)
    }
  }

  return { enabled, lrclibBaseUrl }
}

async function applyLyricsConfig(config: PersistedLyricsConfig): Promise<ReturnType<typeof lyricsService.getStatus>> {
  const endpointChanged = config.lrclibBaseUrl !== lyricsLrclibBaseUrl
  lyricsOnlineEnabled = Boolean(config.enabled)
  lyricsLrclibBaseUrl = config.lrclibBaseUrl
  await persistLyricsConfig({
    enabled: lyricsOnlineEnabled,
    lrclibBaseUrl: lyricsLrclibBaseUrl
  })
  if (endpointChanged) {
    await library.clearLyricsCacheMisses()
  }
  return lyricsService.applyConfig(lyricsOnlineEnabled, lyricsLrclibBaseUrl)
}

function normalizeLyricsTrackQuery(rawQuery: unknown): LyricsTrackQuery | null {
  if (!rawQuery || typeof rawQuery !== 'object' || Array.isArray(rawQuery)) return null
  const record = rawQuery as Record<string, unknown>

  if (typeof record.path !== 'string') return null
  if (typeof record.title !== 'string') return null
  if (typeof record.artist !== 'string') return null

  return {
    path: record.path,
    title: record.title,
    artist: record.artist,
    album: typeof record.album === 'string' ? record.album : undefined,
    durationSeconds: typeof record.durationSeconds === 'number' ? record.durationSeconds : undefined
  }
}

function normalizeLyricsTrackPaths(rawTrackPaths: unknown): string[] {
  if (!Array.isArray(rawTrackPaths)) return []
  const normalized = rawTrackPaths
    .map((value) => (typeof value === 'string' ? value.trim() : ''))
    .filter((value) => value.length > 0)
  return Array.from(new Set(normalized))
}

function normalizeLyricsOffsetMs(rawOffsetMs: unknown): number | null {
  if (typeof rawOffsetMs !== 'number' || !Number.isFinite(rawOffsetMs)) return null
  return Math.trunc(rawOffsetMs)
}

function normalizeLyricsImportFormat(rawFormat: unknown): LyricsFormat {
  return rawFormat === 'xlrc' || rawFormat === 'plain' || rawFormat === 'lrc' ? rawFormat : 'lrc'
}

async function createScopePopoutWindow(scope: ScopeKind): Promise<void> {
  const existing = getScopePopoutWindow(scope)
  if (existing) {
    if (existing.isMinimized()) {
      existing.restore()
    }
    existing.focus()
    setScopePopoutOpenState(scope, true)
    return
  }

  const defaults = SCOPE_POPOUT_DEFAULTS[scope]
  const position = resolveScopePopoutPosition(scope)

  const scopeWindow = new BrowserWindow({
    width: defaults.width,
    height: defaults.height,
    minWidth: defaults.minWidth,
    minHeight: defaults.minHeight,
    frame: false,
    transparent: false,
    backgroundColor: '#05070c',
    autoHideMenuBar: true,
    resizable: true,
    maximizable: false,
    fullscreenable: false,
    title: defaults.title,
    ...position,
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      sandbox: false,
      contextIsolation: true,
      nodeIntegration: false,
      backgroundThrottling: false
    }
  })
  scopePopoutWindows[scope] = scopeWindow
  setScopePopoutOpenState(scope, true)
  logMemoryDiagnosticsMainEvent('window_opened', {
    windowType: 'scope_popout',
    scope
  })

  scopeWindow.on('ready-to-show', () => {
    scopeWindow.show()
  })

  scopeWindow.on('closed', () => {
    scopePopoutWindows[scope] = null
    setScopePopoutOpenState(scope, false)
    logMemoryDiagnosticsMainEvent('window_closed', {
      windowType: 'scope_popout',
      scope
    })
  })

  scopeWindow.webContents.on('did-finish-load', () => {
    const latestChunk = latestScopePopoutChunks[scope]
    if (latestChunk) {
      scopeWindow.webContents.send('scope-popout:chunk', latestChunk)
    }
    broadcastScopePopoutState()
  })

  if (isDev && process.env['ELECTRON_RENDERER_URL']) {
    await scopeWindow.loadURL(`${process.env['ELECTRON_RENDERER_URL']}?window=scope-popout&scope=${scope}`)
  } else {
    await scopeWindow.loadFile(join(__dirname, '../renderer/index.html'), {
      query: { window: 'scope-popout', scope }
    })
  }
}

function recallScopePopoutWindow(scope: ScopeKind): void {
  const scopeWindow = getScopePopoutWindow(scope)
  if (scopeWindow) {
    scopeWindow.close()
    return
  }

  setScopePopoutOpenState(scope, false)
}

function closeAllScopePopoutWindows(): void {
  for (const scope of SCOPE_KINDS) {
    const scopeWindow = getScopePopoutWindow(scope)
    if (scopeWindow) {
      scopeWindow.close()
    }
  }
}

function applyRuntimeIconImage(image: Electron.NativeImage): void {
  if (process.platform === 'darwin') {
    app.dock?.setIcon(image)
    return
  }

  if (mainWindow && !mainWindow.isDestroyed()) {
    mainWindow.setIcon(image)
  }

  if (miniWindow && !miniWindow.isDestroyed()) {
    miniWindow.setIcon(image)
  }

  if (lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed()) {
    lyricsPopoutWindow.setIcon(image)
  }

  for (const scope of SCOPE_KINDS) {
    const scopeWindow = getScopePopoutWindow(scope)
    if (scopeWindow) {
      scopeWindow.setIcon(image)
    }
  }
}

interface RuntimeIconImageSetEntry {
  size: number
  dataUrl: string
}

function isRuntimeIconDataUrl(value: unknown): value is string {
  return typeof value === 'string' &&
    value.startsWith(RUNTIME_ICON_DATA_URL_PREFIX) &&
    value.length <= MAX_RUNTIME_ICON_DATA_URL_LENGTH
}

function createRuntimeIconImageFromDataUrl(dataUrl: string): Electron.NativeImage | null {
  const image = nativeImage.createFromDataURL(dataUrl)
  if (image.isEmpty()) return null

  return image
}

function normalizeRuntimeIconImageSetPayload(payload: unknown): RuntimeIconImageSetEntry[] | null {
  if (!payload || typeof payload !== 'object' || Array.isArray(payload)) return null

  const images = (payload as Record<string, unknown>).images
  if (!Array.isArray(images) || images.length === 0 || images.length > MAX_RUNTIME_ICON_IMAGE_SET_IMAGES) {
    return null
  }

  const entries: RuntimeIconImageSetEntry[] = []
  const seenSizes = new Set<number>()
  let totalDataUrlLength = 0

  for (const image of images) {
    if (!image || typeof image !== 'object' || Array.isArray(image)) return null

    const record = image as Record<string, unknown>
    const size = record.size
    const dataUrl = record.dataUrl
    if (
      !Number.isInteger(size) ||
      typeof size !== 'number' ||
      size < MIN_RUNTIME_ICON_IMAGE_SIZE ||
      size > MAX_RUNTIME_ICON_IMAGE_SIZE ||
      seenSizes.has(size) ||
      !isRuntimeIconDataUrl(dataUrl)
    ) {
      return null
    }

    totalDataUrlLength += dataUrl.length
    if (totalDataUrlLength > MAX_RUNTIME_ICON_IMAGE_SET_DATA_URL_LENGTH) return null

    seenSizes.add(size)
    entries.push({ size, dataUrl })
  }

  return entries.sort((left, right) => left.size - right.size)
}

function createRuntimeIconImageFromImageSet(entries: RuntimeIconImageSetEntry[]): Electron.NativeImage | null {
  if (entries.length === 0) return null

  const sortedEntries = [...entries].sort((left, right) => right.size - left.size)
  const [baseEntry, ...alternateEntries] = sortedEntries
  if (!baseEntry) return null

  const image = nativeImage.createFromDataURL(baseEntry.dataUrl)
  if (image.isEmpty()) return null

  const baseSize = image.getSize()
  if (baseSize.width !== baseEntry.size || baseSize.height !== baseEntry.size) return null

  for (const entry of alternateEntries) {
    const representation = nativeImage.createFromDataURL(entry.dataUrl)
    if (representation.isEmpty()) return null

    const size = representation.getSize()
    if (size.width !== entry.size || size.height !== entry.size) return null

    image.addRepresentation({ dataURL: entry.dataUrl })
  }

  return image.isEmpty() ? null : image
}

function applyRuntimeIconPayload(payload: unknown): boolean {
  const image = typeof payload === 'string'
    ? (isRuntimeIconDataUrl(payload) ? createRuntimeIconImageFromDataUrl(payload) : null)
    : createRuntimeIconImageFromImageSet(normalizeRuntimeIconImageSetPayload(payload) ?? [])

  if (!image) return false

  applyRuntimeIconImage(image)
  return true
}

function broadcastMiniWindowState(): void {
  const payload = getMiniWindowState()
  if (mainWindow && !mainWindow.isDestroyed()) {
    mainWindow.webContents.send('mini-player:windowState', payload)
  }
  if (miniWindow && !miniWindow.isDestroyed()) {
    miniWindow.webContents.send('mini-player:windowState', payload)
  }
  refreshTrayMenu()
}

function broadcastLyricsPopoutWindowState(): void {
  const payload = getLyricsPopoutWindowState()
  if (mainWindow && !mainWindow.isDestroyed()) {
    mainWindow.webContents.send('lyrics-popout:windowState', payload)
  }
  if (lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed()) {
    lyricsPopoutWindow.webContents.send('lyrics-popout:windowState', payload)
  }
}

function broadcastLastFmStatus(): void {
  const payload = lastFmService.getStatus()
  sendToWindow(mainWindow, 'lastfm:status', payload)
}

function broadcastLyricsStatus(): void {
  const payload = lyricsService.getStatus()
  sendToWindow(mainWindow, 'lyrics:status', payload)
}

function broadcastSubsonicStatus(snapshot?: SubsonicStatusSnapshot): void {
  const payload = snapshot ?? subsonicStatusCache
  sendToWindow(mainWindow, 'subsonic:status', payload)
}

function setSubsonicSyncProgress(
  sourceId: number,
  progress: {
    phase: SubsonicSyncPhase
    activity: string
    current?: number | null
    total?: number | null
    detail?: string | null
  }
): void {
  subsonicSyncProgressBySourceId.set(sourceId, {
    phase: progress.phase,
    activity: progress.activity,
    current: progress.current ?? null,
    total: progress.total ?? null,
    detail: progress.detail ?? null,
    updatedAt: Date.now()
  })
  broadcastSubsonicStatus(refreshSubsonicStatusCache(subsonicSyncInFlight))
}

function clearSubsonicSyncProgress(sourceId: number): void {
  if (!subsonicSyncProgressBySourceId.has(sourceId)) return
  subsonicSyncProgressBySourceId.delete(sourceId)
  broadcastSubsonicStatus(refreshSubsonicStatusCache(subsonicSyncInFlight))
}

function computeSubsonicStatusSnapshot(isSyncing: boolean): SubsonicStatusSnapshot {
  const sources = library.listSubsonicSources().map((source) => ({
    sourceId: source.id,
    enabled: source.enabled === 1,
    status: source.last_status,
    error: source.last_error,
    lastSyncAt: source.last_sync_at,
    lastCheckedAt: source.last_checked_at,
    progress: subsonicSyncProgressBySourceId.get(source.id) ?? null
  }))

  return {
    isSyncing,
    updatedAt: Date.now(),
    sources
  }
}

function refreshSubsonicStatusCache(isSyncing: boolean = subsonicSyncInFlight): SubsonicStatusSnapshot {
  subsonicStatusCache = computeSubsonicStatusSnapshot(isSyncing)
  return subsonicStatusCache
}

function broadcastJellyfinStatus(snapshot?: JellyfinStatusSnapshot): void {
  const payload = snapshot ?? jellyfinStatusCache
  sendToWindow(mainWindow, 'jellyfin:status', payload)
}

function setJellyfinSyncProgress(
  sourceId: number,
  progress: {
    phase: JellyfinSyncPhase
    activity: string
    current?: number | null
    total?: number | null
    detail?: string | null
  }
): void {
  jellyfinSyncProgressBySourceId.set(sourceId, {
    phase: progress.phase,
    activity: progress.activity,
    current: progress.current ?? null,
    total: progress.total ?? null,
    detail: progress.detail ?? null,
    updatedAt: Date.now()
  })
  broadcastJellyfinStatus(refreshJellyfinStatusCache(jellyfinSyncInFlight))
}

function clearJellyfinSyncProgress(sourceId: number): void {
  if (!jellyfinSyncProgressBySourceId.has(sourceId)) return
  jellyfinSyncProgressBySourceId.delete(sourceId)
  broadcastJellyfinStatus(refreshJellyfinStatusCache(jellyfinSyncInFlight))
}

function computeJellyfinStatusSnapshot(isSyncing: boolean): JellyfinStatusSnapshot {
  const sources = library.listJellyfinSources().map((source) => ({
    sourceId: source.id,
    enabled: source.enabled === 1,
    status: source.last_status,
    error: source.last_error,
    lastSyncAt: source.last_sync_at,
    lastCheckedAt: source.last_checked_at,
    progress: jellyfinSyncProgressBySourceId.get(source.id) ?? null
  }))

  return {
    isSyncing,
    updatedAt: Date.now(),
    sources
  }
}

function refreshJellyfinStatusCache(isSyncing: boolean = jellyfinSyncInFlight): JellyfinStatusSnapshot {
  jellyfinStatusCache = computeJellyfinStatusSnapshot(isSyncing)
  return jellyfinStatusCache
}

function ensureSafeStorageAvailable(): void {
  if (!safeStorage.isEncryptionAvailable()) {
    throw new Error(
      'Secure credential storage is unavailable. Unlock your OS keychain and restart Astra, then retry.'
    )
  }
}

function encryptSubsonicSecret(secret: string): string {
  ensureSafeStorageAvailable()
  const encrypted = safeStorage.encryptString(secret)
  return encrypted.toString('base64')
}

function decryptSubsonicSecret(secretEncrypted: string): string {
  ensureSafeStorageAvailable()
  if (!secretEncrypted) {
    throw new Error('Stored Subsonic credential is missing.')
  }
  const encryptedBuffer = Buffer.from(secretEncrypted, 'base64')
  return safeStorage.decryptString(encryptedBuffer)
}

function requireSubsonicSourceCredentials(sourceId: number): {
  source: library.SubsonicSourceRow
  connection: { baseUrl: string; username: string; password: string }
} {
  const source = library.getSubsonicSourceById(sourceId)
  if (!source) {
    throw new Error('Subsonic source not found.')
  }

  const password = decryptSubsonicSecret(source.secret_encrypted)
  return {
    source,
    connection: {
      baseUrl: source.base_url,
      username: source.username,
      password
    }
  }
}

function toSubsonicSourcePayload(source: library.SubsonicSourcePublic): SubsonicSource {
  return {
    id: source.id,
    name: source.name,
    base_url: source.base_url,
    username: source.username,
    enabled: source.enabled,
    last_status: source.last_status,
    last_error: source.last_error,
    last_sync_at: source.last_sync_at,
    last_checked_at: source.last_checked_at,
    created_at: source.created_at,
    updated_at: source.updated_at,
    has_stored_secret: source.has_stored_secret
  }
}

function normalizeSubsonicSourceCreateInput(raw: SubsonicSourceCreateInput): {
  name: string
  baseUrl: string
  username: string
  password: string
  enabled: boolean
} {
  if (!raw || typeof raw !== 'object') {
    throw new Error('Invalid Subsonic source payload.')
  }

  const name = String(raw.name ?? '').trim()
  const baseUrl = normalizeSubsonicBaseUrl(String(raw.baseUrl ?? ''))
  const username = String(raw.username ?? '').trim()
  const password = String(raw.password ?? '')
  const enabled = Boolean(raw.enabled)

  if (!name) throw new Error('Source name is required.')
  if (!username) throw new Error('Username is required.')
  if (!password) throw new Error('Password is required.')

  return { name, baseUrl, username, password, enabled }
}

function normalizeSubsonicSourceUpdateInput(raw: SubsonicSourceUpdateInput): {
  name?: string
  baseUrl?: string
  username?: string
  password?: string
  enabled?: boolean
} {
  if (!raw || typeof raw !== 'object') {
    throw new Error('Invalid Subsonic source update payload.')
  }

  const next: {
    name?: string
    baseUrl?: string
    username?: string
    password?: string
    enabled?: boolean
  } = {}

  if (raw.name !== undefined) {
    const value = String(raw.name).trim()
    if (!value) throw new Error('Source name cannot be empty.')
    next.name = value
  }
  if (raw.baseUrl !== undefined) {
    next.baseUrl = normalizeSubsonicBaseUrl(String(raw.baseUrl))
  }
  if (raw.username !== undefined) {
    const value = String(raw.username).trim()
    if (!value) throw new Error('Username cannot be empty.')
    next.username = value
  }
  if (raw.password !== undefined) {
    const value = String(raw.password)
    if (!value) throw new Error('Password cannot be empty.')
    next.password = value
  }
  if (raw.enabled !== undefined) {
    next.enabled = Boolean(raw.enabled)
  }

  return next
}

function resolveSubsonicTestConnectionInput(input: SubsonicSourceTestInput): {
  baseUrl: string
  username: string
  password: string
} {
  if (!input || typeof input !== 'object') {
    throw new Error('Invalid Subsonic test payload.')
  }

  if (typeof input.sourceId === 'number' && Number.isInteger(input.sourceId) && input.sourceId > 0) {
    const credentials = requireSubsonicSourceCredentials(input.sourceId)
    return credentials.connection
  }

  const baseUrl = normalizeSubsonicBaseUrl(String(input.baseUrl ?? ''))
  const username = String(input.username ?? '').trim()
  const password = String(input.password ?? '')

  if (!username) throw new Error('Username is required.')
  if (!password) throw new Error('Password is required.')

  return { baseUrl, username, password }
}

function encryptJellyfinSecret(secret: string): string {
  return encryptSubsonicSecret(secret)
}

function decryptJellyfinSecret(secretEncrypted: string): string {
  ensureSafeStorageAvailable()
  if (!secretEncrypted) {
    throw new Error('Stored Jellyfin credential is missing.')
  }
  const encryptedBuffer = Buffer.from(secretEncrypted, 'base64')
  return safeStorage.decryptString(encryptedBuffer)
}

function requireJellyfinSourceCredentials(sourceId: number): {
  source: library.JellyfinSourceRow
  connection: { baseUrl: string; username: string; password: string }
} {
  const source = library.getJellyfinSourceById(sourceId)
  if (!source) {
    throw new Error('Jellyfin source not found.')
  }

  const password = decryptJellyfinSecret(source.secret_encrypted)
  return {
    source,
    connection: {
      baseUrl: source.base_url,
      username: source.username,
      password
    }
  }
}

function clearJellyfinAuthContext(sourceId: number): void {
  jellyfinAuthCacheBySourceId.delete(sourceId)
}

function isJellyfinUnauthorizedError(error: unknown): boolean {
  if (!(error instanceof Error)) return false
  const message = error.message.toLowerCase()
  return message.includes('(401)') || message.includes(' 401') || message.endsWith('401')
}

async function getJellyfinAuthContext(
  sourceId: number,
  connection: { baseUrl: string; username: string; password: string },
  options: { forceRefresh?: boolean } = {}
): Promise<{ accessToken: string; userId: string }> {
  const now = Date.now()
  if (!options.forceRefresh) {
    const cached = jellyfinAuthCacheBySourceId.get(sourceId)
    if (cached && cached.expiresAt > now) {
      return cached.authContext
    }
  }

  const authContext = await authenticateJellyfin(connection, {
    timeoutMs: 12_000,
    retries: 1
  })
  jellyfinAuthCacheBySourceId.set(sourceId, {
    authContext,
    expiresAt: now + JELLYFIN_AUTH_CACHE_TTL_MS
  })
  return authContext
}

function toJellyfinSourcePayload(source: library.JellyfinSourcePublic): JellyfinSource {
  return {
    id: source.id,
    name: source.name,
    base_url: source.base_url,
    username: source.username,
    enabled: source.enabled,
    last_status: source.last_status,
    last_error: source.last_error,
    last_sync_at: source.last_sync_at,
    last_checked_at: source.last_checked_at,
    created_at: source.created_at,
    updated_at: source.updated_at,
    has_stored_secret: source.has_stored_secret
  }
}

function normalizeJellyfinSourceCreateInput(raw: JellyfinSourceCreateInput): {
  name: string
  baseUrl: string
  username: string
  password: string
  enabled: boolean
} {
  if (!raw || typeof raw !== 'object') {
    throw new Error('Invalid Jellyfin source payload.')
  }

  const name = String(raw.name ?? '').trim()
  const baseUrl = normalizeJellyfinBaseUrl(String(raw.baseUrl ?? ''))
  const username = String(raw.username ?? '').trim()
  const password = String(raw.password ?? '')
  const enabled = Boolean(raw.enabled)

  if (!name) throw new Error('Source name is required.')
  if (!username) throw new Error('Username is required.')
  if (!password) throw new Error('Password is required.')

  return { name, baseUrl, username, password, enabled }
}

function normalizeJellyfinSourceUpdateInput(raw: JellyfinSourceUpdateInput): {
  name?: string
  baseUrl?: string
  username?: string
  password?: string
  enabled?: boolean
} {
  if (!raw || typeof raw !== 'object') {
    throw new Error('Invalid Jellyfin source update payload.')
  }

  const next: {
    name?: string
    baseUrl?: string
    username?: string
    password?: string
    enabled?: boolean
  } = {}

  if (raw.name !== undefined) {
    const value = String(raw.name).trim()
    if (!value) throw new Error('Source name cannot be empty.')
    next.name = value
  }
  if (raw.baseUrl !== undefined) {
    next.baseUrl = normalizeJellyfinBaseUrl(String(raw.baseUrl))
  }
  if (raw.username !== undefined) {
    const value = String(raw.username).trim()
    if (!value) throw new Error('Username cannot be empty.')
    next.username = value
  }
  if (raw.password !== undefined) {
    const value = String(raw.password)
    if (!value) throw new Error('Password cannot be empty.')
    next.password = value
  }
  if (raw.enabled !== undefined) {
    next.enabled = Boolean(raw.enabled)
  }

  return next
}

function resolveJellyfinTestConnectionInput(input: JellyfinSourceTestInput): {
  baseUrl: string
  username: string
  password: string
} {
  if (!input || typeof input !== 'object') {
    throw new Error('Invalid Jellyfin test payload.')
  }

  if (typeof input.sourceId === 'number' && Number.isInteger(input.sourceId) && input.sourceId > 0) {
    const credentials = requireJellyfinSourceCredentials(input.sourceId)
    return credentials.connection
  }

  const baseUrl = normalizeJellyfinBaseUrl(String(input.baseUrl ?? ''))
  const username = String(input.username ?? '').trim()
  const password = String(input.password ?? '')

  if (!username) throw new Error('Username is required.')
  if (!password) throw new Error('Password is required.')

  return { baseUrl, username, password }
}

async function setSubsonicSourceDisabledState(sourceId: number): Promise<void> {
  clearSubsonicSyncProgress(sourceId)
  await library.updateSubsonicSourceStatus(
    sourceId,
    {
      status: 'disabled',
      error: null,
      checkedAt: Date.now()
    },
    { persist: false }
  )
  await library.markSubsonicTracksAvailability(sourceId, false, 'source_disabled', { persist: false })
}

async function syncOneSubsonicSource(sourceId: number, syncSessionKey: string): Promise<boolean> {
  const source = library.getSubsonicSourceById(sourceId)
  if (!source) return false

  if (source.enabled !== 1) {
    clearSubsonicSyncProgress(sourceId)
    await setSubsonicSourceDisabledState(sourceId)
    await library.persistLibraryDatabase()
    return false
  }

  await library.updateSubsonicSourceStatus(
    sourceId,
    {
      status: 'syncing',
      error: null,
      checkedAt: Date.now()
    },
    { persist: false }
  )
  setSubsonicSyncProgress(sourceId, {
    phase: 'connecting',
    activity: 'Connecting to server...'
  })
  broadcastSubsonicStatus(refreshSubsonicStatusCache(true))

  let credentials: ReturnType<typeof requireSubsonicSourceCredentials> | null = null
  try {
    credentials = requireSubsonicSourceCredentials(sourceId)
    await testSubsonicConnection(credentials.connection, {
      timeoutMs: 12_000,
      retries: 1
    })
  } catch (error) {
    const message = error instanceof Error ? error.message : 'Unable to reach Subsonic source.'
    await library.markSubsonicTracksAvailability(sourceId, false, 'source_unavailable', { persist: false })
    await library.updateSubsonicSourceStatus(
      sourceId,
      {
        status: 'error',
        error: message,
        checkedAt: Date.now()
      },
      { persist: false }
    )
    await library.persistLibraryDatabase()
    clearSubsonicSyncProgress(sourceId)
    throw error
  }

  await library.restoreSubsonicTracksFromSourceUnavailable(sourceId, { persist: false })

  try {
    const result = await syncSubsonicCatalog(sourceId, credentials.connection, {
      timeoutMs: 12_000,
      retries: 1,
      onProgress: (progress) => {
        const label = progress.phase === 'artists'
          ? 'Loading artists...'
          : progress.phase === 'albums'
            ? 'Loading albums...'
            : 'Loading tracks...'
        setSubsonicSyncProgress(sourceId, {
          phase: progress.phase,
          activity: label,
          current: progress.current,
          total: progress.total,
          detail: progress.detail
        })
      }
    })

    setSubsonicSyncProgress(sourceId, {
      phase: 'finalizing',
      activity: 'Applying track metadata...'
    })
    await library.upsertSubsonicTracks(sourceId, result.tracks, {
      persist: false,
      syncSessionKey,
      preserveExistingArtwork: true
    })
    await library.markMissingSubsonicTracksUnavailable(
      sourceId,
      new Set(result.tracks.map((track) => track.source_track_id)),
      { persist: false }
    )
    await library.persistLibraryDatabase()

    setSubsonicSyncProgress(sourceId, {
      phase: 'playlists',
      activity: 'Loading favorites and playlists...'
    })
    const [starredResult, playlistsResult] = await Promise.allSettled([
      fetchSubsonicStarredTrackIds(credentials.connection, {
        timeoutMs: 12_000,
        retries: 1
      }),
      syncSubsonicPlaylists(sourceId, credentials.connection, {
        timeoutMs: 12_000,
        retries: 1,
        onProgress: (progress) => {
          setSubsonicSyncProgress(sourceId, {
            phase: progress.phase,
            activity: 'Loading favorites and playlists...',
            current: progress.current,
            total: progress.total,
            detail: progress.detail
          })
        }
      })
    ])

    setSubsonicSyncProgress(sourceId, {
      phase: 'finalizing',
      activity: 'Applying favorites and playlists...'
    })
    if (starredResult.status === 'fulfilled') {
      await library.syncSubsonicFavoriteTrackIds(sourceId, starredResult.value, { persist: false })
    } else {
      console.warn(`Failed to sync Subsonic starred tracks for source ${sourceId}:`, starredResult.reason)
    }
    if (playlistsResult.status === 'fulfilled') {
      await library.syncSubsonicRemotePlaylists(sourceId, playlistsResult.value, { persist: false })
    } else {
      console.warn(`Failed to sync Subsonic playlists for source ${sourceId}:`, playlistsResult.reason)
    }
    await library.updateSubsonicSourceStatus(
      sourceId,
      {
        status: 'ok',
        error: null,
        syncedAt: Date.now(),
        checkedAt: Date.now()
      },
      { persist: false }
    )
    await library.persistLibraryDatabase()
    clearSubsonicSyncProgress(sourceId)
    return true
  } catch (error) {
    const message = error instanceof Error ? error.message : 'Unknown Subsonic sync failure.'
    await library.updateSubsonicSourceStatus(
      sourceId,
      {
        status: 'error',
        error: message,
        checkedAt: Date.now()
      },
      { persist: false }
    )
    await library.persistLibraryDatabase()
    clearSubsonicSyncProgress(sourceId)
    throw error
  }
}

async function runSubsonicSync(sourceId?: number, requestedSyncSessionKey?: string | null): Promise<void> {
  if (subsonicSyncInFlight) {
    throw new Error('A Subsonic sync is already in progress.')
  }

  const sources = sourceId
    ? library.listSubsonicSources().filter((source) => source.id === sourceId)
    : library.listSubsonicSources()
  if (sources.length === 0) {
    return
  }

  const syncSessionKey = latestLibrarySyncCoordinator.beginOperation(requestedSyncSessionKey)

  subsonicSyncInFlight = true
  broadcastSubsonicStatus(refreshSubsonicStatusCache(true))
  logMemoryDiagnosticsMainEvent('subsonic_sync_started', {
    requestedSourceId: sourceId ?? null,
    sourceCount: sources.length
  })

  let failedSourceCount = 0
  let successfulSourceCount = 0
  try {
    for (const source of sources) {
      try {
        const didSync = await syncOneSubsonicSource(source.id, syncSessionKey)
        if (didSync) {
          successfulSourceCount += 1
        }
      } catch (error) {
        failedSourceCount += 1
        logMemoryDiagnosticsMainEvent('subsonic_sync_failed', {
          sourceId: source.id,
          message: error instanceof Error ? error.message : 'Unknown Subsonic sync failure.'
        })
        console.warn(`Subsonic sync failed for source ${source.id}:`, error)
      }
    }
  } finally {
    subsonicSyncInFlight = false
    broadcastSubsonicStatus(refreshSubsonicStatusCache(false))
    await finalizeLatestLibrarySyncSession(syncSessionKey, successfulSourceCount > 0, 'Subsonic sync')
    logMemoryDiagnosticsMainEvent('subsonic_sync_finished', {
      requestedSourceId: sourceId ?? null,
      sourceCount: sources.length,
      failedSourceCount,
      successfulSourceCount
    })
  }
}

function startSubsonicSyncScheduler(): void {
  if (subsonicSyncTimer !== null) {
    clearInterval(subsonicSyncTimer)
  }
  subsonicSyncTimer = setInterval(() => {
    void runSubsonicSync().catch((error) => {
      if (error instanceof Error && error.message.includes('already in progress')) {
        return
      }
      console.warn('Periodic Subsonic sync failed:', error)
    })
  }, SUBSONIC_SYNC_INTERVAL_MS)
}

async function setJellyfinSourceDisabledState(sourceId: number): Promise<void> {
  clearJellyfinAuthContext(sourceId)
  clearJellyfinSyncProgress(sourceId)
  await library.updateJellyfinSourceStatus(
    sourceId,
    {
      status: 'disabled',
      error: null,
      checkedAt: Date.now()
    },
    { persist: false }
  )
  await library.markJellyfinTracksAvailability(sourceId, false, 'source_disabled', { persist: false })
}

async function hydrateJellyfinTrackArtworkHashes(
  connection: { baseUrl: string; username: string; password: string },
  authContext: { accessToken: string; userId: string },
  tracks: Array<{ artwork_source_id: string | null }>,
  onProgress?: (current: number, total: number, artworkId: string | null) => void
): Promise<Map<string, string>> {
  const artworkIds = Array.from(new Set(
    tracks
      .map((track) => track.artwork_source_id)
      .filter((artworkId): artworkId is string => typeof artworkId === 'string' && artworkId.trim().length > 0)
  ))

  const hashesByArtworkId = new Map<string, string>()
  onProgress?.(0, artworkIds.length, null)
  let processed = 0
  for (const artworkId of artworkIds) {
    try {
      const artworkPayload = await fetchJellyfinCoverArt(connection, artworkId, authContext, {
        timeoutMs: 12_000,
        retries: 1
      })
      const hash = await library.cacheArtworkBuffer(artworkPayload.data, artworkPayload.contentType)
      if (hash) {
        hashesByArtworkId.set(artworkId, hash)
      }
    } catch (error) {
      console.warn(`Failed to sync Jellyfin cover art ${artworkId}:`, error)
    } finally {
      processed += 1
      onProgress?.(processed, artworkIds.length, artworkId)
    }
  }

  return hashesByArtworkId
}

async function syncOneJellyfinSource(sourceId: number, syncSessionKey: string): Promise<boolean> {
  const source = library.getJellyfinSourceById(sourceId)
  if (!source) return false

  if (source.enabled !== 1) {
    clearJellyfinSyncProgress(sourceId)
    await setJellyfinSourceDisabledState(sourceId)
    await library.persistLibraryDatabase()
    return false
  }

  await library.updateJellyfinSourceStatus(
    sourceId,
    {
      status: 'syncing',
      error: null,
      checkedAt: Date.now()
    },
    { persist: false }
  )
  setJellyfinSyncProgress(sourceId, {
    phase: 'connecting',
    activity: 'Connecting to server...'
  })
  broadcastJellyfinStatus(refreshJellyfinStatusCache(true))

  let credentials: ReturnType<typeof requireJellyfinSourceCredentials> | null = null
  try {
    credentials = requireJellyfinSourceCredentials(sourceId)
    clearJellyfinAuthContext(sourceId)
    await testJellyfinConnection(credentials.connection, {
      timeoutMs: 12_000,
      retries: 1
    })
  } catch (error) {
    const message = error instanceof Error ? error.message : 'Unable to reach Jellyfin source.'
    await library.markJellyfinTracksAvailability(sourceId, false, 'source_unavailable', { persist: false })
    await library.updateJellyfinSourceStatus(
      sourceId,
      {
        status: 'error',
        error: message,
        checkedAt: Date.now()
      },
      { persist: false }
    )
    await library.persistLibraryDatabase()
    clearJellyfinSyncProgress(sourceId)
    throw error
  }

  await library.restoreJellyfinTracksFromSourceUnavailable(sourceId, { persist: false })

  try {
    const authContext = await authenticateJellyfin(credentials.connection, {
      timeoutMs: 12_000,
      retries: 1
    })
    const result = await syncJellyfinCatalog(sourceId, credentials.connection, {
      authContext,
      timeoutMs: 12_000,
      retries: 1,
      onProgress: (progress) => {
        setJellyfinSyncProgress(sourceId, {
          phase: progress.phase,
          activity: 'Loading library items...',
          current: progress.current,
          total: progress.total,
          detail: progress.detail
        })
      }
    })

    setJellyfinSyncProgress(sourceId, {
      phase: 'artwork',
      activity: 'Syncing artwork...'
    })
    const artworkHashesBySourceId = await hydrateJellyfinTrackArtworkHashes(
      credentials.connection,
      authContext,
      result.tracks,
      (current, total, artworkId) => {
        setJellyfinSyncProgress(sourceId, {
          phase: 'artwork',
          activity: 'Syncing artwork...',
          current,
          total,
          detail: artworkId
        })
      }
    )
    const tracksForUpsert = result.tracks.map((track) => ({
      ...track,
      artwork_hash: track.artwork_source_id
        ? (artworkHashesBySourceId.get(track.artwork_source_id) ?? track.artwork_hash)
        : track.artwork_hash
    }))

    setJellyfinSyncProgress(sourceId, {
      phase: 'finalizing',
      activity: 'Applying library updates...'
    })
    await library.upsertJellyfinTracks(sourceId, tracksForUpsert, {
      persist: false,
      syncSessionKey
    })
    await library.markMissingJellyfinTracksUnavailable(
      sourceId,
      new Set(result.tracks.map((track) => track.source_track_id)),
      { persist: false }
    )
    await library.updateJellyfinSourceStatus(
      sourceId,
      {
        status: 'ok',
        error: null,
        syncedAt: Date.now(),
        checkedAt: Date.now()
      },
      { persist: false }
    )
    await library.persistLibraryDatabase()
    clearJellyfinSyncProgress(sourceId)
    return true
  } catch (error) {
    const message = error instanceof Error ? error.message : 'Unknown Jellyfin sync failure.'
    await library.updateJellyfinSourceStatus(
      sourceId,
      {
        status: 'error',
        error: message,
        checkedAt: Date.now()
      },
      { persist: false }
    )
    await library.persistLibraryDatabase()
    clearJellyfinSyncProgress(sourceId)
    throw error
  }
}

async function runJellyfinSync(sourceId?: number, requestedSyncSessionKey?: string | null): Promise<void> {
  if (jellyfinSyncInFlight) {
    throw new Error('A Jellyfin sync is already in progress.')
  }

  const sources = sourceId
    ? library.listJellyfinSources().filter((source) => source.id === sourceId)
    : library.listJellyfinSources()
  if (sources.length === 0) {
    return
  }

  const syncSessionKey = latestLibrarySyncCoordinator.beginOperation(requestedSyncSessionKey)

  jellyfinSyncInFlight = true
  broadcastJellyfinStatus(refreshJellyfinStatusCache(true))
  logMemoryDiagnosticsMainEvent('jellyfin_sync_started', {
    requestedSourceId: sourceId ?? null,
    sourceCount: sources.length
  })

  let failedSourceCount = 0
  let successfulSourceCount = 0
  try {
    for (const source of sources) {
      try {
        const didSync = await syncOneJellyfinSource(source.id, syncSessionKey)
        if (didSync) {
          successfulSourceCount += 1
        }
      } catch (error) {
        failedSourceCount += 1
        logMemoryDiagnosticsMainEvent('jellyfin_sync_failed', {
          sourceId: source.id,
          message: error instanceof Error ? error.message : 'Unknown Jellyfin sync failure.'
        })
        console.warn(`Jellyfin sync failed for source ${source.id}:`, error)
      }
    }
  } finally {
    jellyfinSyncInFlight = false
    broadcastJellyfinStatus(refreshJellyfinStatusCache(false))
    await finalizeLatestLibrarySyncSession(syncSessionKey, successfulSourceCount > 0, 'Jellyfin sync')
    logMemoryDiagnosticsMainEvent('jellyfin_sync_finished', {
      requestedSourceId: sourceId ?? null,
      sourceCount: sources.length,
      failedSourceCount,
      successfulSourceCount
    })
  }
}

function startJellyfinSyncScheduler(): void {
  if (jellyfinSyncTimer !== null) {
    clearInterval(jellyfinSyncTimer)
  }
  jellyfinSyncTimer = setInterval(() => {
    void runJellyfinSync().catch((error) => {
      if (error instanceof Error && error.message.includes('already in progress')) {
        return
      }
      console.warn('Periodic Jellyfin sync failed:', error)
    })
  }, SUBSONIC_SYNC_INTERVAL_MS)
}

function captureMainWindowPrefs(): MainWindowPrefs | null {
  if (!mainWindow || mainWindow.isDestroyed()) return null
  const bounds = mainWindow.getNormalBounds()
  return {
    x: bounds.x,
    y: bounds.y,
    width: bounds.width,
    height: bounds.height,
    maximized: mainWindow.isMaximized()
  }
}

async function persistMainWindowPrefs(): Promise<void> {
  const captured = captureMainWindowPrefs()
  if (!captured) return

  mainWindowPrefs = captured
  try {
    await saveMainWindowPrefs(captured)
  } catch (error) {
    console.warn('Failed to persist main window prefs:', error)
  }
}

function schedulePersistMainWindowPrefs(): void {
  if (mainWindowPersistTimer !== null) {
    clearTimeout(mainWindowPersistTimer)
  }
  mainWindowPersistTimer = setTimeout(() => {
    mainWindowPersistTimer = null
    void persistMainWindowPrefs()
  }, MAIN_WINDOW_PERSIST_DEBOUNCE_MS)
}

function captureMiniWindowPrefs(): MiniPlayerWindowPrefs | null {
  if (!miniWindow || miniWindow.isDestroyed()) return null
  const bounds = miniWindow.getBounds()
  const visualizerMode = normalizeMiniPlayerVisualizerMode(miniWindowPrefs?.visualizerMode)
  return {
    x: bounds.x,
    y: bounds.y,
    width: bounds.width,
    height: bounds.height,
    alwaysOnTop: miniWindow.isAlwaysOnTop(),
    visualizerMode
  }
}

async function persistMiniWindowPrefs(): Promise<void> {
  const captured = captureMiniWindowPrefs()
  if (!captured) return

  miniWindowPrefs = captured
  try {
    await saveMiniWindowPrefs(captured)
  } catch (error) {
    console.warn('Failed to persist mini player window prefs:', error)
  }
}

function schedulePersistMiniWindowPrefs(): void {
  if (miniWindowPersistTimer !== null) {
    clearTimeout(miniWindowPersistTimer)
  }
  miniWindowPersistTimer = setTimeout(() => {
    miniWindowPersistTimer = null
    void persistMiniWindowPrefs()
  }, MINI_WINDOW_PERSIST_DEBOUNCE_MS)
}

function captureLyricsPopoutWindowPrefs(): LyricsPopoutWindowPrefs | null {
  if (!lyricsPopoutWindow || lyricsPopoutWindow.isDestroyed()) return null
  const bounds = lyricsPopoutWindow.getBounds()
  return {
    x: bounds.x,
    y: bounds.y,
    width: bounds.width,
    height: bounds.height
  }
}

async function persistLyricsPopoutWindowPrefs(): Promise<void> {
  const captured = captureLyricsPopoutWindowPrefs()
  if (!captured) return

  lyricsPopoutWindowPrefs = captured
  try {
    await saveLyricsPopoutWindowPrefs(captured)
  } catch (error) {
    console.warn('Failed to persist lyrics popout window prefs:', error)
  }
}

function schedulePersistLyricsPopoutWindowPrefs(): void {
  if (lyricsPopoutWindowPersistTimer !== null) {
    clearTimeout(lyricsPopoutWindowPersistTimer)
  }
  lyricsPopoutWindowPersistTimer = setTimeout(() => {
    lyricsPopoutWindowPersistTimer = null
    void persistLyricsPopoutWindowPrefs()
  }, MINI_WINDOW_PERSIST_DEBOUNCE_MS)
}

async function createMiniPlayerWindow(): Promise<void> {
  if (miniWindow && !miniWindow.isDestroyed()) {
    if (miniWindow.isMinimized()) {
      miniWindow.restore()
    }
    miniWindow.focus()
    broadcastMiniWindowState()
    return
  }

  const prefs = miniWindowPrefs ?? await loadMiniWindowPrefs()
  miniWindowPrefs = prefs

  miniWindow = new BrowserWindow({
    width: prefs.width,
    height: prefs.height,
    x: prefs.x,
    y: prefs.y,
    minWidth: MINI_WINDOW_MIN_WIDTH,
    minHeight: MINI_WINDOW_MIN_HEIGHT,
    maxWidth: MINI_WINDOW_MAX_WIDTH,
    maxHeight: MINI_WINDOW_MAX_HEIGHT,
    frame: false,
    transparent: true,
    backgroundColor: '#00000000',
    show: false,
    alwaysOnTop: prefs.alwaysOnTop,
    autoHideMenuBar: true,
    resizable: true,
    maximizable: false,
    fullscreenable: false,
    title: MINI_WINDOW_TITLE,
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      sandbox: false,
      contextIsolation: true,
      nodeIntegration: false,
      backgroundThrottling: false
    }
  })
  logMemoryDiagnosticsMainEvent('window_opened', {
    windowType: 'mini_player'
  })
  installFixedWindowZoom(miniWindow.webContents)

  miniWindow.on('page-title-updated', (event) => {
    event.preventDefault()
    miniWindow?.setTitle(MINI_WINDOW_TITLE)
  })

  miniWindow.on('ready-to-show', () => {
    miniWindow?.show()
  })

  miniWindow.on('move', schedulePersistMiniWindowPrefs)
  miniWindow.on('resize', schedulePersistMiniWindowPrefs)
  miniWindow.on('close', () => {
    if (miniWindowPersistTimer !== null) {
      clearTimeout(miniWindowPersistTimer)
      miniWindowPersistTimer = null
    }
    void persistMiniWindowPrefs()
  })
  miniWindow.on('always-on-top-changed', () => {
    schedulePersistMiniWindowPrefs()
    broadcastMiniWindowState()
  })
  miniWindow.on('closed', () => {
    miniWindow = null
    broadcastMiniWindowState()
    logMemoryDiagnosticsMainEvent('window_closed', {
      windowType: 'mini_player'
    })
  })

  miniWindow.webContents.on('did-finish-load', () => {
    if (latestMiniPlayerSnapshot) {
      miniWindow?.webContents.send('mini-player:snapshot', latestMiniPlayerSnapshot)
    }
    if (latestMiniVisualizerChunk) {
      miniWindow?.webContents.send('mini-player:visualizerChunk', latestMiniVisualizerChunk)
    }
    broadcastMiniWindowState()
  })

  if (isDev && process.env['ELECTRON_RENDERER_URL']) {
    await miniWindow.loadURL(`${process.env['ELECTRON_RENDERER_URL']}?window=mini`)
  } else {
    await miniWindow.loadFile(join(__dirname, '../renderer/index.html'), {
      query: { window: 'mini' }
    })
  }

  broadcastMiniWindowState()
}

async function createLyricsPopoutWindow(): Promise<void> {
  if (lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed()) {
    if (lyricsPopoutWindow.isMinimized()) {
      lyricsPopoutWindow.restore()
    }
    lyricsPopoutWindow.focus()
    broadcastLyricsPopoutWindowState()
    return
  }

  const prefs = lyricsPopoutWindowPrefs ?? await loadLyricsPopoutWindowPrefs()
  lyricsPopoutWindowPrefs = prefs

  lyricsPopoutWindow = new BrowserWindow({
    width: prefs.width,
    height: prefs.height,
    x: prefs.x,
    y: prefs.y,
    minWidth: LYRICS_POPOUT_WINDOW_MIN_WIDTH,
    minHeight: LYRICS_POPOUT_WINDOW_MIN_HEIGHT,
    frame: false,
    transparent: false,
    backgroundColor: '#06060b',
    autoHideMenuBar: true,
    resizable: true,
    maximizable: false,
    fullscreenable: false,
    title: 'Astra Lyrics',
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      sandbox: false,
      contextIsolation: true,
      nodeIntegration: false,
      backgroundThrottling: false
    }
  })
  logMemoryDiagnosticsMainEvent('window_opened', {
    windowType: 'lyrics_popout'
  })
  installFixedWindowZoom(lyricsPopoutWindow.webContents)

  lyricsPopoutWindow.on('ready-to-show', () => {
    lyricsPopoutWindow?.show()
  })

  lyricsPopoutWindow.on('move', schedulePersistLyricsPopoutWindowPrefs)
  lyricsPopoutWindow.on('resize', schedulePersistLyricsPopoutWindowPrefs)
  lyricsPopoutWindow.on('close', () => {
    if (lyricsPopoutWindowPersistTimer !== null) {
      clearTimeout(lyricsPopoutWindowPersistTimer)
      lyricsPopoutWindowPersistTimer = null
    }
    void persistLyricsPopoutWindowPrefs()
  })
  lyricsPopoutWindow.on('closed', () => {
    lyricsPopoutWindow = null
    broadcastLyricsPopoutWindowState()
    logMemoryDiagnosticsMainEvent('window_closed', {
      windowType: 'lyrics_popout'
    })
  })

  lyricsPopoutWindow.webContents.on('did-finish-load', () => {
    if (latestLyricsPopoutSnapshot) {
      lyricsPopoutWindow?.webContents.send('lyrics-popout:snapshot', latestLyricsPopoutSnapshot)
    }
    broadcastLyricsPopoutWindowState()
  })

  if (isDev && process.env['ELECTRON_RENDERER_URL']) {
    await lyricsPopoutWindow.loadURL(`${process.env['ELECTRON_RENDERER_URL']}?window=lyrics-popout`)
  } else {
    await lyricsPopoutWindow.loadFile(join(__dirname, '../renderer/index.html'), {
      query: { window: 'lyrics-popout' }
    })
  }

  broadcastLyricsPopoutWindowState()
}

// Must match the effective --titlebar-height in globals.css (the Concept V2 override layer, not
// the 40px base value). The renderer scales the whole UI (title bar included) with --ui-scale,
// but the native buttons don't scale, so their y is recomputed whenever the renderer reports a
// new scale. 14pt is the traffic-light height on macOS 26; older releases use 12pt and end up
// 1pt high, which isn't visible.
const MAC_TITLEBAR_HEIGHT = 34
const MAC_TRAFFIC_LIGHT_X = 16
const MAC_TRAFFIC_LIGHT_HEIGHT = 14

function macTrafficLightPosition(uiScale = 1): Electron.Point {
  return {
    x: MAC_TRAFFIC_LIGHT_X,
    y: Math.round((MAC_TITLEBAR_HEIGHT * uiScale - MAC_TRAFFIC_LIGHT_HEIGHT) / 2)
  }
}

function createWindow(): void {
  associatedOpenRendererReady = false

  const prefs = mainWindowPrefs ?? {
    width: MAIN_WINDOW_DEFAULT_WIDTH,
    height: MAIN_WINDOW_DEFAULT_HEIGHT,
    maximized: false
  }
  mainWindowPrefs = prefs

  mainWindow = new BrowserWindow({
    width: prefs.width,
    height: prefs.height,
    x: prefs.x,
    y: prefs.y,
    minWidth: MAIN_WINDOW_MIN_WIDTH,
    minHeight: MAIN_WINDOW_MIN_HEIGHT,
    frame: false,
    titleBarStyle: 'hidden',
    trafficLightPosition: macTrafficLightPosition(),
    transparent: false,
    backgroundColor: '#0a0a0f',
    vibrancy: process.platform === 'darwin' ? 'under-window' : undefined,
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      sandbox: false,
      contextIsolation: true,
      nodeIntegration: false,
      backgroundThrottling: false
    }
  })
  logMemoryDiagnosticsMainEvent('window_opened', {
    windowType: 'main'
  })

  if (prefs.maximized) {
    mainWindow.maximize()
  }

  mainWindow.on('ready-to-show', () => {
    mainWindow?.show()
  })

  mainWindow.on('app-command', (event, command) => {
    const input = resolveMouseAppCommand(command)
    if (!input) return
    event.preventDefault()
    mainWindow?.webContents.send('input-bindings:input', input)
  })

  mainWindow.on('move', schedulePersistMainWindowPrefs)
  mainWindow.on('resize', schedulePersistMainWindowPrefs)
  mainWindow.on('maximize', schedulePersistMainWindowPrefs)
  mainWindow.on('unmaximize', schedulePersistMainWindowPrefs)
  mainWindow.on('show', refreshTrayMenu)
  mainWindow.on('hide', refreshTrayMenu)
  mainWindow.on('close', (event) => {
    const disposition = resolveMainWindowCloseDisposition({
      closeToTray: desktopIntegrationPrefs.closeToTray,
      isAppQuitting,
      trayAvailable: isTrayAvailable(),
    })
    if (disposition === 'hide-to-tray') {
      event.preventDefault()
      hideMainWindowToTray()
      return
    }
    if (mainWindowPersistTimer !== null) {
      clearTimeout(mainWindowPersistTimer)
      mainWindowPersistTimer = null
    }
    void persistMainWindowPrefs()
  })
  mainWindow.on('closed', () => {
    globalInputShortcutService.clear()
    mainWindow = null
    trayRendererReady = false
    latestTrayRendererState = { ...DEFAULT_TRAY_RENDERER_STATE }
    associatedOpenRendererReady = false
    if (miniWindow && !miniWindow.isDestroyed()) {
      miniWindow.close()
    }
    if (lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed()) {
      lyricsPopoutWindow.close()
    }
    closeAllScopePopoutWindows()
    logMemoryDiagnosticsMainEvent('window_closed', {
      windowType: 'main'
    }, { captureSample: false })
    refreshTrayMenu()
  })

  mainWindow.webContents.setWindowOpenHandler((details) => {
    shell.openExternal(details.url)
    return { action: 'deny' }
  })

  mainWindow.webContents.on('before-input-event', (event, input) => {
    const interceptedInput = resolveInterceptedKeyboardInput(input, process.platform)
    if (!interceptedInput) return

    event.preventDefault()
    mainWindow?.webContents.setZoomLevel(0)
    mainWindow?.webContents.send('input-bindings:input', interceptedInput)
  })

  if (isDev && process.env['ELECTRON_RENDERER_URL']) {
    mainWindow.loadURL(process.env['ELECTRON_RENDERER_URL'])
  } else {
    mainWindow.loadFile(join(__dirname, '../renderer/index.html'))
  }

  flushAssociatedOpenFiles()
  broadcastMiniWindowState()
  broadcastLyricsPopoutWindowState()
  broadcastScopePopoutState()
  broadcastLyricsStatus()
}

async function maybeRunAudioMetadataBackfillOnce(): Promise<void> {
  if (library.getAppMeta(AUDIO_METADATA_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  try {
    const { scanned, updated, errors } = await library.backfillMissingChannelCounts()
    if (scanned > 0) {
      console.log(`Audio metadata backfill (one-time): scanned=${scanned}, updated=${updated}, errors=${errors}`)
    }
    if (updated > 0) {
      mainWindow?.webContents.send('library:audioMetadataBackfillComplete', { scanned, updated, errors })
    }
  } catch (err) {
    console.warn('Audio metadata backfill failed:', err)
  } finally {
    try {
      await library.setAppMeta(AUDIO_METADATA_BACKFILL_MIGRATION_KEY, '1')
    } catch (err) {
      console.warn('Failed to persist audio metadata backfill migration flag:', err)
    }
  }
}

async function maybeRunFileCreatedAtBackfillOnce(): Promise<void> {
  if (library.getAppMeta(FILE_CREATED_AT_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  try {
    const { scanned, updated, errors } = await library.backfillMissingFileCreatedAt()
    if (scanned > 0) {
      console.log(`File creation time backfill (one-time): scanned=${scanned}, updated=${updated}, errors=${errors}`)
    }
    if (updated > 0) {
      mainWindow?.webContents.send('library:fileCreatedAtBackfillComplete', { scanned, updated, errors })
    }
  } catch (err) {
    console.warn('File creation time backfill failed:', err)
  } finally {
    try {
      await library.setAppMeta(FILE_CREATED_AT_BACKFILL_MIGRATION_KEY, '1')
    } catch (err) {
      console.warn('Failed to persist file creation time backfill migration flag:', err)
    }
  }
}

function scheduleFileCreatedAtBackfillMigration(): void {
  if (library.getAppMeta(FILE_CREATED_AT_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  if (fileCreatedAtBackfillTimer !== null) {
    clearTimeout(fileCreatedAtBackfillTimer)
  }

  fileCreatedAtBackfillTimer = setTimeout(() => {
    fileCreatedAtBackfillTimer = null
    void maybeRunFileCreatedAtBackfillOnce()
  }, FILE_CREATED_AT_BACKFILL_STARTUP_DELAY_MS)
}

function scheduleAudioMetadataBackfillMigration(): void {
  if (library.getAppMeta(AUDIO_METADATA_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  if (audioMetadataBackfillTimer !== null) {
    clearTimeout(audioMetadataBackfillTimer)
  }

  audioMetadataBackfillTimer = setTimeout(() => {
    audioMetadataBackfillTimer = null
    void maybeRunAudioMetadataBackfillOnce()
  }, AUDIO_METADATA_BACKFILL_STARTUP_DELAY_MS)
}

async function maybeRunArtistCreditsBackfillOnce(): Promise<void> {
  if (library.getAppMeta(ARTIST_CREDITS_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  let completed = false
  try {
    const { scanned, updated, errors } = await library.backfillMissingArtistCreditMetadata()
    if (scanned > 0) {
      console.log(`Artist credit metadata backfill (one-time): scanned=${scanned}, updated=${updated}, errors=${errors}`)
    }
    if (updated > 0) {
      mainWindow?.webContents.send('library:audioMetadataBackfillComplete', { scanned, updated, errors })
    }
    completed = true
  } catch (err) {
    console.warn('Artist credit metadata backfill failed:', err)
  } finally {
    if (completed) {
      try {
        await library.setAppMeta(ARTIST_CREDITS_BACKFILL_MIGRATION_KEY, '1')
      } catch (err) {
        console.warn('Failed to persist artist credit metadata backfill migration flag:', err)
      }
    }
  }
}

function scheduleArtistCreditsBackfillMigration(): void {
  if (library.getAppMeta(ARTIST_CREDITS_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  if (artistCreditsBackfillTimer !== null) {
    clearTimeout(artistCreditsBackfillTimer)
  }

  artistCreditsBackfillTimer = setTimeout(() => {
    artistCreditsBackfillTimer = null
    void maybeRunArtistCreditsBackfillOnce()
  }, ARTIST_CREDITS_BACKFILL_STARTUP_DELAY_MS)
}

async function maybeRunGenreMetadataBackfillOnce(): Promise<void> {
  if (library.getAppMeta(GENRE_METADATA_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  let completed = false
  try {
    const { scanned, updated, errors } = await library.backfillMissingGenreMetadata()
    if (scanned > 0) {
      console.log(`Genre metadata backfill (one-time): scanned=${scanned}, updated=${updated}, errors=${errors}`)
    }
    if (updated > 0) {
      mainWindow?.webContents.send('library:audioMetadataBackfillComplete', { scanned, updated, errors })
    }
    completed = true
  } catch (err) {
    console.warn('Genre metadata backfill failed:', err)
  } finally {
    if (completed) {
      try {
        await library.setAppMeta(GENRE_METADATA_BACKFILL_MIGRATION_KEY, '1')
      } catch (err) {
        console.warn('Failed to persist genre metadata backfill migration flag:', err)
      }
    }
  }
}

function scheduleGenreMetadataBackfillMigration(): void {
  if (library.getAppMeta(GENRE_METADATA_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  if (genreMetadataBackfillTimer !== null) {
    clearTimeout(genreMetadataBackfillTimer)
  }

  genreMetadataBackfillTimer = setTimeout(() => {
    genreMetadataBackfillTimer = null
    void maybeRunGenreMetadataBackfillOnce()
  }, GENRE_METADATA_BACKFILL_STARTUP_DELAY_MS)
}

async function maybeRunReplayGainBackfillOnce(): Promise<void> {
  if (!replayGainScanEnabled) {
    return
  }

  if (library.getAppMeta(REPLAYGAIN_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  let completed = false
  try {
    const { scanned, updated, errors } = await runLibraryScanOperation(async (signal) => {
      return library.backfillMissingReplayGainMetadata(undefined, { signal, persist: false })
    })
    if (scanned > 0) {
      console.log(`ReplayGain metadata backfill (one-time): scanned=${scanned}, updated=${updated}, errors=${errors}`)
    }
    if (updated > 0) {
      mainWindow?.webContents.send('library:audioMetadataBackfillComplete', { scanned, updated, errors })
    }
    completed = true
  } catch (err) {
    console.warn('ReplayGain metadata backfill failed:', err)
  } finally {
    if (completed) {
      try {
        await library.setAppMeta(REPLAYGAIN_BACKFILL_MIGRATION_KEY, '1')
      } catch (err) {
        console.warn('Failed to persist ReplayGain metadata backfill migration flag:', err)
      }
    }
  }
}

function scheduleReplayGainBackfillMigration(): void {
  if (!replayGainScanEnabled) {
    return
  }
  if (library.getAppMeta(REPLAYGAIN_BACKFILL_MIGRATION_KEY) === '1') {
    return
  }

  if (replayGainBackfillTimer !== null) {
    clearTimeout(replayGainBackfillTimer)
  }

  replayGainBackfillTimer = setTimeout(() => {
    replayGainBackfillTimer = null
    void maybeRunReplayGainBackfillOnce()
  }, REPLAYGAIN_BACKFILL_STARTUP_DELAY_MS)
}

function detectArtworkMimeType(hash: string, data: Buffer): string {
  if (hash.endsWith('.png')) return 'image/png'
  if (hash.endsWith('.gif')) return 'image/gif'
  if (hash.endsWith('.webp')) return 'image/webp'
  if (hash.endsWith('.bmp')) return 'image/bmp'

  // Backward compatibility: detect format from magic bytes for legacy hashes.
  if (data[0] === 0x89 && data[1] === 0x50 && data[2] === 0x4E && data[3] === 0x47) {
    return 'image/png'
  }
  if (data[0] === 0x47 && data[1] === 0x49 && data[2] === 0x46) {
    return 'image/gif'
  }
  if (data[0] === 0x52 && data[1] === 0x49 && data[2] === 0x46 && data[3] === 0x46) {
    return 'image/webp'
  }
  return 'image/jpeg'
}

function toDataUrl(mimeType: string, data: Buffer): string {
  return `data:${mimeType};base64,${data.toString('base64')}`
}

function getArtworkThumbnailCacheKey(hash: string, maxEdgePx: number): string {
  return createHash('md5')
    .update(`${ARTWORK_THUMB_CACHE_VERSION}:${hash}:${maxEdgePx}`)
    .digest('hex')
}

async function resolveSubsonicArtworkHash(hash: string): Promise<string | null> {
  const parsed = parseSubsonicArtworkHash(hash)
  if (!parsed) return hash

  if (subsonicArtworkResolveRequestCache.has(hash)) {
    return subsonicArtworkResolveRequestCache.get(hash)!
  }

  const request = (async () => {
    try {
      const credentials = requireSubsonicSourceCredentials(parsed.sourceId)
      const artworkPayload = await fetchSubsonicCoverArt(credentials.connection, parsed.artworkId, {
        timeoutMs: 12_000,
        retries: 1
      })
      const cachedHash = await library.cacheArtworkBuffer(artworkPayload.data, artworkPayload.contentType)
      if (!cachedHash) return null
      await library.replaceSubsonicArtworkHash(parsed.sourceId, hash, cachedHash)
      return cachedHash
    } catch (error) {
      console.warn(`Failed to resolve Subsonic artwork ${parsed.artworkId}:`, error)
      return null
    }
  })()
    .finally(() => {
      subsonicArtworkResolveRequestCache.delete(hash)
    })

  subsonicArtworkResolveRequestCache.set(hash, request)
  return request
}

function getErrorCode(error: unknown): string | null {
  if (!error || typeof error !== 'object' || !('code' in error)) return null
  const code = (error as { code?: unknown }).code
  return typeof code === 'string' ? code : null
}

async function ensureArtworkThumbnailCacheDirectory(): Promise<void> {
  if (!artworkThumbnailCacheDir) {
    artworkThumbnailCacheDir = join(app.getPath('userData'), 'artwork-thumbs')
  }
  await mkdir(artworkThumbnailCacheDir, { recursive: true })
}

async function clearArtworkThumbnailCacheDirectory(): Promise<void> {
  if (!artworkThumbnailCacheDir) {
    artworkThumbnailCacheDir = join(app.getPath('userData'), 'artwork-thumbs')
  }
  try {
    await rm(artworkThumbnailCacheDir, { recursive: true, force: true })
    await mkdir(artworkThumbnailCacheDir, { recursive: true })
  } catch (error) {
    console.warn('Failed to clear artwork thumbnail cache directory:', artworkThumbnailCacheDir, error)
  }
}

function resizeArtworkForMaxEdge(sourceImage: Electron.NativeImage, maxEdgePx: number): Electron.NativeImage {
  const { width, height } = sourceImage.getSize()
  if (width <= 0 || height <= 0) return sourceImage

  const longestEdge = Math.max(width, height)
  if (longestEdge <= maxEdgePx) {
    return sourceImage
  }

  const scale = maxEdgePx / longestEdge
  return sourceImage.resize({
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
    quality: 'good'
  })
}

async function getArtworkBytesByHash(hash: string): Promise<ArtworkBytes | null> {
  if (!hash) return null
  const resolvedHash = await resolveSubsonicArtworkHash(hash)
  if (!resolvedHash) return null
  try {
    const artworkPath = library.getArtworkPath(resolvedHash)
    const data = await readFile(artworkPath)
    return { bytes: data, mimeType: detectArtworkMimeType(resolvedHash, data) }
  } catch {
    return null
  }
}

async function getArtworkDataUrlByHash(hash: string): Promise<string | null> {
  const artwork = await getArtworkBytesByHash(hash)
  return artwork ? toDataUrl(artwork.mimeType, artwork.bytes) : null
}

async function resolveArtworkThumbnailBytesByHash(
  hash: string,
  maxEdgePx: number,
  jpegQuality: number,
  allowOriginalFallback: boolean
): Promise<ArtworkBytes | null> {
  const resolvedHash = await resolveSubsonicArtworkHash(hash)
  if (!resolvedHash) return null

  try {
    await ensureArtworkThumbnailCacheDirectory()
    const thumbnailPath = join(artworkThumbnailCacheDir, `${getArtworkThumbnailCacheKey(resolvedHash, maxEdgePx)}.jpg`)

    try {
      const cached = await readFile(thumbnailPath)
      if (cached.length > 0) {
        return { bytes: cached, mimeType: 'image/jpeg' }
      }
    } catch {
      // Cache miss: generate and persist below.
    }

    const artworkPath = library.getArtworkPath(resolvedHash)
    const sourceBuffer = await readFile(artworkPath)
    const sourceImage = nativeImage.createFromBuffer(sourceBuffer)
    if (sourceImage.isEmpty()) {
      return allowOriginalFallback ? getArtworkBytesByHash(resolvedHash) : null
    }

    const resized = resizeArtworkForMaxEdge(sourceImage, maxEdgePx)
    const thumbnailBuffer = resized.toJPEG(jpegQuality)
    if (!thumbnailBuffer || thumbnailBuffer.length === 0) {
      return allowOriginalFallback ? getArtworkBytesByHash(resolvedHash) : null
    }

    try {
      await writeFile(thumbnailPath, thumbnailBuffer, { flag: 'wx' })
    } catch (error) {
      if (getErrorCode(error) !== 'EEXIST') {
        console.warn('Failed to persist artwork thumbnail cache file:', thumbnailPath, error)
      }
    }

    return { bytes: thumbnailBuffer, mimeType: 'image/jpeg' }
  } catch (error) {
    console.warn('Failed to resolve artwork thumbnail data URL:', resolvedHash, error)
    return allowOriginalFallback ? getArtworkBytesByHash(resolvedHash) : null
  }
}

function getArtworkThumbnailBytesByHash(
  hash: string,
  options?: {
    maxEdgePx?: number
    jpegQuality?: number
    allowOriginalFallback?: boolean
  }
): Promise<ArtworkBytes | null> {
  if (!hash) return Promise.resolve(null)

  const maxEdgePx = options?.maxEdgePx ?? TRACKLIST_THUMB_MAX_EDGE_PX
  const jpegQuality = options?.jpegQuality ?? TRACKLIST_THUMB_JPEG_QUALITY
  const allowOriginalFallback = options?.allowOriginalFallback !== false

  // Deduplicate concurrent generation per hash+size across all entry points
  // (IPC, custom protocol, remote controller services).
  const requestKey = `${getArtworkThumbnailCacheKey(hash, maxEdgePx)}:${allowOriginalFallback ? 'fallback' : 'strict'}`
  const pending = artworkThumbnailRequestCache.get(requestKey)
  if (pending) return pending

  const request = resolveArtworkThumbnailBytesByHash(hash, maxEdgePx, jpegQuality, allowOriginalFallback)
    .finally(() => {
      artworkThumbnailRequestCache.delete(requestKey)
    })
  artworkThumbnailRequestCache.set(requestKey, request)
  return request
}

async function getArtworkThumbnailDataUrlByHash(
  hash: string,
  options?: {
    maxEdgePx?: number
    jpegQuality?: number
    allowOriginalFallback?: boolean
  }
): Promise<string | null> {
  const artwork = await getArtworkThumbnailBytesByHash(hash, options)
  return artwork ? toDataUrl(artwork.mimeType, artwork.bytes) : null
}

// URL shape: astra-artwork://art/<thumb|card|full>/<encodeURIComponent(hash)>

function artworkProtocolNotFound(): Response {
  return new Response(null, { status: 404 })
}

function registerArtworkProtocolHandler(): void {
  protocol.handle(ARTWORK_PROTOCOL_SCHEME, async (request) => {
    let variant: string
    let hash: string
    try {
      const url = new URL(request.url)
      if (url.hostname !== 'art') return artworkProtocolNotFound()
      const segments = url.pathname.split('/').filter((segment) => segment.length > 0)
      if (segments.length !== 2) return artworkProtocolNotFound()
      variant = segments[0]
      hash = decodeURIComponent(segments[1])
    } catch {
      return artworkProtocolNotFound()
    }

    // Local references are restricted before they can reach getArtworkPath;
    // valid Subsonic references resolve to a local content hash first.
    if (!isAllowedArtworkProtocolHash(hash)) {
      return artworkProtocolNotFound()
    }

    let artwork: ArtworkBytes | null = null
    if (variant === 'thumb') {
      artwork = await getArtworkThumbnailBytesByHash(hash, {
        maxEdgePx: TRACKLIST_THUMB_MAX_EDGE_PX,
        jpegQuality: TRACKLIST_THUMB_JPEG_QUALITY
      })
    } else if (variant === 'card') {
      artwork = await getArtworkThumbnailBytesByHash(hash, {
        maxEdgePx: CARD_ARTWORK_MAX_EDGE_PX,
        jpegQuality: CARD_ARTWORK_JPEG_QUALITY
      })
    } else if (variant === 'full') {
      artwork = await getArtworkBytesByHash(hash)
    } else {
      return artworkProtocolNotFound()
    }

    if (!artwork) return artworkProtocolNotFound()

    return new Response(new Uint8Array(artwork.bytes), {
      headers: {
        'Content-Type': artwork.mimeType,
        // Hash-addressed and versioned via the on-disk thumb cache key, so
        // responses never change for a given URL.
        'Cache-Control': 'public, max-age=31536000, immutable',
        'Access-Control-Allow-Origin': '*'
      }
    })
  })
}

app.on('second-instance', (_event, commandLine) => {
  queueAssociatedOpenFiles(parseAssociatedOpenPathsFromArgv(commandLine))
  if (app.isReady()) {
    focusOrCreateMainWindow()
  }
})

app.on('open-file', (event, filePath) => {
  event.preventDefault()

  const normalizedPath = normalizeAssociatedOpenPath(filePath)
  if (normalizedPath) {
    queueAssociatedOpenFiles([normalizedPath])
  }

  if (app.isReady()) {
    focusOrCreateMainWindow()
  }
})

queueAssociatedOpenFiles(parseAssociatedOpenPathsFromArgv(process.argv))

app.whenReady().then(async () => {
  // Grant audio-capture permission up front so Web Audio's AudioContext.outputLatency reports at
  // 1ms precision instead of 8ms — Blink quantizes it coarsely until the document holds microphone
  // permission, and output-delay compensation depends on accurate readings. This app
  // only loads its own trusted bundled UI (and already uses getUserMedia for output calibration),
  // so this is not a meaningful expansion of what the renderer could already do.
  session.defaultSession.setPermissionRequestHandler((_webContents, _permission, callback) => {
    callback(true)
  })
  session.defaultSession.setPermissionCheckHandler(() => true)

  // Load the tiny waveform addon during app startup so a cold click never
  // pays synchronous module-loading work after its PCM completion is posted.
  warmNativeStaticTrackWaveformAddon()

  // Initialize library database
  await library.initDatabase()
  try {
    const orphanedRemoteDeleted = await library.cleanupOrphanedRemoteTracks()
    if (orphanedRemoteDeleted > 0) {
      console.log(`Removed ${orphanedRemoteDeleted} orphaned remote tracks from library`)
    }
  } catch (error) {
    console.warn('Failed to cleanup orphaned remote tracks on startup:', error)
  }
  replayGainScanEnabled = await loadReplayGainScanEnabledFromMeta()
  try {
    await ensureArtworkThumbnailCacheDirectory()
  } catch (error) {
    console.warn('Failed to initialize artwork thumbnail cache directory:', error)
  }
  registerArtworkProtocolHandler()
  const memoryDiagnosticsEnabled = await loadMemoryDiagnosticsEnabledFromMeta()
  memoryDiagnosticsService = new MemoryDiagnosticsService({
    userDataPath: app.getPath('userData'),
    platform: process.platform,
    appVersion: app.getVersion(),
    sampleIntervalMs: MEMORY_DIAGNOSTICS_SAMPLE_INTERVAL_MS,
    getMainProcessMemoryUsage: () => process.memoryUsage(),
    getAppMetrics: () => app.getAppMetrics(),
    takeRendererHeapSnapshot: async (filePath: string) => {
      if (!mainWindow || mainWindow.isDestroyed()) {
        throw new Error('Main window is unavailable for heap snapshot capture.')
      }
      await mainWindow.webContents.takeHeapSnapshot(filePath)
    },
    sendRendererSnapshotRequest,
    getProcessLabels: getMemoryDiagnosticsProcessLabels,
    getWindowRoleSummary: getMemoryDiagnosticsWindowRoleSummary,
    onStatusChange: () => {
      broadcastMemoryDiagnosticsStatus()
    }
  })
  await memoryDiagnosticsService.initialize(memoryDiagnosticsEnabled)
  const libraryDiagnosticsEnabled = await loadLibraryDiagnosticsEnabledFromMeta()
  libraryDiagnosticsService = new LibraryDiagnosticsService({
    userDataPath: app.getPath('userData'),
    getSessionDetails: getLibraryDiagnosticsSessionDetails,
    showItemInFolder: (filePath) => shell.showItemInFolder(filePath),
    onStatusChange: () => {
      syncLibraryQueryDiagnosticsReporter()
      broadcastLibraryDiagnosticsStatus()
    }
  })
  await libraryDiagnosticsService.initialize(libraryDiagnosticsEnabled)
  syncLibraryQueryDiagnosticsReporter()
  mainWindowPrefs = await loadMainWindowPrefs()
  miniWindowPrefs = await loadMiniWindowPrefs()
  lyricsPopoutWindowPrefs = await loadLyricsPopoutWindowPrefs()
  desktopIntegrationPrefs = await loadDesktopIntegrationPrefs()
  lastFmConfig = await loadLastFmConfigFromMeta()
  await lastFmService.applyConfig(lastFmConfig)
  const lyricsConfig = await loadLyricsConfigFromMeta()
  lyricsOnlineEnabled = lyricsConfig.enabled
  lyricsLrclibBaseUrl = lyricsConfig.lrclibBaseUrl
  lyricsService.applyConfig(lyricsOnlineEnabled, lyricsLrclibBaseUrl)
  refreshSubsonicStatusCache(false)
  refreshJellyfinStatusCache(false)

  createWindow()
  syncAppTrayLifecycle()
  broadcastSubsonicStatus()
  broadcastJellyfinStatus()
  startSubsonicSyncScheduler()
  startJellyfinSyncScheduler()
  void runSubsonicSync().catch((error) => {
    if (error instanceof Error && error.message.includes('already in progress')) {
      return
    }
    console.warn('Startup Subsonic sync failed:', error)
  })
  void runJellyfinSync().catch((error) => {
    if (error instanceof Error && error.message.includes('already in progress')) {
      return
    }
    console.warn('Startup Jellyfin sync failed:', error)
  })
  void (async () => {
    try {
      const removedCount = await library.cleanupMissingTracks()
      if (removedCount > 0) {
        console.log(`Removed ${removedCount} missing tracks from library`)
      }
    } catch (error) {
      console.warn('Library cleanup on startup failed:', error)
    }
  })()
  scheduleFileCreatedAtBackfillMigration()
  scheduleAudioMetadataBackfillMigration()
  scheduleArtistCreditsBackfillMigration()
  scheduleGenreMetadataBackfillMigration()
  scheduleReplayGainBackfillMigration()

  app.on('activate', () => {
    if (!mainWindow || mainWindow.isDestroyed()) {
      createWindow()
    } else {
      focusMainWindow()
    }
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') {
    app.quit()
  }
})

app.on('before-quit', () => {
  isAppQuitting = true
  destroyAppTray()
  globalInputShortcutService.clear()
  if (mainWindowPersistTimer !== null) {
    clearTimeout(mainWindowPersistTimer)
    mainWindowPersistTimer = null
  }
  if (miniWindowPersistTimer !== null) {
    clearTimeout(miniWindowPersistTimer)
    miniWindowPersistTimer = null
  }
  if (lyricsPopoutWindowPersistTimer !== null) {
    clearTimeout(lyricsPopoutWindowPersistTimer)
    lyricsPopoutWindowPersistTimer = null
  }
  if (audioMetadataBackfillTimer !== null) {
    clearTimeout(audioMetadataBackfillTimer)
    audioMetadataBackfillTimer = null
  }
  if (artistCreditsBackfillTimer !== null) {
    clearTimeout(artistCreditsBackfillTimer)
    artistCreditsBackfillTimer = null
  }
  if (genreMetadataBackfillTimer !== null) {
    clearTimeout(genreMetadataBackfillTimer)
    genreMetadataBackfillTimer = null
  }
  if (replayGainBackfillTimer !== null) {
    clearTimeout(replayGainBackfillTimer)
    replayGainBackfillTimer = null
  }
  if (subsonicSyncTimer !== null) {
    clearInterval(subsonicSyncTimer)
    subsonicSyncTimer = null
  }
  if (jellyfinSyncTimer !== null) {
    clearInterval(jellyfinSyncTimer)
    jellyfinSyncTimer = null
  }
  void persistMainWindowPrefs()
  void persistMiniWindowPrefs()
  void persistLyricsPopoutWindowPrefs()
  closeAllScopePopoutWindows()
  void memoryDiagnosticsService?.shutdown()
  void libraryDiagnosticsService?.shutdown()
  lastFmService.stop()
  discordRpcService.shutdown()
  library.closeDatabase()
})

// ============================================
// Window control IPC handlers
// ============================================
ipcMain.on('window:minimize', () => {
  mainWindow?.minimize()
})

ipcMain.on('window:maximize', () => {
  if (mainWindow?.isMaximized()) {
    mainWindow.unmaximize()
  } else {
    mainWindow?.maximize()
  }
})

ipcMain.on('window:close', () => {
  mainWindow?.close()
})

ipcMain.handle('window:isMaximized', () => {
  return mainWindow?.isMaximized() ?? false
})

ipcMain.on('window:set-ui-scale', (_event, scale: unknown) => {
  if (process.platform !== 'darwin' || !mainWindow || mainWindow.isDestroyed()) return
  if (typeof scale !== 'number' || !Number.isFinite(scale) || scale <= 0) return
  mainWindow.setWindowButtonPosition(macTrafficLightPosition(scale))
})

ipcMain.handle('desktop-integration:getPrefs', () => {
  return { ...desktopIntegrationPrefs }
})

ipcMain.handle('desktop-integration:setTrayEnabled', async (_event, enabled: unknown) => {
  return updateDesktopIntegrationPrefs({ trayEnabled: Boolean(enabled) })
})

ipcMain.handle('desktop-integration:setCloseToTray', async (_event, enabled: unknown) => {
  return updateDesktopIntegrationPrefs({ closeToTray: Boolean(enabled) })
})

ipcMain.on('tray-controls:rendererReady', (event) => {
  if (!mainWindow || mainWindow.isDestroyed() || event.sender !== mainWindow.webContents) return
  trayRendererReady = true
  flushPendingTrayRendererCommands()
  refreshTrayMenu()
})

ipcMain.on('tray-controls:rendererNotReady', (event) => {
  if (!mainWindow || mainWindow.isDestroyed() || event.sender !== mainWindow.webContents) return
  trayRendererReady = false
  latestTrayRendererState = { ...DEFAULT_TRAY_RENDERER_STATE }
  refreshTrayMenu()
})

ipcMain.on('tray-controls:publishRendererState', (event, rawState: unknown) => {
  if (!mainWindow || mainWindow.isDestroyed() || event.sender !== mainWindow.webContents) return
  if (!rawState || typeof rawState !== 'object') return
  const candidate = rawState as Record<string, unknown>
  const rawExpiresAtMs = candidate.sleepTimerExpiresAtMs
  const sleepTimerExpiresAtMs = rawExpiresAtMs === null
    ? null
    : typeof rawExpiresAtMs === 'number' && Number.isFinite(rawExpiresAtMs) && rawExpiresAtMs > 0
      ? rawExpiresAtMs
      : null
  const configuredGlobalHotkeyCount = typeof candidate.configuredGlobalHotkeyCount === 'number'
    && Number.isFinite(candidate.configuredGlobalHotkeyCount)
    ? Math.max(0, Math.min(100, Math.floor(candidate.configuredGlobalHotkeyCount)))
    : 0

  trayRendererReady = true
  latestTrayRendererState = {
    sleepTimerExpiresAtMs,
    globalHotkeysSuspended: candidate.globalHotkeysSuspended === true,
    configuredGlobalHotkeyCount,
  }
  refreshTrayMenu()
})

ipcMain.on('associated-open-files:rendererReady', () => {
  associatedOpenRendererReady = true
  flushAssociatedOpenFiles()
})

// Mini player window controls/state
ipcMain.handle('mini-player:open', async () => {
  await createMiniPlayerWindow()
})

ipcMain.handle('mini-player:close', async () => {
  if (miniWindow && !miniWindow.isDestroyed()) {
    miniWindow.close()
  }
})

ipcMain.handle('mini-player:getWindowState', () => {
  return getMiniWindowState()
})

ipcMain.handle('mini-player:isCursorInsideWindow', (event) => {
  if (!miniWindow || miniWindow.isDestroyed() || event.sender !== miniWindow.webContents) {
    return false
  }

  const cursor = screen.getCursorScreenPoint()
  const bounds = miniWindow.getBounds()
  return cursor.x >= bounds.x
    && cursor.x < bounds.x + bounds.width
    && cursor.y >= bounds.y
    && cursor.y < bounds.y + bounds.height
})

ipcMain.handle('mini-player:setVisualizerMode', async (_event, mode: unknown) => {
  const visualizerMode = normalizeMiniPlayerVisualizerMode(mode)

  if (!miniWindowPrefs) {
    miniWindowPrefs = await loadMiniWindowPrefs()
  }

  miniWindowPrefs = {
    ...miniWindowPrefs,
    visualizerMode,
  }

  await saveMiniWindowPrefs(miniWindowPrefs)
  broadcastMiniWindowState()
  return getMiniWindowState()
})

ipcMain.handle('mini-player:toggleAlwaysOnTop', async () => {
  if (!miniWindow || miniWindow.isDestroyed()) {
    await createMiniPlayerWindow()
  }

  if (!miniWindow || miniWindow.isDestroyed()) {
    return getMiniWindowState()
  }

  miniWindow.setAlwaysOnTop(!miniWindow.isAlwaysOnTop())
  await persistMiniWindowPrefs()
  broadcastMiniWindowState()
  return getMiniWindowState()
})

ipcMain.handle('mini-player:getSnapshot', () => {
  return latestMiniPlayerSnapshot
})

ipcMain.on('mini-player:publishSnapshot', (event, snapshot: MiniPlayerSnapshot) => {
  if (event.sender !== mainWindow?.webContents) return
  const mergedSnapshot = mergeMiniPlayerSnapshots(latestMiniPlayerSnapshot, snapshot)
  latestMiniPlayerSnapshot = mergedSnapshot
  lastFmService.publishSnapshot(mergedSnapshot)
  if (miniWindow && !miniWindow.isDestroyed()) {
    miniWindow.webContents.send('mini-player:snapshot', mergedSnapshot)
  }
  refreshTrayMenu()
})

ipcMain.on('mini-player:publishQueueSnapshot', (_event) => {
})

ipcMain.on('mini-player:publishVisualizerChunk', (event, chunk: MiniPlayerVisualizerStreamChunk) => {
  if (event.sender !== mainWindow?.webContents) return
  latestMiniVisualizerChunk = chunk
  if (miniWindow && !miniWindow.isDestroyed()) {
    miniWindow.webContents.send('mini-player:visualizerChunk', chunk)
  }
})

ipcMain.on('mini-player:sendCommand', (_event, command: MiniPlayerCommand) => {
  sendMiniPlayerCommand(command)
})

// Lyrics popout window controls/state
ipcMain.handle('lyrics-popout:open', async () => {
  await createLyricsPopoutWindow()
})

ipcMain.handle('lyrics-popout:close', async () => {
  if (lyricsPopoutWindow && !lyricsPopoutWindow.isDestroyed()) {
    lyricsPopoutWindow.close()
  }
})

ipcMain.handle('lyrics-popout:getWindowState', () => {
  return getLyricsPopoutWindowState()
})

ipcMain.handle('lyrics-popout:getSnapshot', () => {
  return latestLyricsPopoutSnapshot
})

ipcMain.on('lyrics-popout:publishSnapshot', (_event, snapshot: LyricsPopoutSnapshot) => {
  if (!lyricsPopoutWindow || lyricsPopoutWindow.isDestroyed()) {
    return
  }

  latestLyricsPopoutSnapshot = snapshot
  lyricsPopoutWindow.webContents.send('lyrics-popout:snapshot', snapshot)
})

ipcMain.on('lyrics-popout:sendCommand', (_event, command: LyricsPopoutCommand) => {
  if (!mainWindow || mainWindow.isDestroyed()) {
    return
  }
  mainWindow.webContents.send('lyrics-popout:command', command)
})

// Scope popout window controls/state
ipcMain.handle('scope-popout:open', async (_event, rawScope: unknown) => {
  const scope = normalizeScopeKind(rawScope)
  if (!scope) {
    return getScopePopoutState()
  }

  await createScopePopoutWindow(scope)
  return getScopePopoutState()
})

ipcMain.handle('scope-popout:recall', async (_event, rawScope: unknown) => {
  const scope = normalizeScopeKind(rawScope)
  if (!scope) {
    return getScopePopoutState()
  }

  recallScopePopoutWindow(scope)
  return getScopePopoutState()
})

ipcMain.handle('scope-popout:getState', () => {
  return getScopePopoutState()
})

ipcMain.on('scope-popout:publishChunk', (_event, rawChunk: unknown) => {
  if (!rawChunk || typeof rawChunk !== 'object') return
  const chunk = rawChunk as ScopePopoutChunk
  if (!isScopeKind(chunk.scope)) return

  latestScopePopoutChunks[chunk.scope] = chunk

  const scopeWindow = getScopePopoutWindow(chunk.scope)
  if (scopeWindow) {
    scopeWindow.webContents.send('scope-popout:chunk', chunk)
  }
})

// App info
ipcMain.handle('app:getVersion', () => {
  return app.getVersion()
})

ipcMain.handle('app:getBuildInfo', () => {
  return getAppBuildInfo()
})

ipcMain.handle('app:getPerformanceStats', async (event) => {
  const metrics = app.getAppMetrics()
  const totalCpuPercent = metrics.reduce((sum, metric) => sum + metric.cpu.percentCPUUsage, 0)
  const totalWorkingSetKb = metrics.reduce((sum, metric) => sum + metric.memory.workingSetSize, 0)
  const memoryFootprint = await collectAppMemoryFootprint({
    metrics,
    extraPids: getActiveMemoryFootprintChildProcessPids(),
    rawWorkingSetMb: totalWorkingSetKb / 1024
  })

  // Working sets double-count framework pages shared between Electron
  // processes, so their sum badly overstates what the app actually costs.
  // Build a private-memory total instead: per-process privateBytes where the
  // platform reports it (Windows), a direct measurement for the main process,
  // and working set only for processes that can't be measured (GPU/utility
  // on macOS). The calling renderer is excluded here because it adds its own
  // directly measured private value to this sum.
  let callerPid: number | null = null
  try {
    callerPid = event.sender.getOSProcessId()
  } catch {
    // Sender may be gone mid-call; fall through with no private total.
  }
  let mainPrivateKb: number | null = null
  try {
    mainPrivateKb = (await process.getProcessMemoryInfo()).private
  } catch {
    // Process metrics can be briefly unavailable; report null below.
  }

  let mainProcessKb: number | null = null
  let helperProcessesKb: number | null = 0
  if (callerPid === null) {
    helperProcessesKb = null
  } else {
    for (const metric of metrics) {
      if (metric.pid === callerPid) continue
      const privateKb = metric.memory.privateBytes
      const measuredKb = typeof privateKb === 'number' && Number.isFinite(privateKb) && privateKb > 0
        ? privateKb
        : metric.type === 'Browser' && mainPrivateKb !== null
          ? mainPrivateKb
          : metric.memory.workingSetSize
      if (metric.type === 'Browser') {
        mainProcessKb = measuredKb
      } else {
        helperProcessesKb += measuredKb
      }
    }
  }

  const privateExcludingCallerKb = helperProcessesKb === null
    ? null
    : helperProcessesKb + (mainProcessKb ?? 0)

  return {
    cpuPercent: totalCpuPercent,
    workingSetMb: totalWorkingSetKb / 1024,
    footprintMb: memoryFootprint.footprintMb,
    appProcessFootprintMb: memoryFootprint.appProcessFootprintMb,
    childProcessFootprintMb: memoryFootprint.childProcessFootprintMb,
    footprintSource: memoryFootprint.footprintSource,
    footprintComplete: memoryFootprint.footprintComplete,
    footprintFailedPids: memoryFootprint.footprintFailedPids,
    footprintProcessCount: memoryFootprint.footprintProcessCount,
    footprintAppProcessCount: memoryFootprint.footprintAppProcessCount,
    footprintChildProcessCount: memoryFootprint.footprintChildProcessCount,
    privateMemoryExcludingCallerMb: privateExcludingCallerKb === null
      ? null
      : privateExcludingCallerKb / 1024,
    mainProcessMemoryMb: mainProcessKb === null ? null : mainProcessKb / 1024,
    helperProcessesMemoryMb: helperProcessesKb === null ? null : helperProcessesKb / 1024,
  }
})

ipcMain.handle('input-bindings:configure-global', (event, rawRequests: unknown) => {
  if (!mainWindow || mainWindow.isDestroyed() || event.sender !== mainWindow.webContents) return []
  const requests = sanitizeGlobalShortcutRegistrationRequests(rawRequests)
  return globalInputShortcutService.configure(requests, (actionId) => {
    if (!mainWindow || mainWindow.isDestroyed()) return
    if (GLOBAL_ACTIONS_THAT_FOCUS_MAIN_WINDOW.has(actionId)) {
      if (mainWindow.isMinimized()) mainWindow.restore()
      mainWindow.show()
      mainWindow.focus()
    }
    mainWindow.webContents.send('input-bindings:global-action', actionId)
  })
})

ipcMain.handle('app:getMainProcessMemoryStats', () => {
  const memoryUsage = process.memoryUsage()
  return {
    rssBytes: memoryUsage.rss,
    heapUsedBytes: memoryUsage.heapUsed,
    heapTotalBytes: memoryUsage.heapTotal,
    externalBytes: memoryUsage.external,
    arrayBuffersBytes: memoryUsage.arrayBuffers,
  }
})

ipcMain.handle('diagnostics:getStatus', () => {
  return getMemoryDiagnosticsStatusSnapshot()
})

ipcMain.handle('diagnostics:setEnabled', async (_event, enabledValue: unknown) => {
  const enabled = Boolean(enabledValue)
  await library.setAppMeta(MEMORY_DIAGNOSTICS_ENABLED_META_KEY, enabled ? '1' : '0')
  if (!memoryDiagnosticsService) {
    return getMemoryDiagnosticsStatusSnapshot()
  }
  return memoryDiagnosticsService.setEnabled(enabled)
})

ipcMain.handle('diagnostics:revealCurrentLog', async () => {
  return memoryDiagnosticsService?.revealCurrentLog() ?? false
})

ipcMain.handle('diagnostics:revealPreviousLog', async () => {
  return memoryDiagnosticsService?.revealPreviousLog() ?? false
})

ipcMain.handle('diagnostics:captureMemoryBundle', async (_event, rawTag: unknown) => {
  if (!memoryDiagnosticsService) {
    throw new Error('Memory diagnostics service is unavailable.')
  }
  const tag = typeof rawTag === 'string' ? rawTag : undefined
  return memoryDiagnosticsService.captureMemoryBundle(tag)
})

ipcMain.handle('diagnostics:logEvent', async (
  _event,
  rawPayload: unknown,
  rawOptions?: unknown
) => {
  const payload = normalizeMemoryDiagnosticsEventPayload(rawPayload)
  const options = normalizeMemoryDiagnosticsLogEventOptions(rawOptions)
  if (!payload || !options || !memoryDiagnosticsService) {
    return false
  }
  await memoryDiagnosticsService.logEvent(payload, options)
  return true
})

ipcMain.handle('diagnostics:benchmarkMainPcmTransfer', (
  _event,
  rawSizeBytes: unknown
): PcmTransferBenchmarkProbeResult => {
  if (!memoryDiagnosticsService?.getStatus().enabled) {
    throw new Error('Memory diagnostics logging must be enabled before running the PCM transfer benchmark.')
  }
  const handlerStartedAtMs = mainDiagnosticNow()
  const result = createPcmTransferBenchmarkProbe(rawSizeBytes, mainDiagnosticNow)
  return {
    ...result,
    mainHandlerMs: roundMainDiagnosticMs(mainDiagnosticNow() - handlerStartedAtMs)
  }
})

const pcmTransferBenchmarkStreamCoordinator = new PcmTransferBenchmarkStreamCoordinator()

ipcMain.on(PCM_TRANSFER_BENCHMARK_STREAM_IPC_CHANNEL, (event, rawRequest: unknown) => {
  const handlerStartedAtMs = mainDiagnosticNow()
  const ports = event.ports
  const port = ports.length === 1 ? ports[0] : null
  for (let index = port ? 1 : 0; index < ports.length; index += 1) {
    try { ports[index].close() } catch { /* renderer teardown race */ }
  }
  if (!port) return

  if (!validatePcmTransferBenchmarkStreamOpenRequest(rawRequest)) {
    try { port.close() } catch { /* renderer teardown race */ }
    return
  }

  const senderIsMainFrame = Boolean(
    mainWindow
    && !mainWindow.isDestroyed()
    && event.sender === mainWindow.webContents
    && event.senderFrame === mainWindow.webContents.mainFrame
  )
  const diagnosticsEnabled = Boolean(memoryDiagnosticsService?.getStatus().enabled)
  if (!senderIsMainFrame || !diagnosticsEnabled) {
    try {
      port.postMessage({
        type: 'error',
        version: PCM_TRANSFER_BENCHMARK_STREAM_VERSION,
        requestId: rawRequest.requestId,
        nonce: rawRequest.nonce,
        kind: 'transport',
        code: senderIsMainFrame
          ? 'PCM_BENCHMARK_DIAGNOSTICS_DISABLED'
          : 'PCM_BENCHMARK_STREAM_REQUEST_REJECTED',
        message: senderIsMainFrame
          ? 'Memory diagnostics logging must be enabled before running the PCM transfer benchmark.'
          : 'PCM transfer benchmark stream request was rejected.'
      })
    } catch {
      // The requester may already have torn down its half of the port.
    }
    try { port.close() } catch { /* renderer teardown race */ }
    return
  }

  const streamPort: PcmTransferBenchmarkStreamPort = {
    postMessage: (message) => port.postMessage(message),
    start: () => port.start(),
    close: () => port.close(),
    subscribe: (onMessage, onClose) => {
      const handleMessage = (messageEvent: Electron.MessageEvent): void => {
        onMessage(messageEvent.data)
      }
      port.on('message', handleMessage)
      port.on('close', onClose)
      return () => {
        try {
          port.off('message', handleMessage)
          port.off('close', onClose)
        } catch {
          // Listener teardown can race with renderer navigation.
        }
      }
    }
  }

  pcmTransferBenchmarkStreamCoordinator.start(streamPort, rawRequest, handlerStartedAtMs)
})

ipcMain.on('diagnostics:publishRendererSnapshot', (_event, requestId: unknown, rawSnapshot: unknown) => {
  if (typeof requestId !== 'string' || !rawSnapshot || typeof rawSnapshot !== 'object') {
    return
  }
  memoryDiagnosticsService?.publishRendererSnapshot(requestId, rawSnapshot as MemoryDiagnosticsRendererSnapshot)
})

const LIBRARY_DIAGNOSTICS_OPERATION_KINDS = new Set<LibraryDiagnosticsOperationKind>([
  'add_folder',
  'rescan_folder',
  'rescan_all',
  'force_rescan_all',
  'remove_folder'
])
const LIBRARY_RELOAD_STEPS = new Set<LibraryReloadStep>([
  'track_count',
  'track_duration',
  'albums',
  'albums_including_singles',
  'artists',
  'genres',
  'folders',
  'favorites',
  'recently_played',
  'full_tracks',
  'active_selection'
])

function normalizeDiagnosticDuration(value: unknown): number | null {
  const numeric = Number(value)
  if (!Number.isFinite(numeric) || numeric < 0 || numeric > 24 * 60 * 60 * 1000) return null
  return Math.round(numeric * 100) / 100
}

function normalizeLibraryRendererTimingEvent(rawValue: unknown): LibraryDiagnosticsRendererTimingEvent | null {
  if (!rawValue || typeof rawValue !== 'object') return null
  const value = rawValue as Partial<LibraryDiagnosticsRendererTimingEvent>
  if (typeof value.runId !== 'string' || !/^[a-zA-Z0-9-]{1,128}$/.test(value.runId)) return null
  if (!value.operationKind || !LIBRARY_DIAGNOSTICS_OPERATION_KINDS.has(value.operationKind)) return null
  const backendDurationMs = normalizeDiagnosticDuration(value.backendDurationMs)
  const reloadDurationMs = normalizeDiagnosticDuration(value.reloadDurationMs)
  const totalDurationMs = normalizeDiagnosticDuration(value.totalDurationMs)
  if (backendDurationMs === null || reloadDurationMs === null || totalDurationMs === null) return null

  const stepDurationMs: Partial<Record<LibraryReloadStep, number>> = {}
  const stepRequestCount: Partial<Record<LibraryReloadStep, number>> = {}
  const stepResultCount: Partial<Record<LibraryReloadStep, number>> = {}
  if (value.stepDurationMs && typeof value.stepDurationMs === 'object') {
    for (const [rawStep, rawDuration] of Object.entries(value.stepDurationMs)) {
      if (!LIBRARY_RELOAD_STEPS.has(rawStep as LibraryReloadStep)) continue
      const duration = normalizeDiagnosticDuration(rawDuration)
      if (duration !== null) stepDurationMs[rawStep as LibraryReloadStep] = duration
    }
  }
  if (value.stepRequestCount && typeof value.stepRequestCount === 'object') {
    for (const [rawStep, rawCount] of Object.entries(value.stepRequestCount)) {
      if (!LIBRARY_RELOAD_STEPS.has(rawStep as LibraryReloadStep)) continue
      const count = Number(rawCount)
      if (Number.isSafeInteger(count) && count >= 0 && count <= 10_000_000) {
        stepRequestCount[rawStep as LibraryReloadStep] = count
      }
    }
  }
  if (value.stepResultCount && typeof value.stepResultCount === 'object') {
    for (const [rawStep, rawCount] of Object.entries(value.stepResultCount)) {
      if (!LIBRARY_RELOAD_STEPS.has(rawStep as LibraryReloadStep)) continue
      const count = Number(rawCount)
      if (Number.isSafeInteger(count) && count >= 0 && count <= 100_000_000) {
        stepResultCount[rawStep as LibraryReloadStep] = count
      }
    }
  }

  return {
    runId: value.runId,
    operationKind: value.operationKind,
    backendDurationMs,
    reloadDurationMs,
    totalDurationMs,
    stepDurationMs,
    stepRequestCount,
    stepResultCount
  }
}

ipcMain.handle('library-diagnostics:getStatus', () => getLibraryDiagnosticsStatusSnapshot())

ipcMain.handle('library-diagnostics:setEnabled', async (_event, rawEnabled: unknown) => {
  const enabled = Boolean(rawEnabled)
  await library.setAppMeta(LIBRARY_DIAGNOSTICS_ENABLED_META_KEY, enabled ? '1' : '0')
  if (!libraryDiagnosticsService) return getLibraryDiagnosticsStatusSnapshot()
  return libraryDiagnosticsService.setEnabled(enabled)
})

ipcMain.handle('library-diagnostics:revealCurrentLog', () => (
  libraryDiagnosticsService?.revealCurrentLog() ?? false
))

ipcMain.handle('library-diagnostics:revealPreviousLog', () => (
  libraryDiagnosticsService?.revealPreviousLog() ?? false
))

ipcMain.handle('library-diagnostics:logRendererTiming', async (_event, rawValue: unknown) => {
  const timing = normalizeLibraryRendererTimingEvent(rawValue)
  if (!timing || !libraryDiagnosticsService) return false
  return libraryDiagnosticsService.logEvent('renderer_reload_finished', {
    operationKind: timing.operationKind,
    backendDurationMs: timing.backendDurationMs,
    reloadDurationMs: timing.reloadDurationMs,
    totalDurationMs: timing.totalDurationMs,
    stepDurationMs: timing.stepDurationMs,
    stepRequestCount: timing.stepRequestCount,
    stepResultCount: timing.stepResultCount
  }, timing.runId)
})

ipcMain.handle('updates:check', async () => {
  return checkForUpdates(app.getVersion())
})

ipcMain.handle('updates:openReleasesPage', async (_event, releaseUrl: unknown) => {
  const targetUrl = resolveSafeReleaseUrl(releaseUrl)
  await shell.openExternal(targetUrl)
  return true
})

ipcMain.on('theme:setRuntimeIconDataUrl', (_event, payload: unknown) => {
  try {
    if (!applyRuntimeIconPayload(payload)) {
      console.warn('Ignored runtime icon update: invalid icon payload')
    }
  } catch (error) {
    console.warn('Failed to apply runtime icon update:', error)
  }
})

// Discord Rich Presence
ipcMain.handle('discord:configure', async (_event, options: DiscordRpcConfigureOptions) => {
  return discordRpcService.configure(options)
})

ipcMain.on('discord:updatePresence', (_event, update: DiscordPresenceUpdate) => {
  discordRpcService.updatePresence(update)
})

ipcMain.on('discord:clearPresence', () => {
  discordRpcService.clearPresence()
})

ipcMain.handle('discord:resolveCoverArt', async (_event, query: unknown) => {
  if (!query || typeof query !== 'object') return { status: 'not_found' as const }
  const normalized = query as Record<string, unknown>
  if (typeof normalized.album !== 'string') return { status: 'not_found' as const }

  return resolveDiscordCoverArtUrl({
    album: normalized.album,
    artist: typeof normalized.artist === 'string' ? normalized.artist : undefined,
    albumArtist: typeof normalized.albumArtist === 'string' ? normalized.albumArtist : undefined,
    title: typeof normalized.title === 'string' ? normalized.title : undefined
  })
})

// Last.fm scrobbling
ipcMain.handle('lastfm:getStatus', () => {
  return lastFmService.getStatus()
})

ipcMain.handle('lastfm:setEnabled', async (_event, enabled: unknown) => {
  const nextConfig: LastFmServiceConfig = {
    ...lastFmConfig,
    enabled: Boolean(enabled)
  }
  return applyLastFmConfig(nextConfig)
})

function normalizeLastFmCustomProfileInput(input: unknown): LastFmCustomProfileInput {
  const record = input && typeof input === 'object' && !Array.isArray(input)
    ? input as Record<string, unknown>
    : {}
  return {
    protocol: normalizeLastFmScrobbleProtocol(record.protocol),
    name: typeof record.name === 'string' ? record.name : '',
    apiBaseUrl: typeof record.apiBaseUrl === 'string' ? record.apiBaseUrl : '',
    username: typeof record.username === 'string' ? record.username : null,
    sessionKey: typeof record.sessionKey === 'string' ? record.sessionKey : null
  }
}

ipcMain.handle('lastfm:createCustomProfile', async (_event, input: unknown) => {
  return lastFmService.createCustomProfile(normalizeLastFmCustomProfileInput(input))
})

ipcMain.handle('lastfm:updateCustomProfile', async (_event, profileId: unknown, input: unknown) => {
  return lastFmService.updateCustomProfile(
    typeof profileId === 'string' ? profileId : '',
    normalizeLastFmCustomProfileInput(input)
  )
})

ipcMain.handle('lastfm:deleteCustomProfile', async (_event, profileId: unknown) => {
  return lastFmService.deleteCustomProfile(typeof profileId === 'string' ? profileId : '')
})

ipcMain.handle('lastfm:setActiveProfile', async (_event, profileId: unknown) => {
  return lastFmService.setActiveProfile(typeof profileId === 'string' ? profileId : '')
})

ipcMain.handle('lastfm:setProfileEnabled', async (_event, profileId: unknown, enabled: unknown) => {
  return lastFmService.setProfileEnabled(typeof profileId === 'string' ? profileId : '', Boolean(enabled))
})

ipcMain.handle('lastfm:beginAuth', async (_event, profileId: unknown) => {
  return lastFmService.beginAuth(typeof profileId === 'string' ? profileId : undefined)
})

ipcMain.handle('lastfm:finishAuth', async () => {
  return lastFmService.finishAuth()
})

ipcMain.handle('lastfm:disconnect', async () => {
  return lastFmService.disconnect()
})

ipcMain.handle('lastfm:disconnectProfile', async (_event, profileId: unknown) => {
  return lastFmService.disconnectProfile(typeof profileId === 'string' ? profileId : '')
})

ipcMain.handle('lastfm:resetToDefaults', async () => {
  return lastFmService.resetToDefaults()
})

// Lyrics
ipcMain.handle('lyrics:getStatus', () => {
  return lyricsService.getStatus()
})

ipcMain.handle('lyrics:setEnabled', async (_event, enabled: unknown) => {
  return applyLyricsConfig({
    enabled: Boolean(enabled),
    lrclibBaseUrl: lyricsLrclibBaseUrl
  })
})

ipcMain.handle('lyrics:setLrclibBaseUrl', async (_event, rawBaseUrl: unknown) => {
  const input = typeof rawBaseUrl === 'string' ? rawBaseUrl.trim() : ''
  const lrclibBaseUrl = input.length === 0
    ? LRCLIB_OFFICIAL_BASE_URL
    : parseLrclibBaseUrl(input)
  if (!lrclibBaseUrl) {
    throw new Error('Enter a valid HTTP or HTTPS LRCLIB base URL without credentials.')
  }
  return applyLyricsConfig({
    enabled: lyricsOnlineEnabled,
    lrclibBaseUrl
  })
})

ipcMain.handle('lyrics:getForTrack', async (_event, rawQuery: unknown) => {
  const query = normalizeLyricsTrackQuery(rawQuery)
  if (!query) {
    return {
      status: 'not_found' as const,
      reason: 'embedded-missing' as const
    }
  }
  return lyricsService.getForTrack(query)
})

ipcMain.handle('lyrics:refreshForTrack', async (_event, rawQuery: unknown) => {
  const query = normalizeLyricsTrackQuery(rawQuery)
  if (!query) {
    return {
      status: 'not_found' as const,
      reason: 'embedded-missing' as const
    }
  }
  return lyricsService.getForTrack(query, { forceRefresh: true })
})

ipcMain.handle('lyrics:getTrackOverride', (_event, rawTrackPath: unknown) => {
  const trackPath = typeof rawTrackPath === 'string' ? rawTrackPath.trim() : ''
  return lyricsService.getTrackOverride(trackPath)
})

ipcMain.handle('lyrics:importManualLyrics', async (
  _event,
  rawTrackPaths: unknown,
  rawLyricsText: unknown,
  rawFormat: unknown
) => {
  const trackPaths = normalizeLyricsTrackPaths(rawTrackPaths)
  const lyricsText = typeof rawLyricsText === 'string' ? rawLyricsText : ''
  return lyricsService.importManualLyrics(trackPaths, lyricsText, normalizeLyricsImportFormat(rawFormat))
})

ipcMain.handle('lyrics:clearManualLyrics', async (_event, rawTrackPaths: unknown) => {
  const trackPaths = normalizeLyricsTrackPaths(rawTrackPaths)
  return lyricsService.clearManualLyrics(trackPaths)
})

ipcMain.handle('lyrics:setTrackOffset', async (_event, rawTrackPaths: unknown, rawOffsetMs: unknown) => {
  const trackPaths = normalizeLyricsTrackPaths(rawTrackPaths)
  const offsetMs = normalizeLyricsOffsetMs(rawOffsetMs)
  if (offsetMs === null) {
    throw new Error('Invalid sync offset.')
  }
  return lyricsService.setTrackOffset(trackPaths, offsetMs)
})

ipcMain.handle('lyrics:resetToDefaults', async () => {
  await library.clearLyricsCache()
  return applyLyricsConfig({
    enabled: false,
    lrclibBaseUrl: LRCLIB_OFFICIAL_BASE_URL
  })
})

ipcMain.handle('subsonic:listSources', () => {
  return library.listSubsonicSources().map(toSubsonicSourcePayload)
})

ipcMain.handle('subsonic:createSource', async (_event, rawInput: SubsonicSourceCreateInput) => {
  const input = normalizeSubsonicSourceCreateInput(rawInput)
  const encryptedSecret = encryptSubsonicSecret(input.password)

  const created = await library.createSubsonicSource({
    name: input.name,
    base_url: input.baseUrl,
    username: input.username,
    secret_encrypted: encryptedSecret,
    enabled: input.enabled ? 1 : 0,
    last_status: input.enabled ? 'unknown' : 'disabled'
  })

  if (!input.enabled) {
    await setSubsonicSourceDisabledState(created.id)
    await library.persistLibraryDatabase()
  }

  broadcastSubsonicStatus(refreshSubsonicStatusCache(false))
  return toSubsonicSourcePayload(created)
})

ipcMain.handle('subsonic:updateSource', async (_event, sourceIdValue: unknown, rawInput: SubsonicSourceUpdateInput) => {
  const sourceId = Number(sourceIdValue)
  if (!Number.isInteger(sourceId) || sourceId <= 0) {
    throw new Error('Invalid Subsonic source id.')
  }

  const input = normalizeSubsonicSourceUpdateInput(rawInput)
  const updatePayload: {
    name?: string
    base_url?: string
    username?: string
    secret_encrypted?: string
    enabled?: number
    last_status?: SubsonicSourceLastStatus
    last_error?: string | null
  } = {}

  if (input.name !== undefined) updatePayload.name = input.name
  if (input.baseUrl !== undefined) updatePayload.base_url = input.baseUrl
  if (input.username !== undefined) updatePayload.username = input.username
  if (input.password !== undefined) {
    updatePayload.secret_encrypted = encryptSubsonicSecret(input.password)
  }
  if (input.enabled !== undefined) {
    updatePayload.enabled = input.enabled ? 1 : 0
    updatePayload.last_status = input.enabled ? 'unknown' : 'disabled'
    if (!input.enabled) {
      updatePayload.last_error = null
    }
  }

  const updated = await library.updateSubsonicSource(sourceId, updatePayload)
  if (input.enabled === false) {
    await setSubsonicSourceDisabledState(sourceId)
    await library.persistLibraryDatabase()
  }

  broadcastSubsonicStatus(refreshSubsonicStatusCache(false))
  return toSubsonicSourcePayload(updated)
})

ipcMain.handle('subsonic:deleteSource', async (_event, sourceIdValue: unknown, purgeTracksValue: unknown) => {
  const sourceId = Number(sourceIdValue)
  if (!Number.isInteger(sourceId) || sourceId <= 0) {
    throw new Error('Invalid Subsonic source id.')
  }
  const purgeTracks = Boolean(purgeTracksValue)
  await library.deleteSubsonicSource(sourceId, purgeTracks)
  clearSubsonicSyncProgress(sourceId)
  broadcastSubsonicStatus(refreshSubsonicStatusCache(false))
})

ipcMain.handle('subsonic:testSource', async (_event, rawInput: SubsonicSourceTestInput): Promise<SubsonicSourceTestResult> => {
  const sourceId = typeof rawInput?.sourceId === 'number' && Number.isInteger(rawInput.sourceId) && rawInput.sourceId > 0
    ? rawInput.sourceId
    : null
  try {
    const resolved = resolveSubsonicTestConnectionInput(rawInput)
    await testSubsonicConnection(resolved, { timeoutMs: 12_000, retries: 1 })
    if (sourceId !== null) {
      clearSubsonicSyncProgress(sourceId)
      await library.updateSubsonicSourceStatus(sourceId, {
        status: 'ok',
        error: null,
        checkedAt: Date.now()
      })
      broadcastSubsonicStatus(refreshSubsonicStatusCache(subsonicSyncInFlight))
    }
    return {
      ok: true,
      message: 'Connection successful.'
    }
  } catch (error) {
    const message = error instanceof Error ? error.message : 'Connection test failed.'
    if (sourceId !== null) {
      clearSubsonicSyncProgress(sourceId)
      await library.updateSubsonicSourceStatus(sourceId, {
        status: 'error',
        error: message,
        checkedAt: Date.now()
      })
      broadcastSubsonicStatus(refreshSubsonicStatusCache(subsonicSyncInFlight))
    }
    return {
      ok: false,
      message: 'Connection failed.',
      error: message
    }
  }
})

ipcMain.handle('subsonic:syncSource', async (_event, sourceIdValue: unknown, syncSessionKeyValue?: unknown) => {
  const sourceId = Number(sourceIdValue)
  if (!Number.isInteger(sourceId) || sourceId <= 0) {
    throw new Error('Invalid Subsonic source id.')
  }
  await runSubsonicSync(sourceId, normalizeLatestSyncSessionKey(syncSessionKeyValue))
})

ipcMain.handle('subsonic:syncAll', async (_event, syncSessionKeyValue?: unknown) => {
  await runSubsonicSync(undefined, normalizeLatestSyncSessionKey(syncSessionKeyValue))
})

ipcMain.handle('subsonic:getStatus', () => {
  return refreshSubsonicStatusCache(subsonicSyncInFlight)
})

ipcMain.handle('jellyfin:listSources', () => {
  return library.listJellyfinSources().map(toJellyfinSourcePayload)
})

ipcMain.handle('jellyfin:createSource', async (_event, rawInput: JellyfinSourceCreateInput) => {
  const input = normalizeJellyfinSourceCreateInput(rawInput)
  const encryptedSecret = encryptJellyfinSecret(input.password)

  const created = await library.createJellyfinSource({
    name: input.name,
    base_url: input.baseUrl,
    username: input.username,
    secret_encrypted: encryptedSecret,
    enabled: input.enabled ? 1 : 0,
    last_status: input.enabled ? 'unknown' : 'disabled'
  })

  if (!input.enabled) {
    await setJellyfinSourceDisabledState(created.id)
    await library.persistLibraryDatabase()
  }
  clearJellyfinAuthContext(created.id)

  broadcastJellyfinStatus(refreshJellyfinStatusCache(false))
  return toJellyfinSourcePayload(created)
})

ipcMain.handle('jellyfin:updateSource', async (_event, sourceIdValue: unknown, rawInput: JellyfinSourceUpdateInput) => {
  const sourceId = Number(sourceIdValue)
  if (!Number.isInteger(sourceId) || sourceId <= 0) {
    throw new Error('Invalid Jellyfin source id.')
  }

  const input = normalizeJellyfinSourceUpdateInput(rawInput)
  const updatePayload: {
    name?: string
    base_url?: string
    username?: string
    secret_encrypted?: string
    enabled?: number
    last_status?: JellyfinSourceLastStatus
    last_error?: string | null
  } = {}

  if (input.name !== undefined) updatePayload.name = input.name
  if (input.baseUrl !== undefined) updatePayload.base_url = input.baseUrl
  if (input.username !== undefined) updatePayload.username = input.username
  if (input.password !== undefined) {
    updatePayload.secret_encrypted = encryptJellyfinSecret(input.password)
  }
  if (input.enabled !== undefined) {
    updatePayload.enabled = input.enabled ? 1 : 0
    updatePayload.last_status = input.enabled ? 'unknown' : 'disabled'
    if (!input.enabled) {
      updatePayload.last_error = null
    }
  }

  const updated = await library.updateJellyfinSource(sourceId, updatePayload)
  clearJellyfinAuthContext(sourceId)
  if (input.enabled === false) {
    await setJellyfinSourceDisabledState(sourceId)
    await library.persistLibraryDatabase()
  }

  broadcastJellyfinStatus(refreshJellyfinStatusCache(false))
  return toJellyfinSourcePayload(updated)
})

ipcMain.handle('jellyfin:deleteSource', async (_event, sourceIdValue: unknown, purgeTracksValue: unknown) => {
  const sourceId = Number(sourceIdValue)
  if (!Number.isInteger(sourceId) || sourceId <= 0) {
    throw new Error('Invalid Jellyfin source id.')
  }
  const purgeTracks = Boolean(purgeTracksValue)
  await library.deleteJellyfinSource(sourceId, purgeTracks)
  clearJellyfinAuthContext(sourceId)
  clearJellyfinSyncProgress(sourceId)
  broadcastJellyfinStatus(refreshJellyfinStatusCache(false))
})

ipcMain.handle('jellyfin:testSource', async (_event, rawInput: JellyfinSourceTestInput): Promise<JellyfinSourceTestResult> => {
  const sourceId = typeof rawInput?.sourceId === 'number' && Number.isInteger(rawInput.sourceId) && rawInput.sourceId > 0
    ? rawInput.sourceId
    : null
  try {
    const resolved = resolveJellyfinTestConnectionInput(rawInput)
    await testJellyfinConnection(resolved, { timeoutMs: 12_000, retries: 1 })
    if (sourceId !== null) {
      clearJellyfinSyncProgress(sourceId)
      await library.updateJellyfinSourceStatus(sourceId, {
        status: 'ok',
        error: null,
        checkedAt: Date.now()
      })
      broadcastJellyfinStatus(refreshJellyfinStatusCache(jellyfinSyncInFlight))
    }
    return {
      ok: true,
      message: 'Connection successful.'
    }
  } catch (error) {
    const message = error instanceof Error ? error.message : 'Connection test failed.'
    if (sourceId !== null) {
      clearJellyfinSyncProgress(sourceId)
      await library.updateJellyfinSourceStatus(sourceId, {
        status: 'error',
        error: message,
        checkedAt: Date.now()
      })
      broadcastJellyfinStatus(refreshJellyfinStatusCache(jellyfinSyncInFlight))
    }
    return {
      ok: false,
      message: 'Connection failed.',
      error: message
    }
  }
})

ipcMain.handle('jellyfin:syncSource', async (_event, sourceIdValue: unknown, syncSessionKeyValue?: unknown) => {
  const sourceId = Number(sourceIdValue)
  if (!Number.isInteger(sourceId) || sourceId <= 0) {
    throw new Error('Invalid Jellyfin source id.')
  }
  await runJellyfinSync(sourceId, normalizeLatestSyncSessionKey(syncSessionKeyValue))
})

ipcMain.handle('jellyfin:syncAll', async (_event, syncSessionKeyValue?: unknown) => {
  await runJellyfinSync(undefined, normalizeLatestSyncSessionKey(syncSessionKeyValue))
})

ipcMain.handle('jellyfin:getStatus', () => {
  return refreshJellyfinStatusCache(jellyfinSyncInFlight)
})

// ============================================
// File dialog IPC handlers
// ============================================

// Open file dialog for audio files
ipcMain.handle('dialog:openAudioFile', async () => {
  if (!mainWindow) return null

  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Open Audio File',
    filters: AUDIO_FILTERS,
    properties: ['openFile']
  })

  if (result.canceled || result.filePaths.length === 0) {
    return null
  }

  const filePath = result.filePaths[0]
  const metadata = await loadAudioMetadata(filePath)
  return {
    path: filePath,
    name: basename(filePath),
    metadata: metadata ?? undefined
  }
})

// Open folder dialog
ipcMain.handle('dialog:openAudioFolder', async () => {
  if (!mainWindow) return null

  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Add Music Folder',
    properties: ['openDirectory']
  })

  if (result.canceled || result.filePaths.length === 0) {
    return null
  }

  return result.filePaths[0]
})

// Load a specific audio file
ipcMain.handle('audio:loadFile', async (event, filePath: string, options?: LoadAudioFileOptions) => {
  return loadAudioFile(filePath, options, {
    onRemoteLoadProgress: (progress) => {
      event.sender.send('audio:progressiveLoadProgress', progress)
      event.sender.send('audio:remoteLoadProgress', progress)
    }
  })
})

ipcMain.handle('audio:getMetadata', async (_event, filePath: string) => {
  return loadAudioMetadata(filePath)
})

ipcMain.handle('audio:getFileStat', async (_event, filePath: string) => {
  if (!filePath || isSubsonicPath(filePath) || isJellyfinPath(filePath)) return null
  try {
    const fileStat = await stat(filePath)
    return {
      size: fileStat.size,
      mtimeMs: Math.round(fileStat.mtimeMs)
    }
  } catch {
    return null
  }
})

// Decode with FFmpeg when WebAudio decodeAudioData cannot handle the codec.
ipcMain.handle('audio:decodeWithFfmpeg', async (_event, filePath: string) => {
  return decodeAudioWithFfmpeg(filePath)
})

// Decode a local Standard-mode source directly to the float32 PCM consumed by
// WebAudio. Keeping this separate from the compatibility WAV decoder above
// lets callers opt in while retaining decodeAudioData only when full-buffer decoding is safe.
ipcMain.handle('audio:decodeLocalAudioToPcm', async (
  event,
  requestId: number,
  filePath: string,
  outputSampleRate: number,
  expectedChannels?: number | null,
  priority?: 'interactive' | 'background'
) => {
  const handlerStartedAtMs = mainDiagnosticNow()
  try {
    return await decodeLocalAudioToPcm(
      event.sender,
      requestId,
      filePath,
      outputSampleRate,
      expectedChannels,
      priority,
      handlerStartedAtMs
    )
  } catch (error) {
    if (error instanceof LocalPcmDecodeLimitError) {
      return {
        refused: true,
        code: LOCAL_PCM_DECODE_LIMIT_EXCEEDED_CODE,
        message: error.message
      }
    }
    throw error
  }
})

// Large Standard PCM results can be delivered as a bounded response stream.
// The renderer still waits for the complete buffer before touching playback;
// only the transport overlaps with FFmpeg. The invoke handler above remains
// the compatibility fallback for setup/protocol failures.
ipcMain.on('audio:decodeLocalAudioToPcmStream', (event, requestValue: unknown) => {
  const ports = event.ports
  const port = ports.length === 1 ? ports[0] : null
  for (let index = port ? 1 : 0; index < ports.length; index += 1) {
    try { ports[index].close() } catch { /* renderer teardown race */ }
  }
  if (!port) return

  const request = requestValue && typeof requestValue === 'object'
    ? requestValue as Record<string, unknown>
    : null
  const requestId = Number(request?.requestId)
  const nonce = request?.nonce
  const senderIsMainFrame = Boolean(
    mainWindow
    && !mainWindow.isDestroyed()
    && event.sender === mainWindow.webContents
    && event.senderFrame === mainWindow.webContents.mainFrame
  )
  const requestIsValid = validateLocalPcmStreamOpenRequest(request)

  if (
    !senderIsMainFrame
    || request?.version !== LOCAL_PCM_STREAM_PROTOCOL_VERSION
    || !requestIsValid
  ) {
    try {
      port.postMessage({
        type: 'error',
        version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
        requestId: Number.isSafeInteger(requestId) ? requestId : -1,
        nonce: typeof nonce === 'string' ? nonce : '',
        kind: 'transport',
        code: 'PCM_STREAM_REQUEST_REJECTED',
        message: 'PCM stream request was rejected.'
      })
    } catch {
      // The requester may already have torn down its half of the port.
    }
    try { port.close() } catch { /* renderer teardown race */ }
    return
  }

  // Narrowed by the shared request validator above.
  const validNonce = nonce as string

  try {
    normalizeLocalPcmDecodeRequest(
      requestId,
      request?.filePath,
      request?.outputSampleRate,
      request?.expectedChannels,
      request?.priority
    )
  } catch (error) {
    try {
      port.postMessage({
        type: 'error',
        version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
        requestId,
        nonce: validNonce,
        kind: 'decode',
        code: 'PCM_STREAM_REQUEST_INVALID',
        message: error instanceof Error ? error.message : 'PCM stream request was invalid.'
      })
    } catch {
      // The requester may already have torn down its half of the port.
    }
    try { port.close() } catch { /* renderer teardown race */ }
    return
  }

  const handlerStartedAtMs = mainDiagnosticNow()
  void decodeLocalAudioToPcm(
    event.sender,
    requestId,
    request?.filePath,
    request?.outputSampleRate,
    request?.expectedChannels,
    request?.priority,
    handlerStartedAtMs,
    { port, nonce: validNonce }
  ).catch(() => {
    // The stream protocol reports decode/transport failure before settlement.
  })
})

ipcMain.handle('audio:cancelLocalAudioDecode', async (event, requestId: number) => {
  cancelLocalAudioDecode(event.sender, requestId)
})

ipcMain.handle('audio:promoteLocalAudioDecode', async (event, requestId: number) => {
  promoteLocalAudioDecode(event.sender, requestId)
})

// Loudness for playback normalization: stored value or a fresh ffmpeg ebur128 pass.
ipcMain.handle('audio:analyzeTrackLoudness', async (_event, filePath: string) => {
  return analyzeTrackLoudness(filePath, 'interactive')
})

ipcMain.handle('audio:warmupTrackLoudness', async (_event, filePath: string) => {
  return analyzeTrackLoudness(filePath, 'background')
})

ipcMain.handle('audio:supersedeTrackLoudness', async (_event, filePath: string | null) => {
  supersedeInteractiveLoudness(filePath)
})

ipcMain.handle('audio:storeTrackLoudness', async (_event, filePath: string, payload: RendererTrackLoudnessPayload) => {
  return storeRendererTrackLoudness(filePath, payload)
})

ipcMain.handle('audio:startRemoteStream', async (event, filePath: string, outputSampleRate: number, expectedChannels?: number | null) => {
  return startProgressiveStreamSession(event.sender, filePath, outputSampleRate, expectedChannels)
})

ipcMain.handle('audio:cancelRemoteStream', async (_event, sessionId: number) => {
  await cancelProgressiveStreamSession(sessionId)
})

ipcMain.handle('audio:startProgressiveStream', async (
  event,
  filePath: string,
  outputSampleRate: number,
  expectedChannels?: number | null,
  options?: ProgressiveStreamStartOptions
) => {
  return startProgressiveStreamSession(event.sender, filePath, outputSampleRate, expectedChannels, options)
})

ipcMain.on('audio:updateProgressiveStreamPosition', (event, sessionId: number, currentFrame: number) => {
  const session = remoteStreamSessions.get(sessionId)
  if (!session || session.sender !== event.sender || session.sourceType !== 'local') return

  const normalizedFrame = Number.isFinite(currentFrame)
    ? Math.max(0, Math.min(session.decodedFrames, Math.floor(currentFrame)))
    : 0
  session.rendererReady = true
  session.consumedFrames = Math.max(session.consumedFrames, normalizedFrame)
  updateLocalProgressiveStreamBackpressure(session)
})

ipcMain.handle('audio:cancelProgressiveStream', async (_event, sessionId: number) => {
  await cancelProgressiveStreamSession(sessionId)
})

ipcMain.handle('audio:getReplayGainScanEnabled', () => {
  return replayGainScanEnabled
})

ipcMain.handle('audio:setReplayGainScanEnabled', async (_event, enabledValue: unknown) => {
  replayGainScanEnabled = Boolean(enabledValue)
  library.setReplayGainScanEnabled(replayGainScanEnabled)

  try {
    await library.setAppMeta(REPLAYGAIN_SCAN_ENABLED_META_KEY, replayGainScanEnabled ? '1' : '0')
  } catch (error) {
    console.warn('Failed to persist ReplayGain scan setting:', error)
  }

  if (!replayGainScanEnabled) {
    if (replayGainBackfillTimer !== null) {
      clearTimeout(replayGainBackfillTimer)
      replayGainBackfillTimer = null
    }
    try {
      await library.setAppMeta(REPLAYGAIN_BACKFILL_MIGRATION_KEY, '0')
    } catch (error) {
      console.warn('Failed to reset ReplayGain backfill migration flag:', error)
    }
  } else {
    scheduleReplayGainBackfillMigration()
  }

  return replayGainScanEnabled
})

// ============================================
// Generic file dialog & I/O handlers
// ============================================

ipcMain.handle('hrtf-profiles:list', async () => getHrtfProfileService().list())

ipcMain.handle('hrtf-profiles:chooseCandidate', async (): Promise<HrtfProfileCandidateResult> => {
  if (!mainWindow) {
    return { ok: false, error: { code: 'storage-error', message: 'The Astra window is not available.' } }
  }
  const result = await dialog.showOpenDialog(mainWindow, {
    title: 'Import HRTF Profile',
    filters: [{ name: 'AES69 SOFA HRTF', extensions: ['sofa'] }],
    properties: ['openFile'],
  })
  if (result.canceled || result.filePaths.length === 0) {
    return { ok: false, error: { code: 'cancelled', message: 'No HRTF profile was selected.' } }
  }
  const filePath = result.filePaths[0]
  if (extname(filePath).toLowerCase() !== '.sofa') {
    return { ok: false, error: { code: 'invalid-extension', message: 'Choose an AES69 .sofa HRTF profile.' } }
  }
  try {
    const info = await stat(filePath)
    if (!info.isFile() || info.size <= 0 || info.size > HRTF_PROFILE_MAX_BYTES) {
      return {
        ok: false,
        error: {
          code: 'file-too-large',
          message: `SOFA profiles must be no larger than ${HRTF_PROFILE_MAX_BYTES / (1024 * 1024)} MiB.`,
        },
      }
    }
    const bytes = await readFile(filePath)
    if (bytes.byteLength === 0 || bytes.byteLength > HRTF_PROFILE_MAX_BYTES) {
      return {
        ok: false,
        error: {
          code: 'file-too-large',
          message: `SOFA profiles must be no larger than ${HRTF_PROFILE_MAX_BYTES / (1024 * 1024)} MiB.`,
        },
      }
    }
    return {
      ok: true,
      candidate: {
        fileName: basename(filePath),
        sizeBytes: bytes.byteLength,
        bytes: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer,
      },
    }
  } catch (error) {
    return {
      ok: false,
      error: { code: 'storage-error', message: error instanceof Error ? error.message : 'Failed to read the SOFA profile.' },
    }
  }
})

ipcMain.handle('hrtf-profiles:commit', async (
  _event,
  input: { fileName?: unknown; bytes?: unknown }
): Promise<HrtfProfileCommitResult> => {
  if (!input || typeof input.fileName !== 'string') {
    return { ok: false, error: { code: 'storage-error', message: 'Invalid HRTF import request.' } }
  }
  const raw = input.bytes
  const bytes = raw instanceof ArrayBuffer
    ? new Uint8Array(raw)
    : ArrayBuffer.isView(raw)
      ? new Uint8Array(raw.buffer, raw.byteOffset, raw.byteLength)
      : null
  if (!bytes) return { ok: false, error: { code: 'storage-error', message: 'The HRTF profile data is missing.' } }
  return getHrtfProfileService().commit(input.fileName, bytes)
})

ipcMain.handle('hrtf-profiles:read', async (_event, profileId: unknown) => {
  if (typeof profileId !== 'string') {
    return { ok: false, error: { code: 'not-found', message: 'Invalid HRTF profile identifier.' } }
  }
  return getHrtfProfileService().read(profileId)
})

ipcMain.handle('hrtf-profiles:remove', async (_event, profileId: unknown) => {
  if (typeof profileId !== 'string') {
    return { ok: false, error: { code: 'not-found', message: 'Invalid HRTF profile identifier.' } }
  }
  return getHrtfProfileService().remove(profileId, (filePath) => shell.trashItem(filePath))
})

ipcMain.handle('dialog:showSaveDialog', async (_event, options: {
  title?: string
  defaultPath?: string
  filters?: { name: string; extensions: string[] }[]
}) => {
  if (!mainWindow) return null
  const result = await dialog.showSaveDialog(mainWindow, {
    title: options.title,
    defaultPath: options.defaultPath,
    filters: options.filters,
  })
  if (result.canceled || !result.filePath) return null
  rememberUserChosenSavePath(result.filePath)
  return result.filePath
})

ipcMain.handle('dialog:openFile', async (_event, options: {
  title?: string
  filters?: { name: string; extensions: string[] }[]
}) => {
  if (!mainWindow) return null
  const result = await dialog.showOpenDialog(mainWindow, {
    title: options.title,
    filters: options.filters,
    properties: ['openFile'],
  })
  if (result.canceled || result.filePaths.length === 0) return null
  return result.filePaths[0]
})

const FS_READ_TEXT_ALLOWED_EXTENSIONS = new Set([
  '.json', '.txt', '.lrc', '.xlrc', '.csv', '.m3u', '.m3u8', '.xspf', '.wpl', '.asx'
])
const FS_READ_IMAGE_ALLOWED_EXTENSIONS = new Set([
  '.jpg', '.jpeg', '.png', '.gif', '.webp', '.bmp', '.tiff', '.avif'
])
const FS_WRITE_ALLOWED_EXTENSIONS = new Set(['.json', '.txt', '.lrc', '.csv'])
const FS_WRITE_MAX_BYTES = 10 * 1024 * 1024 // 10 MB

// Paths this process handed back from a save dialog, which the settings-transfer write
// channel is restricted to. See main/utils/settingsTransferWrite.ts for the rationale.
const userChosenSavePaths = new Set<string>()
const USER_CHOSEN_SAVE_PATH_LIMIT = 32

function rememberUserChosenSavePath(filePath: string): void {
  // Bounded so a session of repeated exports cannot grow this without limit.
  if (userChosenSavePaths.size >= USER_CHOSEN_SAVE_PATH_LIMIT) {
    const oldest = userChosenSavePaths.values().next()
    if (!oldest.done) userChosenSavePaths.delete(oldest.value)
  }
  userChosenSavePaths.add(filePath)
}

ipcMain.handle('fs:readTextFile', async (_event, filePath: unknown) => {
  if (typeof filePath !== 'string' || filePath.trim().length === 0) {
    throw new Error('Invalid file path.')
  }
  const ext = extname(filePath).toLowerCase()
  if (!FS_READ_TEXT_ALLOWED_EXTENSIONS.has(ext)) {
    throw new Error(`File type not permitted for reading: ${ext || '(none)'}`)
  }
  return readFile(filePath, 'utf-8')
})

ipcMain.handle('fs:readDataUrl', async (_event, filePath: unknown) => {
  if (typeof filePath !== 'string' || filePath.trim().length === 0) {
    throw new Error('Invalid file path.')
  }
  const ext = extname(filePath).toLowerCase()
  if (!FS_READ_IMAGE_ALLOWED_EXTENSIONS.has(ext)) {
    throw new Error(`File type not permitted for reading: ${ext || '(none)'}`)
  }
  const data = await readFile(filePath)
  if (data.length === 0) return null
  return toDataUrl(detectArtworkMimeType(filePath.toLowerCase(), data), data)
})

ipcMain.handle('fs:writeTextFile', async (_event, filePath: unknown, content: unknown) => {
  if (typeof filePath !== 'string' || filePath.trim().length === 0) {
    throw new Error('Invalid file path.')
  }
  if (typeof content !== 'string') {
    throw new Error('Invalid content.')
  }
  const ext = extname(filePath).toLowerCase()
  if (!FS_WRITE_ALLOWED_EXTENSIONS.has(ext)) {
    throw new Error(`File type not permitted for writing: ${ext || '(none)'}`)
  }
  if (Buffer.byteLength(content, 'utf-8') > FS_WRITE_MAX_BYTES) {
    throw new Error('Content exceeds maximum allowed size.')
  }
  await writeFile(filePath, content, 'utf-8')
  return true
})

ipcMain.handle('settings-transfer:writeFile', async (_event, filePath: unknown, content: unknown) => {
  const check = checkSettingsTransferWrite({
    filePath,
    content,
    byteLength: typeof content === 'string' ? Buffer.byteLength(content, 'utf-8') : Number.NaN,
    isUserChosenPath: (candidate) => userChosenSavePaths.has(candidate),
    extensionOf: extname,
  })
  if (!check.ok) throw new Error(check.error)

  await writeFile(filePath as string, content as string, 'utf-8')
  // One dialog grants one write; re-exporting means picking a destination again.
  userChosenSavePaths.delete(filePath as string)
  return true
})

ipcMain.handle('fs:revealFileInFolder', async (_event, filePath: unknown) => {
  if (typeof filePath !== 'string') {
    return false
  }

  const normalizedPath = filePath.trim()
  if (normalizedPath.length === 0) {
    return false
  }

  try {
    shell.showItemInFolder(normalizedPath)
    return true
  } catch (error) {
    console.warn('Failed to reveal file in folder:', error)
    return false
  }
})

// ============================================
// Library IPC handlers
// ============================================

// Get all tracks
ipcMain.handle('library:getTracks', () => {
  return library.getAllTracks()
})

ipcMain.handle('library:getTracksPage', (_event, request?: library.LibraryTrackPageRequest) => {
  return library.getTrackPage(request)
})

ipcMain.handle('library:getTracksByPaths', (_event, trackPaths: string[]) => {
  return library.getTracksByPaths(trackPaths)
})

ipcMain.handle('library:getAvailableTrackPaths', () => {
  return library.getAvailableLibraryTrackPaths()
})

ipcMain.handle('library:getHomeDashboard', (_event, query?: import('../types/home').HomeDashboardQuery) => {
  return library.getHomeDashboard(query)
})

// Get tracks by artist
ipcMain.handle('library:getTracksByArtist', (_event, artist: string, mode?: library.ArtistBrowseMode) => {
  return library.getTracksByArtist(artist, mode)
})

ipcMain.handle('library:getTracksByGenre', (_event, genre: string) => {
  return library.getTracksByGenre(genre)
})

ipcMain.handle('library:getTracksByYear', (_event, year: number | null) => {
  return library.getTracksByYear(year)
})

// Get tracks by album
ipcMain.handle('library:getTracksByAlbum', (_event, album: string, artist?: string, identityKey?: string) => {
  return library.getTracksByAlbum(album, artist, identityKey)
})

// Get all artists
ipcMain.handle('library:getArtists', (_event, mode?: library.ArtistBrowseMode) => {
  return library.getArtists(mode)
})

ipcMain.handle('library:getGenres', () => {
  return library.getGenres()
})

ipcMain.handle('library:setArtistImageFromFile', async (_event, artist: string, mode: library.ArtistBrowseMode, imagePath: string) => {
  await library.setArtistImageFromFile(artist, mode, imagePath)
})

ipcMain.handle('library:clearArtistImage', async (_event, artist: string, mode: library.ArtistBrowseMode) => {
  await library.clearArtistImage(artist, mode)
})

// Get all albums
ipcMain.handle('library:getAlbums', (_event, options?: library.AlbumListOptions) => {
  return library.getAlbums(options)
})

// Search tracks
ipcMain.handle('library:search', (_event, query: string) => {
  return library.searchTracks(query)
})

ipcMain.handle('library:getMetadataOverridePaths', () => {
  return library.getMetadataOverridePaths()
})

ipcMain.handle('library:clearMetadataOverrides', async (_event, trackPaths: string[]) => {
  return library.clearMetadataOverrides(trackPaths)
})

ipcMain.handle('library:saveMetadataEdits', async (_event, request: library.MetadataEditRequest) => {
  return library.saveMetadataEdits(request, (current, total, trackPath) => {
    mainWindow?.webContents.send('library:metadataEditProgress', { current, total, trackPath })
  })
})

ipcMain.handle('library:getTrackOverrideFields', (_event, trackPaths: string[]) => {
  return library.getTrackOverrideFields(trackPaths)
})

ipcMain.handle('library:getTrackOverrideSnapshots', (_event, trackPaths: string[]) => {
  return library.getTrackOverrideSnapshots(trackPaths)
})

ipcMain.handle('library:restoreTrackOverrides', async (_event, overrides: Record<string, library.TrackOverrideSnapshot | null>) => {
  return library.restoreTrackOverrides(overrides)
})

// Get library folders
ipcMain.handle('library:getFolders', () => {
  return library.getLibraryFolders()
})

ipcMain.handle('library:getFolderSubfolderSummary', async (_event, folderPath: string) => {
  return library.getFolderSubfolderSummary(folderPath)
})

ipcMain.handle('library:listFolderSubdirectories', async (_event, folderPath: string, parentRelativePath?: string) => {
  return library.listFolderSubdirectories(folderPath, parentRelativePath ?? '')
})

ipcMain.handle('library:addFolderWithoutScan', async (_event, folderPath: string) => {
  const folder = await library.addLibraryFolder(folderPath)
  if (!folder) {
    return { success: false, error: 'Folder already in library' }
  }
  const summary = await library.getFolderSubfolderSummary(folderPath)
  return { success: true, folder, summary }
})

type LibraryScanStage = 'scanning' | 'backfill' | 'cleanup'
type LibraryScanIssueLogEntry = library.LibraryScanIssue & { folderPath?: string }

interface LibraryScanIssueLog {
  total: number
  shown: number
  truncated: boolean
  entries: LibraryScanIssueLogEntry[]
}

let activeLibraryScanAbortController: AbortController | null = null
let activeLibraryScanStage: LibraryScanStage | null = null
const LIBRARY_SCAN_ISSUE_LOG_LIMIT = 200

interface LibraryWriteTransactionDiagnostics {
  beginMs: number
  commitMs: number
  persistMs: number
  rollbackMs: number
}

function mainDiagnosticNow(): number {
  return Number(process.hrtime.bigint()) / 1_000_000
}

function roundMainDiagnosticMs(value: number): number {
  return Math.round(Math.max(0, value) * 100) / 100
}

function createLibraryDiagnosticsRunId(): string {
  return `${Date.now().toString(36)}-${randomUUID()}`
}

function getLibraryRootKind(folderPath: string): 'drive_letter' | 'unc' | 'posix' | 'relative_or_other' {
  if (/^\\\\/.test(folderPath)) return 'unc'
  if (/^[a-zA-Z]:[\\/]/.test(folderPath)) return 'drive_letter'
  if (folderPath.startsWith('/')) return 'posix'
  return 'relative_or_other'
}

function getLibraryOperationStartDetails(
  operationKind: LibraryDiagnosticsOperationKind,
  folderPath?: string
): Record<string, unknown> {
  const sourceCounts = library.getTrackSourceCounts()
  return {
    operationKind,
    replayGainScanEnabled,
    totalTrackCount: sourceCounts.total,
    localTrackCount: sourceCounts.local,
    remoteTrackCount: sourceCounts.remote,
    folderCount: library.getLibraryFolders().length,
    rootKind: folderPath ? getLibraryRootKind(folderPath) : null,
    rootKindCounts: folderPath ? null : getLibraryRootKindCounts()
  }
}

function logLibraryDiagnosticsEvent(
  event: string,
  details: Record<string, unknown>,
  runId?: string,
  options: { flush?: boolean } = {}
): Promise<boolean> {
  return libraryDiagnosticsService?.logEvent(event, details, runId, options) ?? Promise.resolve(false)
}

function isLibraryDiagnosticsEnabled(): boolean {
  return libraryDiagnosticsService?.getStatus().enabled === true
}

async function logLibraryDiagnosticsOperationStart(
  operationKind: LibraryDiagnosticsOperationKind,
  runId: string,
  folderPath?: string
): Promise<void> {
  if (!isLibraryDiagnosticsEnabled()) return
  try {
    await logLibraryDiagnosticsEvent(
      'library_operation_started',
      getLibraryOperationStartDetails(operationKind, folderPath),
      runId,
      { flush: true }
    )
  } catch (error) {
    console.warn('Failed to prepare library operation diagnostics:', error)
  }
}

function logLibraryFolderCheckpoint(
  checkpoint: library.LibraryFolderRemovalCheckpoint,
  runId: string
): void {
  libraryDiagnosticsService?.logCheckpointSync('folder_removal_checkpoint', { ...checkpoint }, runId)
}

function logFolderScanDiagnostics(
  operationKind: LibraryDiagnosticsOperationKind,
  runId: string,
  folderIndex: number,
  folderCount: number,
  scanResult: library.LibraryFolderScanResult
): void {
  void logLibraryDiagnosticsEvent('scan_folder_finished', {
    operationKind,
    folderIndex,
    folderCount,
    added: scanResult.added,
    updated: scanResult.updated,
    errors: scanResult.errors,
    skippedDirectoryCount: scanResult.skippedDirs.length,
    ...scanResult.diagnostics
  }, runId)
}

async function finishLibraryDiagnosticsOperation(
  operationKind: LibraryDiagnosticsOperationKind,
  runId: string,
  startedAt: number,
  outcome: 'succeeded' | 'canceled' | 'failed',
  transaction: LibraryWriteTransactionDiagnostics | null,
  details: Record<string, unknown> = {}
): Promise<void> {
  await logLibraryDiagnosticsEvent('library_operation_finished', {
    operationKind,
    outcome,
    backendDurationMs: roundMainDiagnosticMs(mainDiagnosticNow() - startedAt),
    transaction,
    ...details
  }, runId)
}

function sendLibraryScanStage(stage: LibraryScanStage, message: string): void {
  activeLibraryScanStage = stage
  mainWindow?.webContents.send('library:scanStage', { stage, message })
}

function createLibraryScanProgressReporter(): (current: number, total: number, file: string) => void {
  return createThrottledLibraryScanProgressReporter(({ current, total, file }) => {
    mainWindow?.webContents.send('library:scanProgress', { current, total, file })
  })
}

function getScanErrorCode(error: unknown): string | undefined {
  if (!error || typeof error !== 'object' || !('code' in error)) return undefined
  return typeof error.code === 'string' ? error.code : undefined
}

function getScanErrorMessage(error: unknown): string {
  if (error instanceof Error && error.message) return error.message
  if (typeof error === 'string' && error.trim().length > 0) return error
  return 'Unknown error'
}

function createLibraryScanIssueFromError(
  phase: library.LibraryScanIssuePhase,
  path: string,
  error: unknown
): library.LibraryScanIssue {
  const code = getScanErrorCode(error)
  return {
    phase,
    path,
    code,
    message: getScanErrorMessage(error),
  }
}

function createLibraryScanIssueCollector(limit = LIBRARY_SCAN_ISSUE_LOG_LIMIT): {
  record: (issue: library.LibraryScanIssue, folderPath?: string) => void
  recordError: (phase: library.LibraryScanIssuePhase, path: string, error: unknown, folderPath?: string) => void
  build: () => LibraryScanIssueLog | undefined
} {
  const entries: LibraryScanIssueLogEntry[] = []
  let total = 0

  const record = (issue: library.LibraryScanIssue, folderPath?: string): void => {
    total += 1
    if (entries.length >= limit) return
    entries.push(folderPath ? { ...issue, folderPath } : issue)
  }

  const recordError = (
    phase: library.LibraryScanIssuePhase,
    path: string,
    error: unknown,
    folderPath?: string
  ): void => {
    record(createLibraryScanIssueFromError(phase, path, error), folderPath)
  }

  const build = (): LibraryScanIssueLog | undefined => {
    if (total <= 0) return undefined
    return {
      total,
      shown: entries.length,
      truncated: total > entries.length,
      entries,
    }
  }

  return { record, recordError, build }
}

function createLibraryScanAbortController(): AbortController {
  if (activeLibraryScanAbortController && !activeLibraryScanAbortController.signal.aborted) {
    throw new Error('A library scan is already in progress.')
  }

  const controller = new AbortController()
  activeLibraryScanAbortController = controller
  return controller
}

async function runLibraryScanOperation<T>(
  operation: (signal: AbortSignal) => Promise<T>,
  onTransactionDiagnostics?: (diagnostics: LibraryWriteTransactionDiagnostics) => void
): Promise<T> {
  const controller = createLibraryScanAbortController()
  let transactionStarted = false
  let beginMs = 0
  let commitMs = 0
  let persistMs = 0
  let rollbackMs = 0

  try {
    const beginStartedAt = mainDiagnosticNow()
    library.beginLibraryWriteTransaction()
    beginMs = mainDiagnosticNow() - beginStartedAt
    transactionStarted = true

    const result = await operation(controller.signal)

    const commitStartedAt = mainDiagnosticNow()
    library.commitLibraryWriteTransaction()
    commitMs = mainDiagnosticNow() - commitStartedAt
    transactionStarted = false
    const persistStartedAt = mainDiagnosticNow()
    await library.persistLibraryDatabase()
    persistMs = mainDiagnosticNow() - persistStartedAt

    return result
  } catch (error) {
    if (transactionStarted) {
      try {
        const rollbackStartedAt = mainDiagnosticNow()
        library.rollbackLibraryWriteTransaction()
        rollbackMs = mainDiagnosticNow() - rollbackStartedAt
      } catch (rollbackError) {
        console.warn('Failed to roll back canceled library scan transaction:', rollbackError)
      }
    }
    throw error
  } finally {
    if (activeLibraryScanAbortController === controller) {
      activeLibraryScanAbortController = null
    }
    activeLibraryScanStage = null
    if (onTransactionDiagnostics) {
      try {
        onTransactionDiagnostics({
          beginMs: roundMainDiagnosticMs(beginMs),
          commitMs: roundMainDiagnosticMs(commitMs),
          persistMs: roundMainDiagnosticMs(persistMs),
          rollbackMs: roundMainDiagnosticMs(rollbackMs)
        })
      } catch (error) {
        console.warn('Library transaction diagnostics callback failed:', error)
      }
    }
  }
}

ipcMain.handle('library:cancelScan', () => {
  if (!activeLibraryScanAbortController || activeLibraryScanAbortController.signal.aborted) {
    return { canceled: false }
  }

  activeLibraryScanAbortController.abort()
  sendLibraryScanStage(activeLibraryScanStage ?? 'scanning', 'Canceling scan...')
  logMemoryDiagnosticsMainEvent('library_scan_cancel_requested', {
    stage: activeLibraryScanStage ?? 'scanning'
  })
  return { canceled: true }
})

let activeIntegrityScanAbortController: AbortController | null = null

interface CompletedDuplicateScanSnapshot {
  runId: string
  groups: IntegrityDuplicateGroup[]
  members: Map<string, IntegrityDuplicateSnapshotMember>
}

let latestDuplicateScanSnapshot: CompletedDuplicateScanSnapshot | null = null

function normalizeIntegrityScanMode(value: unknown): IntegrityScanMode {
  if (value === 'duplicates') return 'duplicates'
  return value === 'deep' ? 'deep' : 'quick'
}

function normalizeIntegrityTrackPaths(value: unknown): string[] {
  if (!Array.isArray(value)) return []
  const normalized = value
    .map((trackPath) => (typeof trackPath === 'string' ? trackPath.trim() : ''))
    .filter((trackPath) => trackPath.length > 0)
  return Array.from(new Set(normalized))
}

function normalizeIntegrityScanScope(value: unknown): IntegrityScanScope {
  if (!value || typeof value !== 'object') return { type: 'all' }
  const scope = value as Partial<IntegrityScanScope> & { folderPath?: unknown; trackPath?: unknown; trackPaths?: unknown }
  if (scope.type === 'folder' && typeof scope.folderPath === 'string' && scope.folderPath.trim()) {
    return { type: 'folder', folderPath: scope.folderPath }
  }
  if (scope.type === 'track' && typeof scope.trackPath === 'string' && scope.trackPath.trim()) {
    return { type: 'track', trackPath: scope.trackPath }
  }
  if (scope.type === 'tracks' && Array.isArray(scope.trackPaths)) {
    const trackPaths = normalizeIntegrityTrackPaths(scope.trackPaths)
    if (trackPaths.length > 0) {
      return { type: 'tracks', trackPaths }
    }
  }
  return { type: 'all' }
}

function getIntegrityScopePath(scope: IntegrityScanScope): string {
  if (scope.type === 'folder') return scope.folderPath
  if (scope.type === 'track') return scope.trackPath
  if (scope.type === 'tracks') return `${scope.trackPaths.length} selected tracks`
  return ''
}

function isOnBatteryPowerMain(): boolean {
  if (!app.isReady()) return false
  try {
    return powerMonitor.isOnBatteryPower()
  } catch {
    return false
  }
}

function createIntegrityScanAbortController(): AbortController {
  if (activeIntegrityScanAbortController && !activeIntegrityScanAbortController.signal.aborted) {
    throw new Error('An integrity scan is already in progress.')
  }
  const controller = new AbortController()
  activeIntegrityScanAbortController = controller
  return controller
}

function sendIntegrityScanProgress(progress: IntegrityScanProgress): void {
  mainWindow?.webContents.send('library:integrityScanProgress', progress)
}

function sendIntegrityScanFinding(finding: IntegrityFinding): void {
  mainWindow?.webContents.send('library:integrityScanFinding', finding)
}

function sendIntegrityScanComplete(result: IntegrityScanResult): void {
  mainWindow?.webContents.send('library:integrityScanComplete', result)
}

function countIntegrityFindings(findings: readonly IntegrityFinding[]): Pick<IntegrityScanSummary, 'errors' | 'warnings' | 'info'> {
  let errors = 0
  let warnings = 0
  let info = 0
  for (const finding of findings) {
    if (finding.severity === 'error') {
      errors += 1
    } else if (finding.severity === 'warning') {
      warnings += 1
    } else {
      info += 1
    }
  }
  return { errors, warnings, info }
}

function createIntegrityFindingRecorder(runId: string, emitEvents = true): {
  findings: IntegrityFinding[]
  record: (finding: IntegrityFindingInput) => IntegrityFinding
} {
  const findings: IntegrityFinding[] = []
  let sequence = 0

  const record = (input: IntegrityFindingInput): IntegrityFinding => {
    sequence += 1
    const finding: IntegrityFinding = {
      ...input,
      id: `${runId}:${sequence}`
    }
    findings.push(finding)
    if (emitEvents) {
      sendIntegrityScanFinding(finding)
    }
    return finding
  }

  return { findings, record }
}

function buildIntegritySummary(
  mode: IntegrityScanMode,
  scope: IntegrityScanScope,
  findings: readonly IntegrityFinding[],
  duplicateGroups: readonly IntegrityDuplicateGroup[],
  scanned: number,
  skipped: number,
  canceled: boolean,
  startedAt: number
): IntegrityScanSummary {
  return {
    mode,
    scope,
    scanned,
    skipped,
    ...countIntegrityFindings(findings),
    duplicateGroups: duplicateGroups.length,
    duplicateFiles: new Set(duplicateGroups.flatMap((group) => group.members.map((member) => member.path))).size,
    exactDuplicateGroups: duplicateGroups.filter((group) => group.evidence === 'exact').length,
    possibleDuplicateGroups: duplicateGroups.filter((group) => group.evidence === 'possible').length,
    mixedDuplicateGroups: duplicateGroups.filter((group) => group.evidence === 'mixed').length,
    canceled,
    startedAt,
    completedAt: Date.now()
  }
}

function buildIntegrityResult(
  runId: string,
  mode: IntegrityScanMode,
  scope: IntegrityScanScope,
  findings: IntegrityFinding[],
  duplicateGroups: IntegrityDuplicateGroup[],
  scanned: number,
  skipped: number,
  canceled: boolean,
  startedAt: number
): IntegrityScanResult {
  return {
    runId,
    summary: buildIntegritySummary(mode, scope, findings, duplicateGroups, scanned, skipped, canceled, startedAt),
    findings,
    duplicateGroups
  }
}

async function scanIntegrityTarget(
  target: IntegrityScanTrackTarget,
  mode: IntegrityScanMode,
  ffmpegPath: string | null,
  signal?: AbortSignal
): Promise<IntegrityFindingInput[]> {
  if (mode === 'quick') {
    return quickScanIntegrityTrack(target, { signal })
  }

  if (!isFlacTarget(target)) {
    return []
  }

  if (!ffmpegPath) {
    return [{
      severity: 'error',
      code: 'ffmpeg_unavailable',
      path: target.path,
      title: target.title,
      message: 'FFmpeg is unavailable for deep integrity checks.',
      detail: 'A packaged or system FFmpeg binary could not be resolved.'
    }]
  }

  return deepScanFlacIntegrityTrack(target, ffmpegPath, { signal, onBattery: isOnBatteryPowerMain() })
}

async function runIntegrityScan(
  mode: IntegrityScanMode,
  scope: IntegrityScanScope
): Promise<IntegrityScanResult> {
  const controller = createIntegrityScanAbortController()
  const startedAt = Date.now()
  const runId = `integrity:${startedAt}`
  const recorder = createIntegrityFindingRecorder(runId)
  let scanned = 0
  let skipped = 0
  let total = 0
  let completed = 0
  let canceled = false
  let duplicateGroups: IntegrityDuplicateGroup[] = []
  let duplicateSnapshots = new Map<string, IntegrityDuplicateSnapshotMember>()
  latestDuplicateScanSnapshot = null

  try {
    sendIntegrityScanProgress({
      mode,
      scope,
      current: 0,
      total: 0,
      filePath: getIntegrityScopePath(scope),
      message: 'Preparing integrity scan...',
      phase: 'preparing'
    })

    if (mode === 'duplicates') {
      const allTargets = library.getIntegrityScanTrackTargets({ type: 'all' })
      total = allTargets.length
      sendIntegrityScanProgress({
        mode,
        scope,
        current: 0,
        total,
        filePath: getIntegrityScopePath(scope),
        message: total === 0 ? 'No local tracks to compare.' : 'Comparing duplicate candidates across the library...',
        phase: 'duplicates'
      })
      const output = await scanIntegrityDuplicates(allTargets, scope, runId, {
        signal: controller.signal,
        onBattery: isOnBatteryPowerMain(),
        onProgress: (current, progressTotal, filePath, message) => {
          completed = current
          total = progressTotal
          sendIntegrityScanProgress({
            mode,
            scope,
            current,
            total: progressTotal,
            filePath,
            message,
            phase: 'duplicates'
          })
        }
      })
      for (const finding of output.findings) recorder.record(finding)
      duplicateGroups = output.groups
      duplicateSnapshots = output.snapshots
      scanned = output.scanned
      skipped = output.skipped
      completed = scanned + skipped
      total = completed
    } else {
      const allTargets = library.getIntegrityScanTrackTargets(scope)
      const targets = mode === 'deep' ? allTargets.filter(isFlacTarget) : allTargets
      skipped = mode === 'deep' ? allTargets.length - targets.length : 0
      total = targets.length
      const ffmpegPath = mode === 'deep' && targets.length > 0 ? await resolveBinary('ffmpeg') : null
      const workerCount = resolveIntegrityWorkerCount(total, mode, {
        onBattery: isOnBatteryPowerMain()
      })

      sendIntegrityScanProgress({
        mode,
        scope,
        current: 0,
        total,
        filePath: getIntegrityScopePath(scope),
        message: total === 0 ? 'No matching local tracks to scan.' : `Scanning with ${workerCount} worker${workerCount === 1 ? '' : 's'}...`,
        phase: mode
      })

      await runIntegrityWithConcurrency(targets, workerCount, async (target) => {
        const phase = mode === 'deep' ? 'deep' : 'quick'
        sendIntegrityScanProgress({
          mode,
          scope,
          current: completed,
          total,
          filePath: target.path,
          message: mode === 'deep' ? 'Decoding FLAC and checking quality signals...' : 'Checking file headers and metadata...',
          phase
        })

        try {
          const findings = await scanIntegrityTarget(target, mode, ffmpegPath, controller.signal)
          for (const finding of findings) recorder.record(finding)
        } catch (error) {
          if (isIntegrityScanCancelledError(error)) throw error
          recorder.record({
            severity: 'error',
            code: 'integrity_scan_failed',
            path: target.path,
            title: target.title,
            message: 'Integrity scan failed for this file.',
            detail: error instanceof Error ? error.message : 'Unknown error'
          })
        } finally {
          scanned += 1
          completed += 1
          sendIntegrityScanProgress({
            mode,
            scope,
            current: completed,
            total,
            filePath: target.path,
            message: completed >= total ? 'Finalizing report...' : 'Continuing integrity scan...',
            phase
          })
        }
      }, { signal: controller.signal })
    }
  } catch (error) {
    if (isIntegrityScanCancelledError(error)) {
      canceled = true
    } else {
      throw error
    }
  } finally {
    if (activeIntegrityScanAbortController === controller) {
      activeIntegrityScanAbortController = null
    }
  }

  if (!canceled && mode === 'duplicates') {
    latestDuplicateScanSnapshot = {
      runId,
      groups: duplicateGroups,
      members: duplicateSnapshots
    }
  }
  const result = buildIntegrityResult(
    runId,
    mode,
    scope,
    recorder.findings,
    duplicateGroups,
    scanned,
    skipped,
    canceled,
    startedAt
  )
  sendIntegrityScanProgress({
    mode,
    scope,
    current: completed,
    total,
    filePath: getIntegrityScopePath(scope),
    message: canceled ? 'Integrity scan canceled.' : 'Integrity scan complete.',
    phase: canceled ? 'canceled' : 'complete'
  })
  sendIntegrityScanComplete(result)
  return result
}

ipcMain.handle('library:startIntegrityScan', async (_event, request?: { mode?: unknown; scope?: unknown }) => {
  const mode = normalizeIntegrityScanMode(request?.mode)
  const scope = normalizeIntegrityScanScope(request?.scope)
  return runIntegrityScan(mode, scope)
})

ipcMain.handle('library:cancelIntegrityScan', () => {
  if (!activeIntegrityScanAbortController || activeIntegrityScanAbortController.signal.aborted) {
    return { canceled: false }
  }
  activeIntegrityScanAbortController.abort()
  return { canceled: true }
})

function staleDuplicateTrashResult(runId: string, error: string): IntegrityDuplicateTrashResult {
  return {
    runId,
    stale: true,
    error,
    outcomes: [],
    replacements: {},
    remainingGroups: latestDuplicateScanSnapshot?.runId === runId
      ? latestDuplicateScanSnapshot.groups
      : []
  }
}

function refreshDuplicateGroupEvidence(groups: readonly IntegrityDuplicateGroup[]): IntegrityDuplicateGroup[] {
  return groups
    .filter((group) => group.members.length >= 2)
    .map((group) => {
      const exactCounts = new Map<string, number>()
      for (const member of group.members) {
        if (!member.exactSetId) continue
        exactCounts.set(member.exactSetId, (exactCounts.get(member.exactSetId) ?? 0) + 1)
      }
      const members: IntegrityDuplicateGroup['members'] = group.members.map((member) => {
        if (!member.exactSetId || (exactCounts.get(member.exactSetId) ?? 0) < 2) {
          const { exactSetId: _exactSetId, ...rest } = member
          return rest
        }
        return member
      })
      const retainedExactIds = new Set(members.map((member) => member.exactSetId).filter(Boolean))
      const allExact = retainedExactIds.size === 1 && members.every((member) => Boolean(member.exactSetId))
      return {
        ...group,
        evidence: allExact ? 'exact' : retainedExactIds.size > 0 ? 'mixed' : 'possible',
        members
      }
    })
}

async function handleDuplicateTrashRequest(request: IntegrityDuplicateTrashRequest): Promise<IntegrityDuplicateTrashResult> {
  const runId = typeof request?.runId === 'string' ? request.runId.trim() : ''
  const snapshot = latestDuplicateScanSnapshot
  if (!runId || !snapshot || snapshot.runId !== runId) {
    return staleDuplicateTrashResult(runId, 'This duplicate report is no longer current. Run Duplicate Scan again.')
  }
  if (activeIntegrityScanAbortController || activeLibraryScanAbortController) {
    return staleDuplicateTrashResult(runId, 'Wait for the active library operation to finish before moving files to Trash.')
  }
  if (!Array.isArray(request.actions) || request.actions.length === 0) {
    return staleDuplicateTrashResult(runId, 'No duplicate files were selected.')
  }

  const groupById = new Map(snapshot.groups.map((group) => [group.id, group]))
  const normalizedActions: Array<{ groupId: string; keepPath: string; trashPaths: string[] }> = []
  const seenGroups = new Set<string>()
  const selectedPaths = new Set<string>()
  const pathsToValidate = new Set<string>()

  for (const input of request.actions) {
    const groupId = typeof input?.groupId === 'string' ? input.groupId.trim() : ''
    const keepPath = typeof input?.keepPath === 'string' ? input.keepPath.trim() : ''
    const trashPaths = Array.isArray(input?.trashPaths)
      ? Array.from(new Set(input.trashPaths.map((path) => (typeof path === 'string' ? path.trim() : '')).filter(Boolean)))
      : []
    const group = groupById.get(groupId)
    if (!group || seenGroups.has(groupId)) {
      return staleDuplicateTrashResult(runId, 'The duplicate selection does not match this report.')
    }
    seenGroups.add(groupId)
    const memberPaths = new Set(group.members.map((member) => member.path))
    if (!keepPath || !memberPaths.has(keepPath) || trashPaths.length === 0) {
      return staleDuplicateTrashResult(runId, 'Choose one valid Keep file for every selected duplicate group.')
    }
    if (trashPaths.includes(keepPath) || trashPaths.length >= group.members.length) {
      return staleDuplicateTrashResult(runId, 'Astra will not move the Keep file or every member of a duplicate group to Trash.')
    }
    for (const trashPath of trashPaths) {
      if (!memberPaths.has(trashPath) || selectedPaths.has(trashPath)) {
        return staleDuplicateTrashResult(runId, 'The duplicate selection contains an invalid or repeated file.')
      }
      selectedPaths.add(trashPath)
      pathsToValidate.add(trashPath)
    }
    pathsToValidate.add(keepPath)
    normalizedActions.push({ groupId, keepPath, trashPaths })
  }

  const currentTracks = library.getTracksByPaths(Array.from(pathsToValidate))
  const currentByPath = new Map(currentTracks.map((track) => [track.path, track]))
  if (currentByPath.size !== pathsToValidate.size) {
    return staleDuplicateTrashResult(runId, 'One or more duplicate files are no longer indexed. Run Duplicate Scan again.')
  }

  for (const trackPath of pathsToValidate) {
    const current = currentByPath.get(trackPath)
    const original = snapshot.members.get(trackPath)
    if (!current || current.source_type !== 'local' || !original) {
      return staleDuplicateTrashResult(runId, 'Only unchanged local-library files can be moved to Trash from this report.')
    }
    if (current.title !== original.title || current.artist !== original.artist || current.duration !== original.duration) {
      return staleDuplicateTrashResult(runId, 'Track metadata changed after the scan. Run Duplicate Scan again before removing files.')
    }
    try {
      const currentStat = await stat(trackPath)
      if (!currentStat.isFile()
        || currentStat.size !== original.sizeBytes
        || Math.abs(currentStat.mtimeMs - original.modifiedAtMs) > 0.5) {
        return staleDuplicateTrashResult(runId, 'A duplicate file changed after the scan. Run Duplicate Scan again before removing files.')
      }
    } catch {
      return staleDuplicateTrashResult(runId, 'A duplicate file is no longer readable. Run Duplicate Scan again.')
    }
  }

  const outcomes: IntegrityDuplicateTrashResult['outcomes'] = []
  const replacements: Record<string, string> = {}
  let requiresRescan = false

  for (const action of normalizedActions) {
    const trashedPaths: string[] = []
    for (const trashPath of action.trashPaths) {
      try {
        await shell.trashItem(trashPath)
        trashedPaths.push(trashPath)
      } catch (error) {
        outcomes.push({
          path: trashPath,
          keepPath: action.keepPath,
          status: 'failed',
          error: getScanErrorMessage(error)
        })
      }
    }

    if (trashedPaths.length === 0) continue
    try {
      await library.mergeLocalDuplicateTracks(action.keepPath, trashedPaths)
      for (const trashPath of trashedPaths) {
        outcomes.push({ path: trashPath, keepPath: action.keepPath, status: 'trashed' })
        replacements[trashPath] = action.keepPath
        snapshot.members.delete(trashPath)
      }
    } catch (error) {
      requiresRescan = true
      for (const trashPath of trashedPaths) {
        outcomes.push({
          path: trashPath,
          keepPath: action.keepPath,
          status: 'trashed_merge_failed',
          error: getScanErrorMessage(error)
        })
      }
    }
  }

  if (requiresRescan) {
    latestDuplicateScanSnapshot = null
    return {
      runId,
      stale: false,
      error: 'Some files reached Trash, but Astra could not merge their library records. Rescan the library before continuing.',
      outcomes,
      replacements,
      remainingGroups: []
    }
  }

  const successfullyTrashed = new Set(
    outcomes.filter((outcome) => outcome.status === 'trashed').map((outcome) => outcome.path)
  )
  snapshot.groups = refreshDuplicateGroupEvidence(snapshot.groups.map((group) => ({
    ...group,
    members: group.members.filter((member) => !successfullyTrashed.has(member.path))
  })))
  return {
    runId,
    stale: false,
    outcomes,
    replacements,
    remainingGroups: snapshot.groups
  }
}

ipcMain.handle('library:trashIntegrityDuplicates', async (_event, request: IntegrityDuplicateTrashRequest) => {
  return handleDuplicateTrashRequest(request)
})

function buildTrackIntegrityScope(trackPaths: string[]): IntegrityScanScope {
  if (trackPaths.length === 1) {
    return { type: 'track', trackPath: trackPaths[0] }
  }
  return { type: 'tracks', trackPaths }
}

async function runTrackIntegrityCheck(trackPaths: string[]): Promise<IntegrityScanResult> {
  const normalizedTrackPaths = normalizeIntegrityTrackPaths(trackPaths)
  const scope = buildTrackIntegrityScope(normalizedTrackPaths)
  const startedAt = Date.now()
  const runId = `track-integrity:${startedAt}`
  const recorder = createIntegrityFindingRecorder(runId, false)
  let scanned = 0
  let skipped = 0

  if (normalizedTrackPaths.length === 0) {
    recorder.record({
      severity: 'error',
      code: 'no_tracks_selected',
      path: '',
      message: 'No tracks were selected for integrity checking.'
    })
    return buildIntegrityResult(runId, 'quick', scope, recorder.findings, [], scanned, skipped, false, startedAt)
  }

  const targetByPath = new Map(
    library.getIntegrityScanTrackTargets(scope).map((target) => [target.path, target])
  )
  const orderedTargets: IntegrityScanTrackTarget[] = []
  for (const trackPath of normalizedTrackPaths) {
    const target = targetByPath.get(trackPath)
    if (target) {
      orderedTargets.push(target)
      continue
    }
    skipped += 1
    recorder.record({
      severity: 'error',
      code: 'track_not_found',
      path: trackPath,
      message: 'Track is not a local indexed library file.'
    })
  }

  const mode: IntegrityScanMode = orderedTargets.some(isFlacTarget) ? 'deep' : 'quick'
  const ffmpegPath = mode === 'deep' ? await resolveBinary('ffmpeg') : null

  for (const target of orderedTargets) {
    if (isFlacTarget(target)) {
      const findings = await scanIntegrityTarget(target, 'deep', ffmpegPath)
      findings.forEach(recorder.record)
      scanned += 1
      continue
    }

    const findings = await scanIntegrityTarget(target, 'quick', null)
    findings.forEach(recorder.record)
    scanned += 1
    skipped += 1
    recorder.record({
      severity: 'info',
      code: 'deep_scan_flac_only',
      path: target.path,
      title: target.title,
      message: 'Deep integrity traversal is FLAC-only in this version.',
      detail: `${target.format.toUpperCase()} was checked with quick file and metadata validation.`,
      confidence: 'high'
    })
  }

  return buildIntegrityResult(runId, mode, scope, recorder.findings, [], scanned, skipped, false, startedAt)
}

ipcMain.handle('library:checkTrackIntegrity', async (_event, trackPath: string) => {
  return runTrackIntegrityCheck([trackPath])
})

ipcMain.handle('library:checkTracksIntegrity', async (_event, trackPaths: string[]) => {
  return runTrackIntegrityCheck(trackPaths)
})

ipcMain.handle('library:backfillReplayGainMetadata', async () => {
  const issueCollector = createLibraryScanIssueCollector()
  logMemoryDiagnosticsMainEvent('library_backfill_started', {
    kind: 'replaygain_manual'
  })
  try {
    const result = await runLibraryScanOperation(async (signal) => {
      sendLibraryScanStage('backfill', 'Processing ReplayGain metadata...')
      return library.backfillMissingReplayGainMetadata(createLibraryScanProgressReporter(), {
        signal,
        persist: false,
        onIssue: (issue) => issueCollector.record(issue)
      })
    })

    if (result.scanned > 0) {
      console.log(
        `ReplayGain metadata backfill (manual): scanned=${result.scanned}, updated=${result.updated}, errors=${result.errors}`
      )
    }
    if (result.updated > 0) {
      mainWindow?.webContents.send('library:audioMetadataBackfillComplete', result)
    }

    try {
      await library.setAppMeta(REPLAYGAIN_BACKFILL_MIGRATION_KEY, '1')
    } catch (error) {
      console.warn('Failed to persist ReplayGain metadata backfill migration flag:', error)
    }

    return {
      ...result,
      canceled: false,
      scanIssueLog: issueCollector.build()
    }
  } catch (error) {
    if (library.isLibraryScanCancelledError(error)) {
      logMemoryDiagnosticsMainEvent('library_backfill_canceled', {
        kind: 'replaygain_manual'
      })
      return {
        scanned: 0,
        updated: 0,
        errors: 0,
        canceled: true,
        scanIssueLog: issueCollector.build()
      }
    }
    throw error
  } finally {
    logMemoryDiagnosticsMainEvent('library_backfill_finished', {
      kind: 'replaygain_manual'
    })
  }
})

// Add library folder and scan
ipcMain.handle('library:addFolder', async (_event, folderPath: string) => {
  const operationKind: LibraryDiagnosticsOperationKind = 'add_folder'
  const diagnosticRunId = createLibraryDiagnosticsRunId()
  const diagnosticResultRunId = isLibraryDiagnosticsEnabled() ? diagnosticRunId : undefined
  const diagnosticStartedAt = mainDiagnosticNow()
  let diagnosticOutcome: 'succeeded' | 'canceled' | 'failed' = 'failed'
  let transactionDiagnostics: LibraryWriteTransactionDiagnostics | null = null
  if (diagnosticResultRunId) {
    await logLibraryDiagnosticsOperationStart(operationKind, diagnosticRunId, folderPath)
  }
  let folder: Awaited<ReturnType<typeof library.addLibraryFolder>>
  try {
    folder = await library.addLibraryFolder(folderPath)
  } catch (error) {
    await finishLibraryDiagnosticsOperation(operationKind, diagnosticRunId, diagnosticStartedAt, 'failed', null, {
      errorCode: getScanErrorCode(error) ?? null
    })
    throw error
  }
  if (!folder) {
    await finishLibraryDiagnosticsOperation(operationKind, diagnosticRunId, diagnosticStartedAt, 'failed', null, {
      failureReason: 'folder_already_mapped'
    })
    return { success: false, error: 'Folder already in library', diagnosticRunId: diagnosticResultRunId }
  }

  const folderLabel = basename(folderPath) || folderPath
  const issueCollector = createLibraryScanIssueCollector()
  logMemoryDiagnosticsMainEvent('library_scan_started', {
    kind: 'add_folder',
    folderPath,
    folderLabel
  })
  const syncSessionKey = latestLibrarySyncCoordinator.beginOperation()
  let syncSessionSucceeded = false

  try {
    const result = await runLibraryScanOperation(async (signal) => {
      const onIssue = (issue: library.LibraryScanIssue) => {
        issueCollector.record(issue, folderPath)
      }

      let scanResult: Pick<library.LibraryFolderScanResult, 'added' | 'updated' | 'errors' | 'skippedDirs'> = {
        added: 0,
        updated: 0,
        errors: 0,
        skippedDirs: [],
      }
      sendLibraryScanStage('scanning', `Scanning files in ${folderLabel}...`)
      try {
        const completedScan = await library.scanFolder(
          folderPath,
          createLibraryScanProgressReporter(),
          { signal, persist: false, onIssue, syncSessionKey, diagnostics: Boolean(diagnosticResultRunId) }
        )
        scanResult = completedScan
        logFolderScanDiagnostics(operationKind, diagnosticRunId, 0, 1, completedScan)
      } catch (error) {
        if (library.isLibraryScanCancelledError(error)) {
          throw error
        }
        issueCollector.recordError('scan', folderPath, error, folderPath)
        scanResult.errors += 1
        console.error(`Folder scan failed for ${folderPath}:`, error)
      }

      sendLibraryScanStage('cleanup', 'Updating artist images...')
      const artistImageDiagnostics = await library.refreshDetectedArtistImages()
      void logLibraryDiagnosticsEvent('artist_image_refresh_finished', {
        operationKind,
        ...artistImageDiagnostics
      }, diagnosticRunId)

      return { ...scanResult, scanIssueLog: issueCollector.build() }
    }, (diagnostics) => { transactionDiagnostics = diagnostics })

    syncSessionSucceeded = true
    diagnosticOutcome = 'succeeded'
    return { success: true, canceled: false, folder, ...result, diagnosticRunId: diagnosticResultRunId }
  } catch (error) {
    if (library.isLibraryScanCancelledError(error)) {
      logMemoryDiagnosticsMainEvent('library_scan_canceled', {
        kind: 'add_folder',
        folderPath
      })
      diagnosticOutcome = 'canceled'
      return {
        success: false,
        canceled: true,
        folder,
        scanIssueLog: issueCollector.build(),
        diagnosticRunId: diagnosticResultRunId
      }
    }
    throw error
  } finally {
    await finalizeLatestLibrarySyncSession(syncSessionKey, syncSessionSucceeded, 'add folder scan')
    logMemoryDiagnosticsMainEvent('library_scan_finished', {
      kind: 'add_folder',
      folderPath
    })
    await finishLibraryDiagnosticsOperation(
      operationKind,
      diagnosticRunId,
      diagnosticStartedAt,
      diagnosticOutcome,
      transactionDiagnostics
    )
  }
})

// Remove library folder
ipcMain.handle('library:removeFolder', async (_event, folderPath: string) => {
  const operationKind: LibraryDiagnosticsOperationKind = 'remove_folder'
  const diagnosticRunId = createLibraryDiagnosticsRunId()
  const diagnosticResultRunId = isLibraryDiagnosticsEnabled() ? diagnosticRunId : undefined
  const diagnosticStartedAt = mainDiagnosticNow()
  if (diagnosticResultRunId) {
    await logLibraryDiagnosticsOperationStart(operationKind, diagnosticRunId, folderPath)
  }
  try {
    const removalDiagnostics = await library.removeLibraryFolder(
      folderPath,
      diagnosticResultRunId
        ? { onCheckpoint: (checkpoint) => logLibraryFolderCheckpoint(checkpoint, diagnosticRunId) }
        : {}
    )
    await logLibraryDiagnosticsEvent('folder_removal_finished', {
      operationKind,
      ...removalDiagnostics
    }, diagnosticRunId)
    await finishLibraryDiagnosticsOperation(
      operationKind,
      diagnosticRunId,
      diagnosticStartedAt,
      'succeeded',
      null,
      { rowsMatched: removalDiagnostics.rowsMatched }
    )
    return { success: true, diagnosticRunId: diagnosticResultRunId }
  } catch (error) {
    await finishLibraryDiagnosticsOperation(operationKind, diagnosticRunId, diagnosticStartedAt, 'failed', null, {
      errorCode: getScanErrorCode(error) ?? null
    })
    throw error
  }
})

ipcMain.handle('library:setFolderHidden', async (_event, folderPath: string, hidden: boolean) => {
  const updated = await library.setLibraryFolderHidden(folderPath, hidden)
  if (!updated) {
    return { success: false, error: 'Invalid folder path.' }
  }
  return { success: true }
})

ipcMain.handle(
  'library:setFolderSubfolderExcluded',
  async (_event, folderPath: string, relativePath: string, excluded: boolean) => {
    const updated = await library.setFolderSubfolderExcluded(folderPath, relativePath, excluded)
    if (!updated) {
      return { success: false, error: 'Invalid folder or subfolder path.' }
    }

    const summary = await library.getFolderSubfolderSummary(folderPath)

    return { success: true, summary }
  }
)

ipcMain.handle(
  'library:rescanFolder',
  async (_event, folderPath: string) => {
    const operationKind: LibraryDiagnosticsOperationKind = 'rescan_folder'
    const diagnosticRunId = createLibraryDiagnosticsRunId()
    const diagnosticResultRunId = isLibraryDiagnosticsEnabled() ? diagnosticRunId : undefined
    const diagnosticStartedAt = mainDiagnosticNow()
    let diagnosticOutcome: 'succeeded' | 'canceled' | 'failed' = 'failed'
    let transactionDiagnostics: LibraryWriteTransactionDiagnostics | null = null
    if (diagnosticResultRunId) {
      await logLibraryDiagnosticsOperationStart(operationKind, diagnosticRunId, folderPath)
    }
    const folderLabel = basename(folderPath) || folderPath
    const issueCollector = createLibraryScanIssueCollector()
    logMemoryDiagnosticsMainEvent('library_scan_started', {
      kind: 'rescan_folder',
      folderPath,
      folderLabel
    })
    const syncSessionKey = latestLibrarySyncCoordinator.beginOperation()
    let syncSessionSucceeded = false
    try {
      const result = await runLibraryScanOperation(async (signal) => {
        const onIssue = (issue: library.LibraryScanIssue) => {
          issueCollector.record(issue, folderPath)
        }

        let scanResult: Pick<library.LibraryFolderScanResult, 'added' | 'updated' | 'errors' | 'skippedDirs'> = {
          added: 0,
          updated: 0,
          errors: 0,
          skippedDirs: [],
        }
        sendLibraryScanStage('scanning', `Scanning files in ${folderLabel}...`)
        try {
          const completedScan = await library.scanFolder(
            folderPath,
            createLibraryScanProgressReporter(),
            { signal, persist: false, onIssue, syncSessionKey, diagnostics: Boolean(diagnosticResultRunId) }
          )
          scanResult = completedScan
          logFolderScanDiagnostics(operationKind, diagnosticRunId, 0, 1, completedScan)
        } catch (error) {
          if (library.isLibraryScanCancelledError(error)) {
            throw error
          }
          issueCollector.recordError('scan', folderPath, error, folderPath)
          scanResult.errors += 1
          console.error(`Folder scan failed for ${folderPath}:`, error)
        }

        sendLibraryScanStage('cleanup', `Finalizing ${folderLabel}...`)
        let removed = 0
        try {
          removed = await library.cleanupMissingTracks({
            signal,
            persist: false,
            onIssue,
            onCleanupDiagnostics: (diagnostics) => {
              void logLibraryDiagnosticsEvent('missing_track_cleanup_finished', {
                operationKind,
                ...diagnostics
              }, diagnosticRunId)
            }
          })
        } catch (error) {
          if (library.isLibraryScanCancelledError(error)) {
            throw error
          }
          issueCollector.recordError('cleanup', folderPath, error, folderPath)
          console.error(`Folder cleanup failed for ${folderPath}:`, error)
        }

        let summary: library.FolderSubfolderSummary | undefined
        try {
          summary = await library.getFolderSubfolderSummary(folderPath)
        } catch (error) {
          issueCollector.recordError('cleanup', folderPath, error, folderPath)
          console.error(`Failed to refresh folder summary for ${folderPath}:`, error)
        }

        sendLibraryScanStage('cleanup', 'Updating artist images...')
        const artistImageDiagnostics = await library.refreshDetectedArtistImages()
        void logLibraryDiagnosticsEvent('artist_image_refresh_finished', {
          operationKind,
          ...artistImageDiagnostics
        }, diagnosticRunId)

        return { ...scanResult, removed, summary, scanIssueLog: issueCollector.build() }
      }, (diagnostics) => { transactionDiagnostics = diagnostics })

      syncSessionSucceeded = true
      diagnosticOutcome = 'succeeded'
      return { success: true, canceled: false, ...result, diagnosticRunId: diagnosticResultRunId }
    } catch (error) {
      if (library.isLibraryScanCancelledError(error)) {
        logMemoryDiagnosticsMainEvent('library_scan_canceled', {
          kind: 'rescan_folder',
          folderPath
        })
        diagnosticOutcome = 'canceled'
        return {
          success: false,
          canceled: true,
          scanIssueLog: issueCollector.build(),
          diagnosticRunId: diagnosticResultRunId
        }
      }
      throw error
    } finally {
      await finalizeLatestLibrarySyncSession(syncSessionKey, syncSessionSucceeded, 'rescan folder')
      logMemoryDiagnosticsMainEvent('library_scan_finished', {
        kind: 'rescan_folder',
        folderPath
      })
      await finishLibraryDiagnosticsOperation(
        operationKind,
        diagnosticRunId,
        diagnosticStartedAt,
        diagnosticOutcome,
        transactionDiagnostics
      )
    }
  }
)

ipcMain.handle('library:resetMappedFolders', async () => {
  const result = await library.resetMappedFoldersData()
  await clearArtworkThumbnailCacheDirectory()
  artworkThumbnailRequestCache.clear()
  return { success: true, ...result }
})

ipcMain.handle('library:factoryReset', async () => {
  await library.factoryResetLibraryData()
  await clearArtworkThumbnailCacheDirectory()
  artworkThumbnailRequestCache.clear()
  return { success: true }
})

// Rescan all folders
ipcMain.handle('library:rescan', async () => {
  const operationKind: LibraryDiagnosticsOperationKind = 'rescan_all'
  const diagnosticRunId = createLibraryDiagnosticsRunId()
  const diagnosticResultRunId = isLibraryDiagnosticsEnabled() ? diagnosticRunId : undefined
  const diagnosticStartedAt = mainDiagnosticNow()
  let diagnosticOutcome: 'succeeded' | 'canceled' | 'failed' = 'failed'
  let transactionDiagnostics: LibraryWriteTransactionDiagnostics | null = null
  if (diagnosticResultRunId) {
    await logLibraryDiagnosticsOperationStart(operationKind, diagnosticRunId)
  }
  const issueCollector = createLibraryScanIssueCollector()
  logMemoryDiagnosticsMainEvent('library_scan_started', {
    kind: 'rescan_all',
    folderCount: library.getLibraryFolders().length
  })
  const syncSessionKey = latestLibrarySyncCoordinator.beginOperation()
  let syncSessionSucceeded = false
  try {
    const result = await runLibraryScanOperation(async (signal) => {
      const folders = library.getLibraryFolders()
      let totalAdded = 0
      let totalUpdated = 0
      let totalErrors = 0
      const folderWarnings: Record<string, string[]> = {}
      const totalFolders = folders.length

      for (let folderIndex = 0; folderIndex < folders.length; folderIndex++) {
        const folder = folders[folderIndex]
        const folderLabel = basename(folder.path) || folder.path
        const onFolderIssue = (issue: library.LibraryScanIssue) => {
          issueCollector.record(issue, folder.path)
        }
        sendLibraryScanStage('scanning', `Scanning ${folderLabel} (${folderIndex + 1}/${totalFolders})...`)

        try {
          const scanResult = await library.scanFolder(folder.path, createLibraryScanProgressReporter(), {
            signal,
            persist: false,
            onIssue: onFolderIssue,
            syncSessionKey,
            diagnostics: Boolean(diagnosticResultRunId)
          })
          totalAdded += scanResult.added
          totalUpdated += scanResult.updated
          totalErrors += scanResult.errors
          logFolderScanDiagnostics(operationKind, diagnosticRunId, folderIndex, totalFolders, scanResult)
          if (scanResult.skippedDirs.length > 0) {
            folderWarnings[folder.path] = scanResult.skippedDirs
          }
        } catch (error) {
          if (library.isLibraryScanCancelledError(error)) {
            throw error
          }
          issueCollector.recordError('scan', folder.path, error, folder.path)
          totalErrors += 1
          console.error(`Failed to scan folder ${folder.path}:`, error)
          continue
        }

      }

      // Clean up tracks that no longer exist on disk
      sendLibraryScanStage('cleanup', 'Finalizing library...')
      let removed = 0
      try {
        removed = await library.cleanupMissingTracks({
          signal,
          persist: false,
          onIssue: (issue) => issueCollector.record(issue),
          onCleanupDiagnostics: (diagnostics) => {
            void logLibraryDiagnosticsEvent('missing_track_cleanup_finished', {
              operationKind,
              ...diagnostics
            }, diagnosticRunId)
          }
        })
      } catch (error) {
        if (library.isLibraryScanCancelledError(error)) {
          throw error
        }
        issueCollector.recordError('cleanup', '(library)', error)
        totalErrors += 1
        console.error('Failed to finalize library cleanup:', error)
      }

      sendLibraryScanStage('cleanup', 'Updating artist images...')
      const artistImageDiagnostics = await library.refreshDetectedArtistImages()
      void logLibraryDiagnosticsEvent('artist_image_refresh_finished', {
        operationKind,
        ...artistImageDiagnostics
      }, diagnosticRunId)

      return {
        added: totalAdded,
        updated: totalUpdated,
        errors: totalErrors,
        removed,
        folderWarnings,
        scanIssueLog: issueCollector.build()
      }
    }, (diagnostics) => { transactionDiagnostics = diagnostics })

    syncSessionSucceeded = true
    diagnosticOutcome = 'succeeded'
    return { ...result, canceled: false, diagnosticRunId: diagnosticResultRunId }
  } catch (error) {
    if (library.isLibraryScanCancelledError(error)) {
      logMemoryDiagnosticsMainEvent('library_scan_canceled', {
        kind: 'rescan_all'
      })
      diagnosticOutcome = 'canceled'
      return {
        added: 0,
        updated: 0,
        errors: 0,
        removed: 0,
        folderWarnings: {},
        scanIssueLog: issueCollector.build(),
        canceled: true,
        diagnosticRunId: diagnosticResultRunId
      }
    }
    throw error
  } finally {
    await finalizeLatestLibrarySyncSession(syncSessionKey, syncSessionSucceeded, 'full rescan')
    logMemoryDiagnosticsMainEvent('library_scan_finished', {
      kind: 'rescan_all'
    })
    await finishLibraryDiagnosticsOperation(
      operationKind,
      diagnosticRunId,
      diagnosticStartedAt,
      diagnosticOutcome,
      transactionDiagnostics
    )
  }
})

ipcMain.handle('library:forceRescanAll', async () => {
  const operationKind: LibraryDiagnosticsOperationKind = 'force_rescan_all'
  const diagnosticRunId = createLibraryDiagnosticsRunId()
  const diagnosticResultRunId = isLibraryDiagnosticsEnabled() ? diagnosticRunId : undefined
  const diagnosticStartedAt = mainDiagnosticNow()
  let diagnosticOutcome: 'succeeded' | 'canceled' | 'failed' = 'failed'
  let transactionDiagnostics: LibraryWriteTransactionDiagnostics | null = null
  if (diagnosticResultRunId) {
    await logLibraryDiagnosticsOperationStart(operationKind, diagnosticRunId)
  }
  const issueCollector = createLibraryScanIssueCollector()
  logMemoryDiagnosticsMainEvent('library_scan_started', {
    kind: 'force_rescan_all',
    folderCount: library.getLibraryFolders().length
  })
  const syncSessionKey = latestLibrarySyncCoordinator.beginOperation()
  let syncSessionSucceeded = false
  try {
    const result = await runLibraryScanOperation(async (signal) => {
      const folders = library.getLibraryFolders()
      let totalAdded = 0
      let totalUpdated = 0
      let totalErrors = 0
      const folderWarnings: Record<string, string[]> = {}
      const totalFolders = folders.length

      for (let folderIndex = 0; folderIndex < folders.length; folderIndex++) {
        const folder = folders[folderIndex]
        const folderLabel = basename(folder.path) || folder.path
        const onFolderIssue = (issue: library.LibraryScanIssue) => {
          issueCollector.record(issue, folder.path)
        }
        sendLibraryScanStage('scanning', `Rewriting metadata in ${folderLabel} (${folderIndex + 1}/${totalFolders})...`)

        try {
          const scanResult = await library.scanFolder(folder.path, createLibraryScanProgressReporter(), {
            signal,
            persist: false,
            onIssue: onFolderIssue,
            syncSessionKey,
            mode: 'force',
            diagnostics: Boolean(diagnosticResultRunId)
          })
          totalAdded += scanResult.added
          totalUpdated += scanResult.updated
          totalErrors += scanResult.errors
          logFolderScanDiagnostics(operationKind, diagnosticRunId, folderIndex, totalFolders, scanResult)
          if (scanResult.skippedDirs.length > 0) {
            folderWarnings[folder.path] = scanResult.skippedDirs
          }
        } catch (error) {
          if (library.isLibraryScanCancelledError(error)) {
            throw error
          }
          issueCollector.recordError('scan', folder.path, error, folder.path)
          totalErrors += 1
          console.error(`Failed to force rescan folder ${folder.path}:`, error)
          continue
        }
      }

      sendLibraryScanStage('cleanup', 'Finalizing library...')
      let removed = 0
      try {
        removed = await library.cleanupMissingTracks({
          signal,
          persist: false,
          onIssue: (issue) => issueCollector.record(issue),
          onCleanupDiagnostics: (diagnostics) => {
            void logLibraryDiagnosticsEvent('missing_track_cleanup_finished', {
              operationKind,
              ...diagnostics
            }, diagnosticRunId)
          }
        })
      } catch (error) {
        if (library.isLibraryScanCancelledError(error)) {
          throw error
        }
        issueCollector.recordError('cleanup', '(library)', error)
        totalErrors += 1
        console.error('Failed to finalize force rescan cleanup:', error)
      }

      sendLibraryScanStage('cleanup', 'Updating artist images...')
      const artistImageDiagnostics = await library.refreshDetectedArtistImages()
      void logLibraryDiagnosticsEvent('artist_image_refresh_finished', {
        operationKind,
        ...artistImageDiagnostics
      }, diagnosticRunId)

      return {
        added: totalAdded,
        updated: totalUpdated,
        errors: totalErrors,
        removed,
        folderWarnings,
        scanIssueLog: issueCollector.build()
      }
    }, (diagnostics) => { transactionDiagnostics = diagnostics })

    syncSessionSucceeded = true
    diagnosticOutcome = 'succeeded'
    return { ...result, canceled: false, diagnosticRunId: diagnosticResultRunId }
  } catch (error) {
    if (library.isLibraryScanCancelledError(error)) {
      logMemoryDiagnosticsMainEvent('library_scan_canceled', {
        kind: 'force_rescan_all'
      })
      diagnosticOutcome = 'canceled'
      return {
        added: 0,
        updated: 0,
        errors: 0,
        removed: 0,
        folderWarnings: {},
        scanIssueLog: issueCollector.build(),
        canceled: true,
        diagnosticRunId: diagnosticResultRunId
      }
    }
    throw error
  } finally {
    await finalizeLatestLibrarySyncSession(syncSessionKey, syncSessionSucceeded, 'force rescan all')
    logMemoryDiagnosticsMainEvent('library_scan_finished', {
      kind: 'force_rescan_all'
    })
    await finishLibraryDiagnosticsOperation(
      operationKind,
      diagnosticRunId,
      diagnosticStartedAt,
      diagnosticOutcome,
      transactionDiagnostics
    )
  }
})

// Get track count
ipcMain.handle('library:getTrackCount', () => {
  return library.getTrackCount()
})

ipcMain.handle('library:getTotalTrackDuration', () => {
  return library.getTotalTrackDuration()
})

// Get artwork path
ipcMain.handle('library:getArtworkPath', (_event, hash: string) => {
  return library.getArtworkPath(hash)
})

// Get artwork as data URL
ipcMain.handle('library:getArtworkDataUrl', async (_event, hash: string) => {
  return getArtworkDataUrlByHash(hash)
})

// Get tracklist-sized artwork thumbnail as data URL
ipcMain.handle('library:getArtworkThumbnailDataUrl', async (_event, hash: string) => {
  return getArtworkThumbnailDataUrlByHash(hash, {
    maxEdgePx: TRACKLIST_THUMB_MAX_EDGE_PX,
    jpegQuality: TRACKLIST_THUMB_JPEG_QUALITY
  })
})

// Get card-sized artwork thumbnail as data URL
ipcMain.handle('library:getArtworkCardDataUrl', async (_event, hash: string) => {
  return getArtworkThumbnailDataUrlByHash(hash, {
    maxEdgePx: CARD_ARTWORK_MAX_EDGE_PX,
    jpegQuality: CARD_ARTWORK_JPEG_QUALITY
  })
})

// ============================================
// Favorites IPC handlers
// ============================================

ipcMain.handle('library:getFavorites', () => {
  return library.getFavorites()
})

ipcMain.handle('library:getFavoritePaths', () => {
  return library.getFavoritePaths()
})

ipcMain.handle('library:addFavorite', async (_event, trackPath: string) => {
  await library.addFavorite(trackPath)
})

ipcMain.handle('library:removeFavorite', async (_event, trackPath: string) => {
  await library.removeFavorite(trackPath)
})

// ============================================
// Track Ratings IPC handlers
// ============================================

ipcMain.handle('library:getTrackRatings', () => {
  return library.getTrackRatingEntries()
})

ipcMain.handle('library:setTrackRating', async (_event, trackPaths: string[], rating: number | null) => {
  await library.setTrackRatingForPaths(trackPaths, rating)
})

ipcMain.handle('library:resetTrackRatings', async () => {
  const cleared = await library.resetAllTrackRatings()
  return { success: true, cleared }
})

// ============================================
// Recently Played IPC handlers
// ============================================

ipcMain.handle('library:getRecentlyPlayed', (_event, limit?: number) => {
  return library.getRecentlyPlayed(limit)
})

ipcMain.handle('library:markTrackLatestSyncSeen', async (_event, trackPath: string) => {
  await library.markTrackLatestSyncSeen(trackPath)
})

ipcMain.handle('library:addRecentlyPlayed', async (_event, trackPath: string) => {
  await library.addRecentlyPlayed(trackPath)
})

ipcMain.handle('library:getListeningHistoryStatus', () => {
  return library.getListeningHistoryStatus()
})

ipcMain.handle('library:checkpointListeningSession', async (_event, checkpoint: ListeningSessionCheckpoint) => {
  return library.checkpointListeningSession(checkpoint)
})

ipcMain.handle('library:getListeningStatsDashboard', (_event, query: ListeningStatsQuery) => {
  return library.getListeningStatsDashboard(query)
})

ipcMain.handle('library:clearDetailedListeningHistory', async () => {
  return library.clearDetailedListeningHistory()
})

ipcMain.handle('library:getListeningStatsTransferAvailability', () => {
  return library.getListeningStatsTransferAvailability()
})

ipcMain.handle('library:exportListeningStatsTransfer', (_event, request?: ListeningStatsExportRequest) => {
  return library.exportListeningStatsTransfer(request)
})

ipcMain.handle('library:applyListeningStatsTransfer', async (_event, request: ListeningStatsApplyRequest) => {
  return library.applyListeningStatsTransfer(request)
})

// External listening imports. Parsing happens here rather than in the renderer so the
// format contract has exactly one implementation, and so a hostile file never reaches the
// database without going through it.
ipcMain.handle('library:readListeningImportFile', async (_event, filePath: unknown) => {
  if (typeof filePath !== 'string' || filePath.trim().length === 0) {
    throw new Error('Invalid file path.')
  }
  if (extname(filePath).toLowerCase() !== '.json') {
    throw new Error('Listening import files must be .json.')
  }
  const content = await readFile(filePath, 'utf-8')
  const parsed = parseListeningImportFile(content)
  if (!parsed.ok) return { ok: false as const, error: parsed.error }
  return {
    ok: true as const,
    warnings: parsed.warnings,
    source: parsed.file.source,
    generator: parsed.file.generator,
    trackCount: parsed.file.tracks.length,
    playCount: parsed.file.plays.length,
    eventCount: parsed.file.events.length,
  }
})

ipcMain.handle('library:applyListeningImportFile', async (_event, filePath: unknown) => {
  if (typeof filePath !== 'string' || filePath.trim().length === 0) {
    throw new Error('Invalid file path.')
  }
  if (extname(filePath).toLowerCase() !== '.json') {
    throw new Error('Listening import files must be .json.')
  }
  const parsed = parseListeningImportFile(await readFile(filePath, 'utf-8'))
  if (!parsed.ok) throw new Error(parsed.error)
  return library.applyExternalListeningImport(parsed.file)
})

ipcMain.handle('library:getImportedListeningSources', () => {
  return library.getImportedListeningSources()
})

ipcMain.handle('library:removeImportedListeningSource', async (_event, source: unknown) => {
  if (typeof source !== 'string') throw new Error('Invalid source.')
  return library.removeImportedListeningSource(source)
})

ipcMain.handle('stats-share:copy-png', (_event, input: unknown) => {
  const bytes = validateStatsSharePng(input)
  const image = nativeImage.createFromBuffer(Buffer.from(bytes))
  if (image.isEmpty()) throw new Error('Share-card PNG could not be decoded.')
  clipboard.writeImage(image)
  return true
})

ipcMain.handle('stats-share:save-png', async (_event, input: unknown, suggestedFileName: unknown) => {
  if (!mainWindow) return null
  const bytes = validateStatsSharePng(input)
  const result = await dialog.showSaveDialog(mainWindow, {
    title: 'Save Listening Stats',
    defaultPath: normalizeStatsShareFileName(suggestedFileName),
    filters: [{ name: 'PNG Image', extensions: ['png'] }]
  })
  if (result.canceled || !result.filePath) return null
  await writeFile(result.filePath, Buffer.from(bytes))
  return result.filePath
})

ipcMain.handle('signal-share:copy-png', (_event, input: unknown) => {
  const bytes = validateSignalSharePng(input)
  const image = nativeImage.createFromBuffer(Buffer.from(bytes))
  if (image.isEmpty()) throw new Error('Signal PNG could not be decoded.')
  clipboard.writeImage(image)
  return true
})

ipcMain.handle('signal-share:save-png', async (_event, input: unknown, suggestedFileName: unknown) => {
  if (!mainWindow) return null
  const bytes = validateSignalSharePng(input)
  const result = await dialog.showSaveDialog(mainWindow, {
    title: 'Save Astra Signal',
    defaultPath: normalizeSignalShareFileName(suggestedFileName),
    filters: [{ name: 'PNG Image', extensions: ['png'] }]
  })
  if (result.canceled || !result.filePath) return null
  await writeFile(result.filePath, Buffer.from(bytes))
  return result.filePath
})

// ============================================
// Playlist IPC handlers
// ============================================

ipcMain.handle('library:getPlaylists', () => {
  return library.getPlaylists()
})

ipcMain.handle('library:createPlaylist', async (_event, name: string) => {
  const playlist = await library.createPlaylist(name)
  return playlist
})

ipcMain.handle('library:createDynamicPlaylist', async (_event, name: string, rules: DynamicPlaylistRules) => {
  const playlist = await library.createDynamicPlaylist(name, rules)
  return playlist
})

ipcMain.handle('library:getDynamicPlaylistRules', (_event, playlistId: number) => {
  return library.getDynamicPlaylistRules(playlistId)
})

ipcMain.handle('library:updateDynamicPlaylistRules', async (_event, playlistId: number, rules: DynamicPlaylistRules) => {
  await library.updateDynamicPlaylistRules(playlistId, rules)
})

ipcMain.handle('library:previewDynamicPlaylist', (_event, rules: DynamicPlaylistRules) => {
  return library.previewDynamicPlaylist(rules)
})

ipcMain.handle('library:renamePlaylist', async (_event, id: number, name: string) => {
  await library.renamePlaylist(id, name)
})

ipcMain.handle('library:deletePlaylist', async (_event, id: number) => {
  await library.deletePlaylist(id)
})

ipcMain.handle('library:getPlaylistTracks', (_event, playlistId: number) => {
  return library.getPlaylistTracks(playlistId)
})

ipcMain.handle('library:getPlaylistTrackEntries', (_event, playlistId: number) => {
  return library.getPlaylistTrackEntries(playlistId)
})

ipcMain.handle('library:addToPlaylist', async (_event, playlistId: number, trackPaths: string[]) => {
  await library.addToPlaylist(playlistId, trackPaths)
})

ipcMain.handle('library:insertTracksIntoPlaylist', async (
  _event,
  playlistId: number,
  trackPaths: string[],
  position: library.PlaylistInsertPosition
) => {
  const result = await library.insertTracksIntoPlaylist(playlistId, trackPaths, position)
  if (result.insertedEntryIds.length > 0) {
  }
  return result
})

ipcMain.handle('library:movePlaylistEntries', async (
  _event,
  playlistId: number,
  entryIds: number[],
  position: number
) => {
  const result = await library.movePlaylistEntries(playlistId, entryIds, position)
  if (result.changed) {
  }
  return result
})

ipcMain.handle('library:removeFromPlaylist', async (_event, playlistId: number, trackPath: string) => {
  await library.removeFromPlaylist(playlistId, trackPath)
})

ipcMain.handle('library:removePlaylistEntry', async (_event, playlistId: number, entryId: number) => {
  await library.removePlaylistEntry(playlistId, entryId)
})

ipcMain.handle('library:reassociatePlaylistEntry', async (
  _event,
  playlistId: number,
  entryId: number,
  targetTrackPath: string
) => {
  await library.reassociatePlaylistEntry(playlistId, entryId, targetTrackPath)
})

ipcMain.handle('library:reorderPlaylistEntries', async (_event, playlistId: number, orderedEntryIds: number[]) => {
  await library.reorderPlaylistEntries(playlistId, orderedEntryIds)
})

ipcMain.handle('library:markPlaylistPlayed', async (_event, playlistId: number) => {
  await library.markPlaylistPlayed(playlistId)
})

ipcMain.handle('library:setPlaylistCustomCoverFromFile', async (_event, playlistId: number, imagePath: string) => {
  await library.setPlaylistCustomCoverFromFile(playlistId, imagePath)
})

ipcMain.handle('library:clearPlaylistCustomCover', async (_event, playlistId: number) => {
  await library.clearPlaylistCustomCover(playlistId)
})

ipcMain.handle('library:getPlaylistsContainingTrack', (_event, trackPath: string) => {
  return library.getPlaylistsContainingTrack(trackPath)
})

ipcMain.handle('library:getPlaylistsContainingTracks', (_event, trackPaths: string[]) => {
  return library.getPlaylistsContainingTracks(trackPaths)
})

ipcMain.handle('library:importPlaylistFromFile', async (_event, filePath: string) => {
  return library.importPlaylistFromFile(filePath)
})

ipcMain.handle('library:exportPlaylistToM3u', async (_event, playlistId: number, filePath: string) => {
  return library.exportPlaylistToM3u(playlistId, filePath)
})

// ============================================
// Helper functions
// ============================================

interface LoadedAudioMetadata {
  title: string
  artist: string
  artistNames?: string[]
  album: string
  albumArtist?: string
  albumArtistNames?: string[]
  duration?: number
  format: string
  artworkHash?: string
  artwork?: string
  channels?: number
  codec?: string
  codecProfile?: string
  isAtmosJoc?: boolean
  isIamf?: boolean
  replayGainTrackDb?: number
  replayGainAlbumDb?: number
}

interface LoadAudioFileOptions {
  metadataMode?: 'full' | 'none'
}

interface FfprobeAudioMetadata {
  channels?: number
  codec?: string
  codecProfile?: string
  isAtmosJoc?: boolean
  hints: string[]
}

const binaryPathCache: Record<'ffmpeg' | 'ffprobe', string | null | undefined> = {
  ffmpeg: undefined,
  ffprobe: undefined
}

const LOCAL_PCM_DECODE_MAX_BYTES = LOCAL_PCM_STREAM_MAX_BYTES
const LOCAL_PCM_DECODE_TIMEOUT_MS = 180_000
const LOCAL_PCM_STREAM_PROTOCOL_VERSION = LOCAL_PCM_STREAM_VERSION

class LocalPcmDecodeLimitError extends Error {
  readonly code = LOCAL_PCM_DECODE_LIMIT_EXCEEDED_CODE

  constructor(message = 'Decoded audio exceeds the 192 MiB Standard playback limit.') {
    super(message)
    this.name = 'LocalPcmDecodeLimitError'
  }
}

interface LocalPcmDecodeResult {
  requestId: number
  sampleRate: number
  channels: number
  frames: number
  pcmByteLength: number
  interleavedPcm: ArrayBuffer
  probeMs: number
  decodeMs: number
  backgroundPriorityApplied: boolean
  transportTimings: LocalAudioPcmTransportTimings
}

interface LocalPcmDecodeSession {
  key: string
  requestId: number
  sender: Electron.WebContents
  filePath: string
  sampleRate: number
  expectedChannels: number | null
  channels: number
  initialPriority: 'interactive' | 'background'
  priority: 'interactive' | 'background'
  backgroundPriorityApplied: boolean
  handlerStartedAtMs: number
  binaryResolutionMs: number
  probeAbortController: AbortController | null
  probeMs: number
  ffmpeg: ChildProcessWithoutNullStreams | null
  ffmpegStartedAtMs: number | null
  ffmpegCompletedAtMs: number | null
  decodeCompletedAtMs: number | null
  allocationMs: number
  initialAllocationMs: number
  growthAllocationMs: number
  allocationGrowthCount: number
  outputBuffer: Buffer | null
  totalBytes: number
  stderrChunks: string[]
  settled: boolean
  cancelled: boolean
  decodeTimeout: NodeJS.Timeout | null
  releaseSenderHooks: (() => void) | null
  stream: LocalPcmStreamState | null
  resolve: (result: LocalPcmDecodeResult | null) => void
  reject: (error: Error) => void
}

interface LocalPcmStreamPendingSuccess {
  pcm: Buffer
  pcmByteLength: number
}

interface LocalPcmStreamState {
  port: Electron.MessagePortMain
  nonce: string
  ready: boolean
  credits: number
  nextChunkOffset: number
  nextChunkSequence: number
  nextCreditSequence: number
  startSent: boolean
  chunkCount: number
  dispatchCopyMs: number
  dispatchPostMs: number
  pendingSuccess: LocalPcmStreamPendingSuccess | null
  releasePortHooks: (() => void) | null
}

const localPcmDecodeSessions = new Map<string, LocalPcmDecodeSession>()

interface RemoteStreamSession {
  id: number
  sender: Electron.WebContents
  filePath: string
  sourceType: RemoteStreamSourceType
  startTimeSeconds: number
  sampleRate: number
  channels: number
  durationSeconds: number | null
  ffmpeg: ChildProcessWithoutNullStreams
  abortController: AbortController
  responseReader: ReadableStreamDefaultReader<Uint8Array> | null
  startupResolve: ((info: RemoteStreamInfo) => void) | null
  startupReject: ((error: Error) => void) | null
  startupSettled: boolean
  startupChunk: RemoteStreamChunk | null
  stdoutRemainder: Buffer
  stderrChunks: string[]
  loadedBytes: number
  totalBytes: number | null
  chunkCount: number
  decodedFrames: number
  consumedFrames: number
  rendererReady: boolean
  stdoutPausedForBackpressure: boolean
  lastProgressEmitAt: number
  done: boolean
  failed: boolean
  cancelled: boolean
  emittedStartedEvent: boolean
  stdinClosed: boolean
  releaseSenderHooks: (() => void) | null
}

function resolveRemoteTrackDurationSeconds(filePath: string): number | null {
  const track = library.getTrackByPath(filePath)
  if (!track) return null
  return typeof track.duration === 'number' && Number.isFinite(track.duration) && track.duration > 0
    ? track.duration
    : null
}

function resolveProgressiveStreamSourceType(filePath: string): RemoteStreamSourceType {
  if (isSubsonicPath(filePath)) return 'subsonic'
  if (isJellyfinPath(filePath)) return 'jellyfin'
  return 'local'
}

function normalizeProgressiveStartTimeSeconds(value: unknown): number {
  const numeric = Number(value)
  if (!Number.isFinite(numeric) || numeric <= 0) return 0
  return numeric
}

function buildRemoteLoadProgress(
  session: Pick<
    RemoteStreamSession,
    'filePath' | 'sourceType' | 'startTimeSeconds' | 'loadedBytes' | 'totalBytes' | 'chunkCount' | 'decodedFrames' | 'sampleRate' | 'durationSeconds' | 'done' | 'failed'
  >,
  stage: RemoteAudioLoadProgress['stage']
): RemoteAudioLoadProgress {
  const percent = session.totalBytes && session.totalBytes > 0
    ? Math.max(0, Math.min(1, session.loadedBytes / session.totalBytes))
    : null
  const decodedSeconds = session.sampleRate > 0 ? session.decodedFrames / session.sampleRate : 0
  const bufferedSeconds = session.sourceType === 'local'
    ? session.startTimeSeconds + decodedSeconds
    : decodedSeconds
  const bufferedPercent = session.durationSeconds && session.durationSeconds > 0
    ? Math.max(0, Math.min(1, bufferedSeconds / session.durationSeconds))
    : null

  return {
    path: session.filePath,
    sourceType: session.sourceType,
    stage,
    loadedBytes: session.loadedBytes,
    totalBytes: session.totalBytes,
    chunkCount: session.chunkCount,
    percent,
    done: session.done,
    failed: session.failed,
    bufferedSeconds,
    bufferedPercent,
    analyzedSeconds: bufferedSeconds,
    analyzedPercent: bufferedPercent,
    playable: bufferedSeconds >= REMOTE_STREAM_PLAYABLE_SECONDS
  }
}

function safeSendRemoteLoadProgress(session: RemoteStreamSession, stage: RemoteAudioLoadProgress['stage'], force: boolean = false): void {
  if (session.sender.isDestroyed()) return
  const now = Date.now()
  if (!force && stage !== 'complete' && stage !== 'failed' && now - session.lastProgressEmitAt < SUBSONIC_DOWNLOAD_PROGRESS_EMIT_INTERVAL_MS) {
    return
  }
  session.lastProgressEmitAt = now
  const progress = buildRemoteLoadProgress(session, stage)
  session.sender.send('audio:progressiveLoadProgress', progress)
  if (session.sourceType !== 'local') {
    session.sender.send('audio:remoteLoadProgress', progress)
  }
}

function safeSendRemoteStreamEvent(session: RemoteStreamSession, payload: RemoteStreamEvent): void {
  if (session.sender.isDestroyed()) return
  session.sender.send('audio:progressiveStreamEvent', payload)
  if (session.sourceType !== 'local') {
    session.sender.send('audio:remoteStreamEvent', payload)
  }
}

function settleRemoteStreamStartup(session: RemoteStreamSession, outcome: { ok: true } | { ok: false; error: Error }): void {
  if (session.startupSettled) return
  session.startupSettled = true
  if (outcome.ok) {
    session.startupResolve?.({
      sessionId: session.id,
      path: session.filePath,
      sourceType: session.sourceType,
      sampleRate: session.sampleRate,
      channels: session.channels,
      durationSeconds: session.durationSeconds,
      startTimeSeconds: session.startTimeSeconds,
      initialChunk: session.startupChunk
    })
  } else {
    session.startupReject?.(outcome.error)
  }
  session.startupResolve = null
  session.startupReject = null
}

function updateLocalProgressiveStreamBackpressure(session: RemoteStreamSession): void {
  if (session.sourceType !== 'local' || session.done || session.cancelled) return

  const action = resolveLocalProgressiveBackpressureAction({
    sampleRate: session.sampleRate,
    decodedFrames: session.decodedFrames,
    consumedFrames: session.consumedFrames,
    rendererReady: session.rendererReady,
    stdoutPaused: session.stdoutPausedForBackpressure,
    startupFrames: LOCAL_STREAM_STARTUP_CHUNK_FRAMES
  })
  if (action === 'pause') {
    session.ffmpeg.stdout.pause()
    session.stdoutPausedForBackpressure = true
    return
  }

  if (action === 'resume') {
    session.stdoutPausedForBackpressure = false
    session.ffmpeg.stdout.resume()
  }
}

function emitRemoteStreamChunk(session: RemoteStreamSession, data: Buffer): void {
  if (session.sender.isDestroyed()) return

  const frameSizeBytes = session.channels * 4
  const frameCount = Math.floor(data.length / frameSizeBytes)
  if (frameCount <= 0) return

  session.decodedFrames += frameCount
  session.chunkCount += 1
  const payload: RemoteStreamChunk = {
    sessionId: session.id,
    path: session.filePath,
    sourceType: session.sourceType,
    sampleRate: session.sampleRate,
    channels: session.channels,
    frameCount,
    pcmData: toStandaloneArrayBuffer(data),
    decodedFrames: session.decodedFrames,
    decodedSeconds: session.decodedFrames / session.sampleRate
  }

  if (!session.emittedStartedEvent) {
    session.startupChunk = payload
    session.emittedStartedEvent = true
    safeSendRemoteStreamEvent(session, {
      sessionId: session.id,
      path: session.filePath,
      sourceType: session.sourceType,
      type: 'started',
      sampleRate: session.sampleRate,
      channels: session.channels,
      durationSeconds: session.durationSeconds,
      startTimeSeconds: session.startTimeSeconds
    })
    settleRemoteStreamStartup(session, { ok: true })
  } else {
    session.sender.send('audio:progressiveStreamChunk', payload)
    if (session.sourceType !== 'local') {
      session.sender.send('audio:remoteStreamChunk', payload)
    }
  }

  safeSendRemoteLoadProgress(session, 'streaming')
  updateLocalProgressiveStreamBackpressure(session)
}

function finalizeRemoteStreamSession(
  session: RemoteStreamSession,
  outcome: 'complete' | 'cancelled' | 'failed',
  error?: Error
): void {
  if (session.done) return

  session.done = true
  session.failed = outcome === 'failed'
  session.cancelled = outcome === 'cancelled'
  remoteStreamSessions.delete(session.id)

  session.releaseSenderHooks?.()
  session.releaseSenderHooks = null

  try {
    session.abortController.abort()
  } catch {
    // Ignore abort races during teardown.
  }

  try {
    session.responseReader?.cancel().catch(() => undefined)
  } catch {
    // Ignore reader cancellation failures during teardown.
  }
  session.responseReader = null

  try {
    session.stdinClosed = true
    if (!session.ffmpeg.stdin.destroyed) {
      session.ffmpeg.stdin.end()
    }
  } catch {
    // Ignore stdin teardown failures.
  }

  try {
    if (!session.ffmpeg.killed) {
      session.ffmpeg.kill('SIGKILL')
    }
  } catch {
    // Ignore child teardown failures.
  }

  const decodedSeconds = session.sampleRate > 0 ? session.decodedFrames / session.sampleRate : 0
  if (outcome === 'complete') {
    if (!session.emittedStartedEvent) {
      settleRemoteStreamStartup(session, {
        ok: false,
        error: new Error('Progressive stream produced no decodable audio.')
      })
    }
    safeSendRemoteLoadProgress(session, 'complete', true)
    safeSendRemoteStreamEvent(session, {
      sessionId: session.id,
      path: session.filePath,
      sourceType: session.sourceType,
      type: 'complete',
      decodedFrames: session.decodedFrames,
      decodedSeconds
    })
    return
  }

  const failure = error ?? new Error(outcome === 'cancelled' ? 'Progressive stream was cancelled.' : 'Progressive stream failed.')
  settleRemoteStreamStartup(session, { ok: false, error: failure })
  safeSendRemoteLoadProgress(session, 'failed', true)
  safeSendRemoteStreamEvent(session, outcome === 'cancelled'
    ? {
        sessionId: session.id,
        path: session.filePath,
        sourceType: session.sourceType,
        type: 'cancelled',
        decodedFrames: session.decodedFrames,
        decodedSeconds
      }
    : {
        sessionId: session.id,
        path: session.filePath,
        sourceType: session.sourceType,
        type: 'failed',
        message: failure.message,
        decodedFrames: session.decodedFrames,
        decodedSeconds
      }
  )
}

function isRemoteStreamPipeTeardownError(error: unknown): boolean {
  if (!error || typeof error !== 'object') return false

  const code = 'code' in error ? (error as { code?: unknown }).code : undefined
  if (typeof code === 'string' && (code === 'EPIPE' || code === 'ERR_STREAM_DESTROYED')) {
    return true
  }

  if (error instanceof Error) {
    return error.message.includes('EPIPE') || error.message.includes('ERR_STREAM_DESTROYED')
  }

  return false
}

async function writeRemoteStreamInput(session: RemoteStreamSession, chunk: Uint8Array): Promise<void> {
  if (session.cancelled || session.done) return
  if (session.stdinClosed || !session.ffmpeg.stdin.writable || session.ffmpeg.stdin.destroyed) {
    throw new Error('FFmpeg input pipe is not writable.')
  }

  await new Promise<void>((resolve, reject) => {
    session.ffmpeg.stdin.write(chunk, (error) => {
      if (error) {
        if (session.cancelled || session.done || session.stdinClosed) {
          resolve()
          return
        }
        reject(error)
        return
      }
      resolve()
    })
  })
}

function validateRemoteAudioResponse(response: Response, label: string): void {
  if (!response.ok) {
    throw new Error(`${label} stream request failed (${response.status})`)
  }

  const contentType = (response.headers.get('content-type') ?? '').trim().toLowerCase()
  if (
    contentType
    && (contentType.includes('json') || contentType.includes('xml') || contentType.startsWith('text/'))
  ) {
    throw new Error(`${label} stream response was not audio.`)
  }
}

async function openSubsonicRemoteStreamResponse(
  filePath: string,
  signal: AbortSignal
): Promise<{ response: Response; sourceType: 'subsonic' }> {
  const parsed = parseSubsonicTrackPath(filePath)
  if (!parsed) {
    throw new Error('Invalid Subsonic track path.')
  }

  const credentials = requireSubsonicSourceCredentials(parsed.sourceId)
  if (credentials.source.enabled !== 1) {
    await library.setTrackAvailability(filePath, false, 'source_disabled')
    throw new Error(`Subsonic source "${credentials.source.name}" is disabled.`)
  }

  const urls = [
    buildSubsonicStreamUrl(credentials.connection, parsed.sourceTrackId, {
      maxBitRateKbps: SUBSONIC_STREAM_MAX_BITRATE_KBPS
    }),
    buildSubsonicStreamUrl(credentials.connection, parsed.sourceTrackId)
  ]

  let lastError: Error | null = null
  for (const url of urls) {
    try {
      const response = await fetch(url, { method: 'GET', signal })
      validateRemoteAudioResponse(response, 'Subsonic')
      await library.setTrackAvailability(filePath, true, null, { persist: false })
      return { response, sourceType: 'subsonic' }
    } catch (error) {
      lastError = error instanceof Error ? error : new Error('Subsonic stream request failed.')
    }
  }

  await library.setTrackAvailability(filePath, false, 'source_unavailable')
  throw lastError ?? new Error('Subsonic stream request failed.')
}

async function fetchJellyfinRemoteStreamResponse(
  filePath: string,
  signal: AbortSignal
): Promise<{ response: Response; sourceType: 'jellyfin' }> {
  const parsed = parseJellyfinTrackPath(filePath)
  if (!parsed) {
    throw new Error('Invalid Jellyfin track path.')
  }

  const credentials = requireJellyfinSourceCredentials(parsed.sourceId)
  if (credentials.source.enabled !== 1) {
    await library.setTrackAvailability(filePath, false, 'source_disabled')
    throw new Error(`Jellyfin source "${credentials.source.name}" is disabled.`)
  }

  const fetchWithContext = async (
    useTranscode: boolean,
    forceRefreshAuth: boolean = false
  ): Promise<Response> => {
    let authContext = await getJellyfinAuthContext(parsed.sourceId, credentials.connection, {
      forceRefresh: forceRefreshAuth
    })

    const performFetch = async (): Promise<Response> => {
      const url = useTranscode
        ? buildJellyfinTranscodeStreamUrl(credentials.connection, parsed.sourceTrackId, authContext, JELLYFIN_STREAM_MAX_BITRATE_KBPS)
        : buildJellyfinStreamUrl(credentials.connection, parsed.sourceTrackId, authContext.accessToken)
      const response = await fetch(url, {
        method: 'GET',
        signal,
        headers: buildJellyfinStreamRequestHeaders(credentials.connection, authContext)
      })
      validateRemoteAudioResponse(response, 'Jellyfin')
      return response
    }

    try {
      return await performFetch()
    } catch (error) {
      if (!isJellyfinUnauthorizedError(error)) {
        throw error
      }

      clearJellyfinAuthContext(parsed.sourceId)
      authContext = await getJellyfinAuthContext(parsed.sourceId, credentials.connection, { forceRefresh: true })
      return await performFetch()
    }
  }

  try {
    const response = await fetchWithContext(true)
    await library.setTrackAvailability(filePath, true, null, { persist: false })
    return { response, sourceType: 'jellyfin' }
  } catch (transcodeError) {
    console.warn(`Jellyfin bitrate-limited stream failed for ${filePath}, retrying raw stream:`, transcodeError)
  }

  try {
    const response = await fetchWithContext(false)
    await library.setTrackAvailability(filePath, true, null, { persist: false })
    return { response, sourceType: 'jellyfin' }
  } catch (error) {
    await library.setTrackAvailability(filePath, false, 'source_unavailable')
    throw error instanceof Error ? error : new Error('Jellyfin stream request failed.')
  }
}

async function openRemoteStreamResponse(
  filePath: string,
  signal: AbortSignal
): Promise<{ response: Response; sourceType: RemoteStreamSourceType }> {
  if (isSubsonicPath(filePath)) {
    return openSubsonicRemoteStreamResponse(filePath, signal)
  }
  if (isJellyfinPath(filePath)) {
    return fetchJellyfinRemoteStreamResponse(filePath, signal)
  }
  throw new Error('Remote streaming is only available for Subsonic and Jellyfin tracks.')
}

function pumpRemoteStreamOutput(session: RemoteStreamSession, chunk: Buffer): void {
  if (chunk.length === 0) return

  const frameSizeBytes = session.channels * 4
  if (frameSizeBytes <= 0) return

  session.stdoutRemainder = session.stdoutRemainder.length > 0
    ? Buffer.concat([session.stdoutRemainder, chunk])
    : chunk

  while (true) {
    const chunkFrames = session.sourceType === 'local'
      ? session.decodedFrames >= Math.floor(session.sampleRate * LOCAL_STREAM_STEADY_AFTER_SECONDS)
        ? LOCAL_STREAM_STEADY_CHUNK_FRAMES
        : LOCAL_STREAM_STARTUP_CHUNK_FRAMES
      : REMOTE_STREAM_CHUNK_FRAMES
    const chunkSizeBytes = chunkFrames * frameSizeBytes
    if (session.stdoutRemainder.length < chunkSizeBytes) break

    const nextChunk = session.stdoutRemainder.subarray(0, chunkSizeBytes)
    session.stdoutRemainder = session.stdoutRemainder.subarray(chunkSizeBytes)
    emitRemoteStreamChunk(session, nextChunk)
  }
}

function flushRemoteStreamOutput(session: RemoteStreamSession): void {
  if (session.stdoutRemainder.length === 0) return

  const frameSizeBytes = session.channels * 4
  const alignedBytes = session.stdoutRemainder.length - (session.stdoutRemainder.length % frameSizeBytes)
  if (alignedBytes <= 0) {
    session.stdoutRemainder = Buffer.alloc(0)
    return
  }

  emitRemoteStreamChunk(session, session.stdoutRemainder.subarray(0, alignedBytes))
  session.stdoutRemainder = Buffer.alloc(0)
}

async function startProgressiveStreamSession(
  sender: Electron.WebContents,
  filePath: string,
  outputSampleRate: number,
  expectedChannels?: number | null,
  options: ProgressiveStreamStartOptions = {}
): Promise<RemoteStreamInfo> {
  const ffmpegPath = await resolveBinary('ffmpeg')
  if (!ffmpegPath) {
    throw new Error('FFmpeg could not be resolved for progressive streaming.')
  }

  const sourceType = resolveProgressiveStreamSourceType(filePath)
  const requestedStartTimeSeconds = sourceType === 'local'
    ? normalizeProgressiveStartTimeSeconds(options.startTimeSeconds)
    : 0
  const normalizedSampleRate = Number.isFinite(outputSampleRate) && outputSampleRate > 0
    ? Math.max(8_000, Math.round(outputSampleRate))
    : 48_000
  const dbTrack = library.getTrackByPath(filePath)
  const normalizedChannels = Number.isFinite(expectedChannels)
    ? Math.max(1, Math.min(8, Math.round(Number(expectedChannels))))
    : Math.max(1, Math.min(8, dbTrack?.channels ?? 2))
  const abortController = new AbortController()

  let reader: ReadableStreamDefaultReader<Uint8Array> | null = null
  let totalBytes: number | null = null
  if (sourceType === 'local') {
    totalBytes = null
  } else {
    const { response } = await openRemoteStreamResponse(filePath, abortController.signal)
    reader = response.body?.getReader() ?? null
    if (!reader) {
      throw new Error('Remote stream response body was not readable.')
    }

    const contentLengthHeader = response.headers.get('content-length')
    const parsedContentLength = contentLengthHeader ? Number.parseInt(contentLengthHeader, 10) : Number.NaN
    totalBytes = Number.isFinite(parsedContentLength) && parsedContentLength > 0 ? parsedContentLength : null
  }

  const ffmpegInputArgs = sourceType === 'local'
    ? [
        ...(requestedStartTimeSeconds > 0 ? ['-ss', String(requestedStartTimeSeconds)] : []),
        '-i', filePath
      ]
    : ['-i', 'pipe:0']
  const ffmpeg = spawn(
    ffmpegPath,
    [
      '-v', 'error',
      '-nostdin',
      ...ffmpegInputArgs,
      '-map', '0:a:0',
      '-vn',
      '-acodec', 'pcm_f32le',
      '-f', 'f32le',
      '-ar', String(normalizedSampleRate),
      '-ac', String(normalizedChannels),
      'pipe:1'
    ],
    {
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true
    }
  )

  const sessionId = nextRemoteStreamSessionId
  nextRemoteStreamSessionId += 1

  const infoPromise = new Promise<RemoteStreamInfo>((resolve, reject) => {
    const session: RemoteStreamSession = {
      id: sessionId,
      sender,
      filePath,
      sourceType,
      startTimeSeconds: requestedStartTimeSeconds,
      sampleRate: normalizedSampleRate,
      channels: normalizedChannels,
      durationSeconds: resolveRemoteTrackDurationSeconds(filePath),
      ffmpeg,
      abortController,
      responseReader: reader,
      startupResolve: resolve,
      startupReject: reject,
      startupSettled: false,
      startupChunk: null,
      stdoutRemainder: Buffer.alloc(0),
      stderrChunks: [],
      loadedBytes: 0,
      totalBytes,
      chunkCount: 0,
      decodedFrames: 0,
      consumedFrames: 0,
      rendererReady: false,
      stdoutPausedForBackpressure: false,
      lastProgressEmitAt: 0,
      done: false,
      failed: false,
      cancelled: false,
      emittedStartedEvent: false,
      stdinClosed: false,
      releaseSenderHooks: null
    }

    remoteStreamSessions.set(session.id, session)

    // Tear the session down if the renderer goes away mid-stream (window
    // closed or reloaded); otherwise ffmpeg keeps decoding for nothing.
    const handleSenderDestroyed = (): void => {
      finalizeRemoteStreamSession(session, 'cancelled')
    }
    const handleSenderNavigation = (
      _event: Electron.Event,
      _url: string,
      isInPlace: boolean,
      isMainFrame: boolean
    ): void => {
      if (!isMainFrame || isInPlace) return
      finalizeRemoteStreamSession(session, 'cancelled')
    }
    sender.once('destroyed', handleSenderDestroyed)
    sender.on('did-start-navigation', handleSenderNavigation)
    session.releaseSenderHooks = () => {
      try {
        sender.removeListener('destroyed', handleSenderDestroyed)
        sender.removeListener('did-start-navigation', handleSenderNavigation)
      } catch {
        // Listener removal can race with sender teardown.
      }
    }

    safeSendRemoteLoadProgress(session, sourceType === 'local' ? 'streaming' : 'downloading', true)

    ffmpeg.stderr.setEncoding('utf8')
    ffmpeg.stderr.on('data', (data: string | Buffer) => {
      session.stderrChunks.push(String(data))
      if (session.stderrChunks.length > 8) {
        session.stderrChunks.shift()
      }
    })

    ffmpeg.stdin.on('finish', () => {
      session.stdinClosed = true
    })

    ffmpeg.stdin.on('close', () => {
      session.stdinClosed = true
    })

    ffmpeg.stdin.on('error', (error) => {
      session.stdinClosed = true
      if (session.done || session.cancelled) return
      if (isRemoteStreamPipeTeardownError(error)) {
        return
      }
      finalizeRemoteStreamSession(
        session,
        'failed',
        error instanceof Error ? error : new Error('Progressive FFmpeg input pipe failed.')
      )
    })

    ffmpeg.stdout.on('data', (data: Buffer) => {
      pumpRemoteStreamOutput(session, data)
    })

    ffmpeg.stdout.on('end', () => {
      flushRemoteStreamOutput(session)
    })

    ffmpeg.on('error', (error) => {
      finalizeRemoteStreamSession(session, 'failed', error instanceof Error ? error : new Error('Progressive FFmpeg process failed.'))
    })

    ffmpeg.on('close', (code) => {
      session.stdinClosed = true
      if (session.done) return
      if (session.cancelled) {
        finalizeRemoteStreamSession(session, 'cancelled')
        return
      }
      if (code === 0) {
        finalizeRemoteStreamSession(session, 'complete')
        return
      }

      const stderr = session.stderrChunks.join(' ').trim()
      finalizeRemoteStreamSession(session, 'failed', new Error(
        stderr.length > 0
          ? `Progressive stream decode failed: ${stderr}`
          : `Progressive stream decode failed (ffmpeg exit ${code ?? 'unknown'}).`
      ))
    })

    if (sourceType === 'local') {
      try {
        if (!ffmpeg.stdin.destroyed) {
          ffmpeg.stdin.end()
        }
      } catch {
        // FFmpeg reads local files directly; stdin is intentionally unused.
      }
    } else if (reader) {
      void (async () => {
        try {
          while (true) {
            const { done, value } = await reader.read()
            if (done) break
            if (!value || value.byteLength === 0) continue

            session.loadedBytes += value.byteLength
            safeSendRemoteLoadProgress(session, session.decodedFrames > 0 ? 'streaming' : 'downloading')
            await writeRemoteStreamInput(session, value)
          }

          if (!ffmpeg.stdin.destroyed) {
            ffmpeg.stdin.end()
          }
        } catch (error) {
          if (session.done || session.cancelled) return
          if (isRemoteStreamPipeTeardownError(error)) return
          finalizeRemoteStreamSession(session, 'failed', error instanceof Error ? error : new Error('Remote stream download failed.'))
        }
      })()
    }
  })

  return infoPromise
}

async function cancelProgressiveStreamSession(sessionId: number): Promise<void> {
  const session = remoteStreamSessions.get(sessionId)
  if (!session) return
  session.cancelled = true
  finalizeRemoteStreamSession(session, 'cancelled')
}

function execFileAsync(command: string, args: string[], options: ExecFileOptions = {}): Promise<string> {
  return new Promise((resolve, reject) => {
    execFile(
      command,
      args,
      {
        ...options,
        encoding: 'utf8',
        windowsHide: true
      },
      (error, stdout) => {
        if (error) {
          reject(error)
          return
        }
        resolve(stdout ?? '')
      }
    )
  })
}

async function resolveBinary(binary: 'ffmpeg' | 'ffprobe'): Promise<string | null> {
  const cached = binaryPathCache[binary]
  if (cached !== undefined) {
    return cached
  }

  const isWindows = process.platform === 'win32'
  const executable = `${binary}${isWindows ? '.exe' : ''}`
  const packagedStaticCandidates = isDev
    ? []
    : (
        binary === 'ffmpeg'
          ? [join(process.resourcesPath, 'app.asar.unpacked', 'node_modules', 'ffmpeg-static', executable)]
          : [join(process.resourcesPath, 'app.asar.unpacked', 'node_modules', 'ffprobe-static', 'bin', process.platform, process.arch, executable)]
      )
  const systemCandidates = binary === 'ffmpeg'
    ? (isWindows ? ['ffmpeg.exe', 'ffmpeg'] : ['ffmpeg', '/opt/homebrew/bin/ffmpeg', '/usr/local/bin/ffmpeg'])
    : (isWindows ? ['ffprobe.exe', 'ffprobe'] : ['ffprobe', '/opt/homebrew/bin/ffprobe', '/usr/local/bin/ffprobe'])

  const staticModulePath = await resolveStaticModuleBinary(binary)
  const candidateSet = new Set<string>([
    ...(isDev ? [] : [
      join(process.resourcesPath, executable),
      join(process.resourcesPath, 'bin', executable)
    ]),
    ...packagedStaticCandidates,
    ...(staticModulePath ? [staticModulePath] : []),
    ...systemCandidates
  ])
  const candidates = Array.from(candidateSet).flatMap((candidate) => {
    const unpacked = toAsarUnpackedPath(candidate)
    return unpacked !== candidate ? [candidate, unpacked] : [candidate]
  })

  for (const candidate of candidates) {
    if (looksLikePath(candidate)) {
      try {
        await access(candidate)
      } catch {
        continue
      }
    }
    try {
      await execFileAsync(candidate, ['-version'], { timeout: 4000, maxBuffer: 64 * 1024 })
      binaryPathCache[binary] = candidate
      return candidate
    } catch {
      // Try next candidate.
    }
  }

  binaryPathCache[binary] = null
  return null
}

async function resolveStaticModuleBinary(binary: 'ffmpeg' | 'ffprobe'): Promise<string | null> {
  try {
    if (binary === 'ffmpeg') {
      const module = await import('ffmpeg-static')
      return typeof module.default === 'string' ? module.default : null
    }

    const module = await import('ffprobe-static') as { path?: string; default?: { path?: string } }
    const modulePath = module.path ?? module.default?.path
    return typeof modulePath === 'string' ? modulePath : null
  } catch {
    return null
  }
}

function toAsarUnpackedPath(candidate: string): string {
  if (!candidate.includes('app.asar')) return candidate
  return candidate.replace('app.asar', 'app.asar.unpacked')
}

function looksLikePath(candidate: string): boolean {
  return candidate.includes('/') || candidate.includes('\\') || /^[a-zA-Z]:[\\/]/.test(candidate)
}

function toStringOrUndefined(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined
  const normalized = value.trim()
  return normalized.length > 0 ? normalized : undefined
}

function toNumberOrUndefined(value: unknown): number | undefined {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value === 'string') {
    const parsed = Number(value)
    return Number.isFinite(parsed) ? parsed : undefined
  }
  return undefined
}

function collectFfprobeHints(stream: Record<string, unknown>, format?: Record<string, unknown>): string[] {
  const hints: string[] = []
  const push = (value: unknown) => {
    const text = toStringOrUndefined(value)
    if (text) hints.push(text)
  }

  push(stream.codec_name)
  push(stream.codec_long_name)
  push(stream.profile)
  push(stream.codec_tag_string)
  push(stream.codec_tag)
  push(stream.channel_layout)

  const streamTags = stream.tags
  if (streamTags && typeof streamTags === 'object') {
    for (const tagValue of Object.values(streamTags)) {
      push(tagValue)
    }
  }

  const sideDataList = stream.side_data_list
  if (Array.isArray(sideDataList)) {
    for (const sideData of sideDataList) {
      if (!sideData || typeof sideData !== 'object') continue
      for (const sideDataValue of Object.values(sideData)) {
        push(sideDataValue)
      }
    }
  }

  if (format && typeof format === 'object') {
    push(format.format_name)
    push(format.format_long_name)
    const formatTags = format.tags
    if (formatTags && typeof formatTags === 'object') {
      for (const tagValue of Object.values(formatTags)) {
        push(tagValue)
      }
    }
  }

  return hints
}

function shouldProbeWithFfprobe(filePath: string, metadata: LoadedAudioMetadata): boolean {
  const ext = extname(filePath).toLowerCase()
  if (ext === '.m4a' || ext === '.mp4' || ext === '.m4b' || ext === '.m4p' || ext === '.aac') {
    return true
  }

  return !metadata.channels || !metadata.codec || !metadata.codecProfile
}

async function probeAudioMetadataWithFfprobe(filePath: string): Promise<FfprobeAudioMetadata | null> {
  const ffprobePath = await resolveBinary('ffprobe')
  if (!ffprobePath) return null

  try {
    const stdout = await execFileAsync(
      ffprobePath,
      [
        '-v', 'error',
        '-print_format', 'json',
        '-show_streams',
        '-show_format',
        '-select_streams', 'a:0',
        filePath
      ],
      { timeout: 10000, maxBuffer: 1024 * 1024 }
    )
    const parsed = JSON.parse(stdout) as { streams?: Array<Record<string, unknown>>; format?: Record<string, unknown> }
    const stream = parsed.streams?.[0]
    if (!stream) return null

    const codecName = toStringOrUndefined(stream.codec_name)
    const codecLongName = toStringOrUndefined(stream.codec_long_name)
    const codecProfile = toStringOrUndefined(stream.profile)
    const channels = toNumberOrUndefined(stream.channels)
    const hints = collectFfprobeHints(stream, parsed.format)

    return {
      channels,
      codec: codecName ?? codecLongName,
      codecProfile,
      isAtmosJoc: isAtmosJocStream(codecName ?? codecLongName, codecProfile, hints),
      hints
    }
  } catch (error) {
    console.warn(`ffprobe metadata probe failed for ${filePath}:`, error)
    return null
  }
}

function isSubsonicPath(pathValue: string): boolean {
  return parseSubsonicTrackPath(pathValue) !== null
}

function isJellyfinPath(pathValue: string): boolean {
  return parseJellyfinTrackPath(pathValue) !== null
}

function sanitizeAudioExtension(extension: string | null | undefined): string {
  const normalized = String(extension ?? '').trim().toLowerCase()
  if (!normalized) return ''
  const safe = normalized.replace(/[^a-z0-9]/g, '')
  if (!safe) return ''
  return `.${safe}`
}

async function writeTempAudioFileFromBuffer(
  buffer: ArrayBuffer,
  extension: string | null | undefined
): Promise<{ tempDir: string; filePath: string }> {
  const tempDir = await mkdtemp(join(tmpdir(), 'astra-remote-'))
  const ext = sanitizeAudioExtension(extension)
  const tempPath = join(tempDir, `stream${ext || '.bin'}`)
  const data = Buffer.from(buffer)
  await writeFile(tempPath, data)
  return { tempDir, filePath: tempPath }
}

async function resolveSubsonicAudioPayload(
  filePath: string,
  options: {
    onDownloadProgress?: (progress: RemoteAudioLoadProgress) => void
  } = {}
): Promise<{
  parsed: { sourceId: number; sourceTrackId: string }
  track: library.DbTrack | null
  streamUrl: string
  data: ArrayBuffer
}> {
  const parsed = parseSubsonicTrackPath(filePath)
  if (!parsed) {
    throw new Error('Invalid Subsonic track path.')
  }

  const credentials = requireSubsonicSourceCredentials(parsed.sourceId)
  if (credentials.source.enabled !== 1) {
    await library.setTrackAvailability(filePath, false, 'source_disabled')
    throw new Error(`Subsonic source "${credentials.source.name}" is disabled.`)
  }

  const streamUrl = buildSubsonicStreamUrl(credentials.connection, parsed.sourceTrackId, {
    maxBitRateKbps: SUBSONIC_STREAM_MAX_BITRATE_KBPS
  })
  let latestProgress: {
    loadedBytes: number
    totalBytes: number | null
    chunkCount: number
  } = {
    loadedBytes: 0,
    totalBytes: null,
    chunkCount: 0
  }
  let lastProgressEmitAt = 0
  const emitDownloadProgress = (
    progress: SubsonicDownloadProgress,
    optionsOverride: { force?: boolean; failed?: boolean } = {}
  ) => {
    latestProgress = {
      loadedBytes: progress.loadedBytes,
      totalBytes: progress.totalBytes,
      chunkCount: progress.chunkCount
    }

    if (!options.onDownloadProgress) return
    const force = optionsOverride.force === true
    const now = Date.now()
    if (!force && !progress.done && now - lastProgressEmitAt < SUBSONIC_DOWNLOAD_PROGRESS_EMIT_INTERVAL_MS) {
      return
    }
    lastProgressEmitAt = now

    const percent = progress.totalBytes && progress.totalBytes > 0
      ? Math.max(0, Math.min(1, progress.loadedBytes / progress.totalBytes))
      : null

    options.onDownloadProgress({
      path: filePath,
      sourceType: 'subsonic',
      stage: 'downloading',
      loadedBytes: progress.loadedBytes,
      totalBytes: progress.totalBytes,
      chunkCount: progress.chunkCount,
      percent,
      done: progress.done,
      failed: optionsOverride.failed === true,
      bufferedSeconds: 0,
      bufferedPercent: 0,
      analyzedSeconds: 0,
      analyzedPercent: 0,
      playable: false
    })
  }

  try {
    emitDownloadProgress(
      {
        loadedBytes: 0,
        totalBytes: null,
        chunkCount: 0,
        done: false
      },
      { force: true }
    )

    let data: ArrayBuffer
    try {
      data = await fetchSubsonicTrackBytes(credentials.connection, parsed.sourceTrackId, {
        timeoutMs: 20_000,
        retries: 1,
        maxBitRateKbps: SUBSONIC_STREAM_MAX_BITRATE_KBPS,
        onDownloadProgress: (progress) => {
          emitDownloadProgress(progress, { force: progress.done })
        }
      })
    } catch (transcodeError) {
      // Some servers or codecs cannot transcode; retry raw stream before failing.
      console.warn(`Subsonic bitrate-limited stream failed for ${filePath}, retrying raw stream:`, transcodeError)
      emitDownloadProgress(
        {
          loadedBytes: 0,
          totalBytes: null,
          chunkCount: 0,
          done: false
        },
        { force: true }
      )
      data = await fetchSubsonicTrackBytes(credentials.connection, parsed.sourceTrackId, {
        timeoutMs: 20_000,
        retries: 1,
        onDownloadProgress: (progress) => {
          emitDownloadProgress(progress, { force: progress.done })
        }
      })
    }
    await library.setTrackAvailability(filePath, true, null, { persist: false })
    return {
      parsed,
      track: library.getTrackByPath(filePath),
      streamUrl,
      data
    }
  } catch (error) {
    emitDownloadProgress(
      {
        loadedBytes: latestProgress.loadedBytes,
        totalBytes: latestProgress.totalBytes,
        chunkCount: latestProgress.chunkCount,
        done: true
      },
      { force: true, failed: true }
    )
    await library.setTrackAvailability(filePath, false, 'source_unavailable')
    throw error
  }
}

async function resolveJellyfinAudioPayload(
  filePath: string,
  options: {
    onDownloadProgress?: (progress: RemoteAudioLoadProgress) => void
  } = {}
): Promise<{
  parsed: { sourceId: number; sourceTrackId: string }
  track: library.DbTrack | null
  streamUrl: string
  data: ArrayBuffer
}> {
  const parsed = parseJellyfinTrackPath(filePath)
  if (!parsed) {
    throw new Error('Invalid Jellyfin track path.')
  }

  const credentials = requireJellyfinSourceCredentials(parsed.sourceId)
  if (credentials.source.enabled !== 1) {
    await library.setTrackAvailability(filePath, false, 'source_disabled')
    throw new Error(`Jellyfin source "${credentials.source.name}" is disabled.`)
  }

  let authContext = await getJellyfinAuthContext(parsed.sourceId, credentials.connection)
  let streamUrl = buildJellyfinStreamUrl(credentials.connection, parsed.sourceTrackId, authContext.accessToken)
  let latestProgress: {
    loadedBytes: number
    totalBytes: number | null
    chunkCount: number
  } = {
    loadedBytes: 0,
    totalBytes: null,
    chunkCount: 0
  }
  let lastProgressEmitAt = 0
  const emitDownloadProgress = (
    progress: JellyfinDownloadProgress,
    optionsOverride: { force?: boolean; failed?: boolean } = {}
  ) => {
    latestProgress = {
      loadedBytes: progress.loadedBytes,
      totalBytes: progress.totalBytes,
      chunkCount: progress.chunkCount
    }

    if (!options.onDownloadProgress) return
    const force = optionsOverride.force === true
    const now = Date.now()
    if (!force && !progress.done && now - lastProgressEmitAt < SUBSONIC_DOWNLOAD_PROGRESS_EMIT_INTERVAL_MS) {
      return
    }
    lastProgressEmitAt = now

    const percent = progress.totalBytes && progress.totalBytes > 0
      ? Math.max(0, Math.min(1, progress.loadedBytes / progress.totalBytes))
      : null

    options.onDownloadProgress({
      path: filePath,
      sourceType: 'jellyfin',
      stage: 'downloading',
      loadedBytes: progress.loadedBytes,
      totalBytes: progress.totalBytes,
      chunkCount: progress.chunkCount,
      percent,
      done: progress.done,
      failed: optionsOverride.failed === true,
      bufferedSeconds: 0,
      bufferedPercent: 0,
      analyzedSeconds: 0,
      analyzedPercent: 0,
      playable: false
    })
  }

  try {
    emitDownloadProgress(
      {
        loadedBytes: 0,
        totalBytes: null,
        chunkCount: 0,
        done: false
      },
      { force: true }
    )

    const fetchWithAuthContext = async (
      context: { accessToken: string; userId: string },
      options: { allowTranscodeRetry?: boolean } = {}
    ): Promise<ArrayBuffer> => {
      try {
        return await fetchJellyfinTrackBytes(credentials.connection, parsed.sourceTrackId, context, {
          timeoutMs: 20_000,
          retries: 1,
          maxBitRateKbps: JELLYFIN_STREAM_MAX_BITRATE_KBPS,
          onDownloadProgress: (progress) => {
            emitDownloadProgress(progress, { force: progress.done })
          }
        })
      } catch (transcodeError) {
        if (options.allowTranscodeRetry === false) {
          throw transcodeError
        }

        console.warn(`Jellyfin bitrate-limited stream failed for ${filePath}, retrying raw stream:`, transcodeError)
        emitDownloadProgress(
          {
            loadedBytes: 0,
            totalBytes: null,
            chunkCount: 0,
            done: false
          },
          { force: true }
        )
        return fetchJellyfinTrackBytes(credentials.connection, parsed.sourceTrackId, context, {
          timeoutMs: 20_000,
          retries: 1,
          onDownloadProgress: (progress) => {
            emitDownloadProgress(progress, { force: progress.done })
          }
        })
      }
    }

    let data: ArrayBuffer
    try {
      data = await fetchWithAuthContext(authContext)
    } catch (error) {
      if (!isJellyfinUnauthorizedError(error)) {
        throw error
      }

      clearJellyfinAuthContext(parsed.sourceId)
      authContext = await getJellyfinAuthContext(parsed.sourceId, credentials.connection, { forceRefresh: true })
      streamUrl = buildJellyfinStreamUrl(credentials.connection, parsed.sourceTrackId, authContext.accessToken)
      emitDownloadProgress(
        {
          loadedBytes: 0,
          totalBytes: null,
          chunkCount: 0,
          done: false
        },
        { force: true }
      )
      data = await fetchWithAuthContext(authContext, { allowTranscodeRetry: true })
    }

    await library.setTrackAvailability(filePath, true, null, { persist: false })
    return {
      parsed,
      track: library.getTrackByPath(filePath),
      streamUrl,
      data
    }
  } catch (error) {
    emitDownloadProgress(
      {
        loadedBytes: latestProgress.loadedBytes,
        totalBytes: latestProgress.totalBytes,
        chunkCount: latestProgress.chunkCount,
        done: true
      },
      { force: true, failed: true }
    )
    await library.setTrackAvailability(filePath, false, 'source_unavailable')
    throw error
  }
}

async function decodeAudioWithFfmpeg(filePath: string): Promise<ArrayBuffer | null> {
  if (isSubsonicPath(filePath) || isJellyfinPath(filePath)) {
    let tempDir: string | null = null
    try {
      const payload = isSubsonicPath(filePath)
        ? await resolveSubsonicAudioPayload(filePath)
        : await resolveJellyfinAudioPayload(filePath)
      const temp = await writeTempAudioFileFromBuffer(payload.data, payload.track?.format)
      tempDir = temp.tempDir
      return await decodeAudioWithFfmpeg(temp.filePath)
    } catch (error) {
      console.warn(`FFmpeg compatibility decode failed for ${filePath}:`, error)
      return null
    } finally {
      if (tempDir) {
        await rm(tempDir, { recursive: true, force: true }).catch(() => undefined)
      }
    }
  }

  const ffmpegPath = await resolveBinary('ffmpeg')
  if (!ffmpegPath) return null

  const tempDir = await mkdtemp(join(tmpdir(), 'astra-ffmpeg-'))
  const outputPath = join(tempDir, 'decoded.wav')

  try {
    await execFileAsync(
      ffmpegPath,
      [
        '-v', 'error',
        '-y',
        '-i', filePath,
        '-map', '0:a:0',
        '-vn',
        '-c:a', 'pcm_s16le',
        '-f', 'wav',
        outputPath
      ],
      { timeout: 60000, maxBuffer: 4 * 1024 * 1024 }
    )

    const decoded = await readFile(outputPath)
    return toStandaloneArrayBuffer(decoded)
  } catch (error) {
    console.warn(`FFmpeg compatibility decode failed for ${filePath}:`, error)
    return null
  } finally {
    await rm(tempDir, { recursive: true, force: true }).catch(() => undefined)
  }
}

function localPcmDecodeSessionKey(sender: Electron.WebContents, requestId: number): string {
  return `${sender.id}:${requestId}`
}

function normalizeLocalPcmDecodeRequest(
  requestIdValue: unknown,
  filePathValue: unknown,
  outputSampleRateValue: unknown,
  expectedChannelsValue?: unknown,
  priorityValue?: unknown
): {
  requestId: number
  filePath: string
  sampleRate: number
  expectedChannels: number | null
  priority: 'interactive' | 'background'
} {
  const requestId = Number(requestIdValue)
  if (!Number.isSafeInteger(requestId) || requestId < 0) {
    throw new Error('Local audio decode requires a non-negative integer request ID.')
  }

  if (typeof filePathValue !== 'string' || filePathValue.trim().length === 0) {
    throw new Error('Local audio decode requires a file path.')
  }
  const filePath = filePathValue
  if (isSubsonicPath(filePath) || isJellyfinPath(filePath)) {
    throw new Error('Local audio decode does not accept remote track paths.')
  }

  const outputSampleRate = Number(outputSampleRateValue)
  if (!Number.isFinite(outputSampleRate) || outputSampleRate <= 0) {
    throw new Error('Local audio decode requires a valid output sample rate.')
  }
  const sampleRate = Math.min(384_000, Math.max(8_000, Math.round(outputSampleRate)))

  const requestedChannels = Number(expectedChannelsValue)
  const expectedChannels = Number.isFinite(requestedChannels) && requestedChannels > 0
    ? Math.round(requestedChannels)
    : null
  if (expectedChannels !== null && expectedChannels > 8) {
    throw new Error('Local FFmpeg decode supports at most 8 channels; falling back to Chromium decoding.')
  }
  const priority = priorityValue === 'background' ? 'background' : 'interactive'

  return { requestId, filePath, sampleRate, expectedChannels, priority }
}

interface LocalPcmStreamProbe {
  channels: number
  durationSeconds: number | null
}

function parseFfprobeTimeBase(value: unknown): number | null {
  if (typeof value !== 'string') return null
  const [numeratorValue, denominatorValue] = value.split('/', 2)
  const numerator = Number(numeratorValue)
  const denominator = Number(denominatorValue)
  if (!Number.isFinite(numerator) || !Number.isFinite(denominator) || denominator === 0) return null
  const seconds = numerator / denominator
  return Number.isFinite(seconds) && seconds > 0 ? seconds : null
}

async function probeLocalPcmStream(
  session: LocalPcmDecodeSession,
  ffprobePath: string
): Promise<LocalPcmStreamProbe> {
  const controller = new AbortController()
  session.probeAbortController = controller
  try {
    const stdout = await execFileAsync(
      ffprobePath,
      [
        '-v', 'error',
        '-print_format', 'json',
        '-show_entries', 'stream=channels,duration,duration_ts,time_base:format=duration',
        '-select_streams', 'a:0',
        session.filePath
      ],
      {
        timeout: 10_000,
        maxBuffer: 256 * 1024,
        signal: controller.signal
      }
    )
    const parsed = JSON.parse(stdout) as {
      streams?: Array<Record<string, unknown>>
      format?: Record<string, unknown>
    }
    const stream = parsed.streams?.[0]
    const channels = Math.round(toNumberOrUndefined(stream?.channels) ?? 0)
    if (channels < 1 || channels > 8) {
      throw new Error(
        channels > 8
          ? 'Local FFmpeg decode supports at most 8 channels; falling back to Chromium decoding.'
          : 'FFprobe could not determine the local audio stream channel count.'
      )
    }

    const durationTs = toNumberOrUndefined(stream?.duration_ts)
    const timeBaseSeconds = parseFfprobeTimeBase(stream?.time_base)
    const durationFromTimeBase = durationTs !== undefined && timeBaseSeconds !== null
      ? durationTs * timeBaseSeconds
      : null
    const durationCandidates = [
      durationFromTimeBase,
      toNumberOrUndefined(stream?.duration),
      toNumberOrUndefined(parsed.format?.duration)
    ]
    const durationSeconds = durationCandidates.find(
      (candidate): candidate is number => typeof candidate === 'number'
        && Number.isFinite(candidate)
        && candidate > 0
    ) ?? null

    return { channels, durationSeconds }
  } finally {
    if (session.probeAbortController === controller) {
      session.probeAbortController = null
    }
  }
}

function allocateInitialLocalPcmOutput(
  durationSeconds: number | null,
  sampleRate: number,
  channels: number
): Buffer {
  const frameSizeBytes = channels * Float32Array.BYTES_PER_ELEMENT
  const fallbackBytes = 8 * 1024 * 1024
  const minimumBytes = 64 * 1024
  let capacity = fallbackBytes
  if (durationSeconds !== null) {
    const estimatedFrames = Math.ceil(durationSeconds * sampleRate)
    const resamplerSlackFrames = 4096
    const estimatedPcmBytes = estimatedFrames * frameSizeBytes
    if (
      !Number.isSafeInteger(estimatedPcmBytes)
      || estimatedPcmBytes > LOCAL_PCM_DECODE_MAX_BYTES
    ) {
      throw new LocalPcmDecodeLimitError()
    }
    const allocationBytes = (estimatedFrames + resamplerSlackFrames) * frameSizeBytes
    if (Number.isSafeInteger(allocationBytes) && allocationBytes > 0) {
      capacity = allocationBytes
    }
  }
  capacity = Math.max(minimumBytes, Math.min(LOCAL_PCM_DECODE_MAX_BYTES, Math.ceil(capacity)))
  return Buffer.allocUnsafe(capacity)
}

function ensureLocalPcmOutputCapacity(session: LocalPcmDecodeSession, requiredBytes: number): Buffer {
  if (requiredBytes > LOCAL_PCM_DECODE_MAX_BYTES) {
    throw new LocalPcmDecodeLimitError()
  }
  const current = session.outputBuffer
  if (current && requiredBytes <= current.byteLength) return current

  const previousCapacity = current?.byteLength ?? 0
  const grownCapacity = Math.max(requiredBytes, Math.ceil(previousCapacity * 1.5), 64 * 1024)
  const allocationStartedAtMs = mainDiagnosticNow()
  let next: Buffer | null = null
  try {
    next = Buffer.allocUnsafe(Math.min(LOCAL_PCM_DECODE_MAX_BYTES, grownCapacity))
    if (current && session.totalBytes > 0) {
      current.copy(next, 0, 0, session.totalBytes)
    }
    session.outputBuffer = next
    session.allocationGrowthCount += 1
  } finally {
    const growthAllocationMs = mainDiagnosticNow() - allocationStartedAtMs
    session.growthAllocationMs += growthAllocationMs
    session.allocationMs += growthAllocationMs
  }
  if (!next) throw new Error('Failed to allocate decoded PCM output capacity.')
  sendLocalPcmStreamResize(session, next.byteLength)
  return next
}

type LocalPcmDecodeOutcome =
  | { type: 'success'; pcm: Buffer; pcmByteLength: number }
  | { type: 'cancelled' }
  | { type: 'failed'; error: Error; failureKind?: 'decode' | 'transport' }

function postLocalPcmStreamMessage(
  session: LocalPcmDecodeSession,
  message: Record<string, unknown>
): boolean {
  const stream = session.stream
  if (!stream) return false
  try {
    stream.port.postMessage(message)
    return true
  } catch {
    return false
  }
}

function failLocalPcmStreamProtocol(session: LocalPcmDecodeSession, message: string): void {
  if (session.settled) return
  settleLocalPcmDecodeSession(session, {
    type: 'failed',
    error: new Error(message),
    failureKind: 'transport'
  })
}

function sendLocalPcmStreamStart(session: LocalPcmDecodeSession): void {
  const stream = session.stream
  const output = session.outputBuffer
  if (!stream || stream.startSent || !output || session.channels < 1) return
  if (!postLocalPcmStreamMessage(session, {
    type: 'start',
    version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
    requestId: session.requestId,
    nonce: stream.nonce,
    sampleRate: session.sampleRate,
    channels: session.channels,
    backingBufferBytes: output.byteLength
  })) {
    failLocalPcmStreamProtocol(session, 'PCM stream closed before decode metadata could be delivered.')
    return
  }
  stream.startSent = true
}

function sendLocalPcmStreamResize(
  session: LocalPcmDecodeSession,
  backingBufferBytes: number
): void {
  const stream = session.stream
  if (!stream || !stream.startSent || session.settled) return
  if (!postLocalPcmStreamMessage(session, {
    type: 'resize',
    version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
    requestId: session.requestId,
    nonce: stream.nonce,
    backingBufferBytes
  })) {
    failLocalPcmStreamProtocol(session, 'PCM stream closed while its assembly buffer was being resized.')
  }
}

function flushLocalPcmStreamChunks(session: LocalPcmDecodeSession): void {
  const stream = session.stream
  const output = session.outputBuffer
  if (
    session.settled
    || !stream
    || !stream.ready
    || !stream.startSent
    || !output
  ) return

  const completedBytes = stream.pendingSuccess?.pcmByteLength ?? null
  const availableBytes = completedBytes ?? (
    Math.floor(session.totalBytes / LOCAL_PCM_STREAM_CHUNK_BYTES) * LOCAL_PCM_STREAM_CHUNK_BYTES
  )

  while (stream.credits > 0 && stream.nextChunkOffset < availableBytes) {
    const byteOffset = stream.nextChunkOffset
    const byteEnd = Math.min(byteOffset + LOCAL_PCM_STREAM_CHUNK_BYTES, availableBytes)
    const copyStartedAtMs = mainDiagnosticNow()
    const payload = output.buffer.slice(
      output.byteOffset + byteOffset,
      output.byteOffset + byteEnd
    ) as ArrayBuffer
    stream.dispatchCopyMs += mainDiagnosticNow() - copyStartedAtMs

    const sequence = stream.nextChunkSequence
    const postStartedAtMs = mainDiagnosticNow()
    const posted = postLocalPcmStreamMessage(session, {
      type: 'chunk',
      version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
      requestId: session.requestId,
      nonce: stream.nonce,
      sequence,
      byteOffset,
      byteLength: payload.byteLength,
      payload
    })
    stream.dispatchPostMs += mainDiagnosticNow() - postStartedAtMs
    if (!posted) {
      failLocalPcmStreamProtocol(session, 'PCM stream closed while decoded audio was being delivered.')
      return
    }

    stream.credits -= 1
    stream.nextChunkOffset = byteEnd
    stream.nextChunkSequence += 1
    stream.chunkCount += 1
  }

  if (
    stream.pendingSuccess
    && stream.nextChunkOffset === stream.pendingSuccess.pcmByteLength
  ) {
    const outcome = stream.pendingSuccess
    stream.pendingSuccess = null
    settleLocalPcmDecodeSession(session, {
      type: 'success',
      pcm: outcome.pcm,
      pcmByteLength: outcome.pcmByteLength
    })
  }
}

function beginLocalPcmStreamDelivery(
  session: LocalPcmDecodeSession,
  port: Electron.MessagePortMain,
  nonce: string
): void {
  const stream: LocalPcmStreamState = {
    port,
    nonce,
    ready: false,
    credits: 0,
    nextChunkOffset: 0,
    nextChunkSequence: 0,
    nextCreditSequence: 0,
    startSent: false,
    chunkCount: 0,
    dispatchCopyMs: 0,
    dispatchPostMs: 0,
    pendingSuccess: null,
    releasePortHooks: null
  }
  session.stream = stream

  const handleMessage = (event: Electron.MessageEvent): void => {
    if (session.settled) return
    const message = event.data
    if (
      !isLocalPcmStreamRendererMessage(message)
      || message.requestId !== session.requestId
      || message.nonce !== stream.nonce
    ) {
      failLocalPcmStreamProtocol(session, 'PCM stream received an invalid or stale control message.')
      return
    }

    if (message.type === 'ready') {
      if (
        stream.ready
        || message.credits !== LOCAL_PCM_STREAM_MAX_CREDITS
      ) {
        failLocalPcmStreamProtocol(session, 'PCM stream received invalid initial delivery credits.')
        return
      }
      stream.ready = true
      stream.credits = LOCAL_PCM_STREAM_MAX_CREDITS
      flushLocalPcmStreamChunks(session)
      return
    }

    if (message.type === 'credit') {
      if (
        !stream.ready
        || message.credits !== 1
        || message.sequence !== stream.nextCreditSequence
        || stream.nextCreditSequence >= stream.nextChunkSequence
        || stream.credits >= LOCAL_PCM_STREAM_MAX_CREDITS
      ) {
        failLocalPcmStreamProtocol(session, 'PCM stream received an invalid or duplicate delivery credit.')
        return
      }
      stream.nextCreditSequence += 1
      stream.credits += 1
      flushLocalPcmStreamChunks(session)
      return
    }

    if (message.type === 'cancel') {
      settleLocalPcmDecodeSession(session, { type: 'cancelled' })
      return
    }

    failLocalPcmStreamProtocol(session, 'PCM stream received an unsupported control message.')
  }
  const handleClose = (): void => {
    if (!session.settled) {
      settleLocalPcmDecodeSession(session, { type: 'cancelled' })
    }
  }
  port.on('message', handleMessage)
  port.on('close', handleClose)
  stream.releasePortHooks = () => {
    try {
      port.off('message', handleMessage)
      port.off('close', handleClose)
    } catch {
      // Port cleanup can race with renderer teardown.
    }
  }
  if (!postLocalPcmStreamMessage(session, {
    type: 'accepted',
    version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
    requestId: session.requestId,
    nonce
  })) {
    failLocalPcmStreamProtocol(session, 'PCM stream closed before the decode request was accepted.')
    return
  }
  port.start()
}

function queueLocalPcmStaticWaveformAnalysis(
  session: LocalPcmDecodeSession,
  pcm: Buffer,
  pcmByteLength: number,
): void {
  const sender = session.sender
  let senderProcessId: number | null = null
  let senderRoutingId: number | null = null
  try {
    senderProcessId = sender.mainFrame.processId
    senderRoutingId = sender.mainFrame.routingId
  } catch {
    // A renderer teardown between PCM completion and scheduling makes the
    // eventual presentation-only result unnecessary.
  }

  const queued = setImmediate(() => {
    const waveformStartedAtMs = mainDiagnosticNow()
    void analyzeNativeStaticTrackWaveformAsync(
      pcm,
      pcmByteLength,
      session.channels,
    ).then((waveformData) => {
      const waveformAnalysisMs = roundMainDiagnosticMs(mainDiagnosticNow() - waveformStartedAtMs)
      const result: StaticTrackWaveformResult = waveformData
        ? {
            version: STATIC_TRACK_WAVEFORM_RESULT_VERSION,
            status: 'ready',
            requestId: session.requestId,
            trackPath: session.filePath,
            waveformData,
            waveformAnalysisMs,
          }
        : {
            version: STATIC_TRACK_WAVEFORM_RESULT_VERSION,
            status: 'failed',
            requestId: session.requestId,
            trackPath: session.filePath,
            waveformAnalysisMs,
            failureKind: getNativeStaticTrackWaveformFailureKind(),
          }

      let delivered = false
      try {
        const currentFrame = sender.mainFrame
        if (
          !sender.isDestroyed()
          && senderProcessId !== null
          && senderRoutingId !== null
          && currentFrame.processId === senderProcessId
          && currentFrame.routingId === senderRoutingId
        ) {
          sender.send(STATIC_TRACK_WAVEFORM_RESULT_IPC_CHANNEL, result)
          delivered = true
        }
      } catch {
        // The decode remains successful when its renderer disappears before
        // presentation metadata is ready.
      }

      logMemoryDiagnosticsMainEvent(
        'local_static_waveform_completed',
        {
          requestId: session.requestId,
          decodeRequestId: session.requestId,
          trackPath: session.filePath,
          outcome: result.status,
          waveformAnalysisMs,
          delivered,
          error: result.status === 'failed' ? getNativeStaticTrackWaveformError() : null,
        },
        { captureSample: false },
      )
    }).catch((error) => {
      console.warn('[audio-waveform] asynchronous static waveform dispatch failed:', error)
    })
  })
  queued.unref()
}

function settleLocalPcmDecodeSession(
  session: LocalPcmDecodeSession,
  outcome: LocalPcmDecodeOutcome
): void {
  if (session.settled) return
  session.settled = true
  session.cancelled = outcome.type === 'cancelled'
  localPcmDecodeSessions.delete(session.key)

  session.releaseSenderHooks?.()
  session.releaseSenderHooks = null
  const stream = session.stream
  stream?.releasePortHooks?.()
  if (stream) stream.releasePortHooks = null
  if (session.decodeTimeout) {
    clearTimeout(session.decodeTimeout)
    session.decodeTimeout = null
  }
  session.probeAbortController?.abort()
  session.probeAbortController = null

  const ffmpeg = session.ffmpeg
  if (outcome.type !== 'success' && ffmpeg && !ffmpeg.killed) {
    try {
      ffmpeg.kill('SIGKILL')
    } catch {
      // Process teardown can race with a natural FFmpeg exit.
    }
  }

  session.outputBuffer = null

  const frameSizeBytes = session.channels * Float32Array.BYTES_PER_ELEMENT
  const successValidationError = outcome.type === 'success' && (
    outcome.pcmByteLength === 0
    || outcome.pcmByteLength > outcome.pcm.byteLength
    || outcome.pcmByteLength % frameSizeBytes !== 0
  )
    ? new Error('FFmpeg produced invalid or frame-misaligned PCM audio.')
    : null
  let diagnosticOutcome = successValidationError ? 'failed' : outcome.type
  let streamDeliveryError: Error | null = null
  const settledAtMs = mainDiagnosticNow()
  const ffmpegMs = session.ffmpegStartedAtMs === null
    ? 0
    : (session.ffmpegCompletedAtMs ?? settledAtMs) - session.ffmpegStartedAtMs
  let payloadFinalizationMs = 0
  let mainHandlerMs = (session.decodeCompletedAtMs ?? settledAtMs) - session.handlerStartedAtMs
  let transportTimings: LocalAudioPcmTransportTimings | null = null
  let waveformAnalysisInput: { pcm: Buffer; pcmByteLength: number } | null = null

  if (outcome.type === 'cancelled') {
    if (stream) {
      postLocalPcmStreamMessage(session, {
        type: 'cancelled',
        version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
        requestId: session.requestId,
        nonce: stream.nonce
      })
    }
    session.resolve(null)
  } else if (outcome.type === 'failed') {
    const decodeErrorCode = outcome.error instanceof LocalPcmDecodeLimitError
      ? LOCAL_PCM_DECODE_LIMIT_EXCEEDED_CODE
      : 'PCM_DECODE_FAILED'
    if (stream) {
      postLocalPcmStreamMessage(session, {
        type: 'error',
        version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
        requestId: session.requestId,
        nonce: stream.nonce,
        kind: outcome.failureKind ?? 'decode',
        code: outcome.failureKind === 'transport'
          ? 'PCM_STREAM_TRANSPORT_ERROR'
          : decodeErrorCode,
        message: outcome.error.message
      })
    }
    session.reject(outcome.error)
  } else if (successValidationError) {
    if (stream) {
      postLocalPcmStreamMessage(session, {
        type: 'error',
        version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
        requestId: session.requestId,
        nonce: stream.nonce,
        kind: 'decode',
        code: 'PCM_DECODE_INVALID',
        message: successValidationError.message
      })
    }
    session.reject(successValidationError)
  } else {
    const payloadFinalizationStartedAtMs = mainDiagnosticNow()
    let interleavedPcm: ArrayBuffer | null = null
    if (!stream) {
      // Preallocation avoids a second full-track Buffer.concat copy. Zero the
      // unused tail before handing the complete backing buffer to Electron IPC.
      if (outcome.pcmByteLength < outcome.pcm.byteLength) {
        outcome.pcm.fill(0, outcome.pcmByteLength)
      }
      interleavedPcm = toStandaloneArrayBuffer(outcome.pcm)
    }
    payloadFinalizationMs = mainDiagnosticNow() - payloadFinalizationStartedAtMs
    mainHandlerMs = stream
      ? (session.decodeCompletedAtMs ?? mainDiagnosticNow()) - session.handlerStartedAtMs
      : mainDiagnosticNow() - session.handlerStartedAtMs

    transportTimings = {
      decodeRequestId: session.requestId,
      validPcmBytes: outcome.pcmByteLength,
      backingBufferBytes: outcome.pcm.byteLength,
      allocationGrowthCount: session.allocationGrowthCount,
      transportRoute: stream ? 'message_port_stream' : 'invoke',
      mainHandlerMs: roundMainDiagnosticMs(mainHandlerMs),
      binaryResolutionMs: roundMainDiagnosticMs(session.binaryResolutionMs),
      probeMs: roundMainDiagnosticMs(session.probeMs),
      ffmpegMs: roundMainDiagnosticMs(ffmpegMs),
      allocationMs: roundMainDiagnosticMs(session.allocationMs),
      initialAllocationMs: roundMainDiagnosticMs(session.initialAllocationMs),
      growthAllocationMs: roundMainDiagnosticMs(session.growthAllocationMs),
      payloadFinalizationMs: roundMainDiagnosticMs(payloadFinalizationMs),
      // Replaced in preload after ipcRenderer.invoke resolves. Keeping the
      // field present gives renderer consumers one stable timing shape.
      preloadInvokeMs: 0,
      ...(stream
        ? {
            streamChunkCount: stream.chunkCount,
            streamDispatchCopyMs: roundMainDiagnosticMs(stream.dispatchCopyMs),
            streamDispatchPostMs: roundMainDiagnosticMs(stream.dispatchPostMs),
            streamTailMs: roundMainDiagnosticMs(
              Math.max(0, mainDiagnosticNow() - (session.decodeCompletedAtMs ?? mainDiagnosticNow()))
            )
          }
        : {})
    }

    if (stream) {
      const posted = postLocalPcmStreamMessage(session, {
        type: 'complete',
        version: LOCAL_PCM_STREAM_PROTOCOL_VERSION,
        requestId: session.requestId,
        nonce: stream.nonce,
        frames: outcome.pcmByteLength / frameSizeBytes,
        pcmByteLength: outcome.pcmByteLength,
        probeMs: transportTimings.probeMs,
        decodeMs: transportTimings.ffmpegMs,
        backgroundPriorityApplied: session.backgroundPriorityApplied,
        chunkCount: stream.chunkCount,
        transportTimings
      })
      if (posted) {
        waveformAnalysisInput = { pcm: outcome.pcm, pcmByteLength: outcome.pcmByteLength }
        session.resolve(null)
      }
      else {
        streamDeliveryError = new Error('PCM stream closed before completion metadata was delivered.')
        diagnosticOutcome = 'failed'
        session.reject(streamDeliveryError)
      }
    } else {
      session.resolve({
        requestId: session.requestId,
        sampleRate: session.sampleRate,
        channels: session.channels,
        frames: outcome.pcmByteLength / frameSizeBytes,
        pcmByteLength: outcome.pcmByteLength,
        interleavedPcm: interleavedPcm as ArrayBuffer,
        probeMs: transportTimings.probeMs,
        decodeMs: transportTimings.ffmpegMs,
        backgroundPriorityApplied: session.backgroundPriorityApplied,
        transportTimings
      })
      waveformAnalysisInput = { pcm: outcome.pcm, pcmByteLength: outcome.pcmByteLength }
    }
  }

  if (stream) {
    try {
      stream.port.close()
    } catch {
      // Port teardown can race with renderer teardown.
    }
  }

  if (waveformAnalysisInput) {
    queueLocalPcmStaticWaveformAnalysis(
      session,
      waveformAnalysisInput.pcm,
      waveformAnalysisInput.pcmByteLength,
    )
  }

  // Keep diagnostics I/O off the measured decode/return path. A success event
  // is enqueued only after the payload has been finalized and the handler's
  // result promise has been resolved.
  const diagnosticsDetails: Record<string, unknown> = {
    requestId: session.requestId,
    decodeRequestId: session.requestId,
    trackPath: session.filePath,
    outcome: diagnosticOutcome,
    initialPriority: session.initialPriority,
    finalPriority: session.priority,
    backgroundPriorityApplied: session.backgroundPriorityApplied,
    expectedChannels: session.expectedChannels,
    probedChannels: session.channels > 0 ? session.channels : null,
    pcmByteLength: outcome.type === 'success' && !successValidationError ? outcome.pcmByteLength : null,
    validPcmBytes: outcome.type === 'success' && !successValidationError ? outcome.pcmByteLength : null,
    backingBufferBytes: outcome.type === 'success' ? outcome.pcm.byteLength : null,
    allocationGrowthCount: session.allocationGrowthCount,
    transportRoute: stream ? 'message_port_stream' : 'invoke',
    mainHandlerMs: roundMainDiagnosticMs(mainHandlerMs),
    binaryResolutionMs: roundMainDiagnosticMs(session.binaryResolutionMs),
    probeMs: roundMainDiagnosticMs(session.probeMs),
    decodeMs: session.ffmpegStartedAtMs === null ? null : roundMainDiagnosticMs(ffmpegMs),
    ffmpegMs: session.ffmpegStartedAtMs === null ? null : roundMainDiagnosticMs(ffmpegMs),
    allocationMs: roundMainDiagnosticMs(session.allocationMs),
    initialAllocationMs: roundMainDiagnosticMs(session.initialAllocationMs),
    growthAllocationMs: roundMainDiagnosticMs(session.growthAllocationMs),
    payloadFinalizationMs: roundMainDiagnosticMs(payloadFinalizationMs),
    staticWaveformAnalysisScheduled: waveformAnalysisInput !== null,
    streamChunkCount: stream?.chunkCount ?? null,
    streamDispatchCopyMs: stream ? roundMainDiagnosticMs(stream.dispatchCopyMs) : null,
    streamDispatchPostMs: stream ? roundMainDiagnosticMs(stream.dispatchPostMs) : null,
    streamTailMs: transportTimings?.streamTailMs ?? null,
    error: streamDeliveryError?.message
      ?? successValidationError?.message
      ?? (outcome.type === 'failed' ? outcome.error.message : null)
  }
  const diagnosticsImmediate = setImmediate(() => {
    logMemoryDiagnosticsMainEvent(
      'local_pcm_decode_completed',
      diagnosticsDetails,
      { captureSample: false }
    )
  })
  diagnosticsImmediate.unref()
}

async function decodeLocalAudioToPcm(
  sender: Electron.WebContents,
  requestIdValue: unknown,
  filePathValue: unknown,
  outputSampleRateValue: unknown,
  expectedChannelsValue?: unknown,
  priorityValue?: unknown,
  handlerStartedAtMs: number = mainDiagnosticNow(),
  streamDelivery?: { port: Electron.MessagePortMain; nonce: string }
): Promise<LocalPcmDecodeResult | null> {
  const request = normalizeLocalPcmDecodeRequest(
    requestIdValue,
    filePathValue,
    outputSampleRateValue,
    expectedChannelsValue,
    priorityValue
  )
  const key = localPcmDecodeSessionKey(sender, request.requestId)

  // Reusing an active request ID supersedes that exact request without
  // affecting unrelated foreground/prebuffer work owned by the renderer.
  const existing = localPcmDecodeSessions.get(key)
  if (existing) {
    settleLocalPcmDecodeSession(existing, { type: 'cancelled' })
  }

  return new Promise<LocalPcmDecodeResult | null>((resolve, reject) => {
    const session: LocalPcmDecodeSession = {
      key,
      requestId: request.requestId,
      sender,
      filePath: request.filePath,
      sampleRate: request.sampleRate,
      expectedChannels: request.expectedChannels,
      channels: 0,
      initialPriority: request.priority,
      priority: request.priority,
      backgroundPriorityApplied: false,
      handlerStartedAtMs,
      binaryResolutionMs: 0,
      probeAbortController: null,
      probeMs: 0,
      ffmpeg: null,
      ffmpegStartedAtMs: null,
      ffmpegCompletedAtMs: null,
      decodeCompletedAtMs: null,
      allocationMs: 0,
      initialAllocationMs: 0,
      growthAllocationMs: 0,
      allocationGrowthCount: 0,
      outputBuffer: null,
      totalBytes: 0,
      stderrChunks: [],
      settled: false,
      cancelled: false,
      decodeTimeout: null,
      releaseSenderHooks: null,
      stream: null,
      resolve,
      reject
    }
    localPcmDecodeSessions.set(key, session)

    const handleSenderDestroyed = (): void => {
      settleLocalPcmDecodeSession(session, { type: 'cancelled' })
    }
    const handleSenderNavigation = (
      _event: Electron.Event,
      _url: string,
      isInPlace: boolean,
      isMainFrame: boolean
    ): void => {
      if (!isMainFrame || isInPlace) return
      settleLocalPcmDecodeSession(session, { type: 'cancelled' })
    }
    sender.once('destroyed', handleSenderDestroyed)
    sender.on('did-start-navigation', handleSenderNavigation)
    session.releaseSenderHooks = () => {
      try {
        sender.removeListener('destroyed', handleSenderDestroyed)
        sender.removeListener('did-start-navigation', handleSenderNavigation)
      } catch {
        // Listener removal can race with renderer teardown.
      }
    }

    if (streamDelivery) {
      try {
        beginLocalPcmStreamDelivery(session, streamDelivery.port, streamDelivery.nonce)
      } catch (error) {
        settleLocalPcmDecodeSession(session, {
          type: 'failed',
          error: error instanceof Error
            ? error
            : new Error('PCM stream transport could not be initialized.'),
          failureKind: 'transport'
        })
      }
      if (session.settled) return
    }

    session.decodeTimeout = setTimeout(() => {
      const deliveryTimedOut = Boolean(session.stream && session.decodeCompletedAtMs !== null)
      settleLocalPcmDecodeSession(session, {
        type: 'failed',
        error: new Error(
          deliveryTimedOut
            ? 'Local PCM stream delivery timed out after decoding completed.'
            : 'Local FFmpeg decode timed out after 180 seconds; falling back to Chromium decoding.'
        ),
        ...(deliveryTimedOut ? { failureKind: 'transport' as const } : {})
      })
    }, LOCAL_PCM_DECODE_TIMEOUT_MS)
    session.decodeTimeout.unref()

    void (async () => {
      const binaryResolutionStartedAtMs = mainDiagnosticNow()
      const [ffmpegPath, ffprobePath] = await Promise.all([
        resolveBinary('ffmpeg'),
        resolveBinary('ffprobe')
      ])
      session.binaryResolutionMs = mainDiagnosticNow() - binaryResolutionStartedAtMs
      if (session.settled) return
      if (!ffmpegPath || !ffprobePath) {
        settleLocalPcmDecodeSession(session, {
          type: 'failed',
          error: new Error('FFmpeg and FFprobe are required for safe local audio decoding.')
        })
        return
      }

      const probeStartedAtMs = mainDiagnosticNow()
      const probe = await probeLocalPcmStream(session, ffprobePath)
      session.probeMs = mainDiagnosticNow() - probeStartedAtMs
      if (session.settled) return
      session.channels = probe.channels
      const allocationStartedAtMs = mainDiagnosticNow()
      try {
        session.outputBuffer = allocateInitialLocalPcmOutput(
          probe.durationSeconds,
          session.sampleRate,
          session.channels
        )
      } finally {
        const initialAllocationMs = mainDiagnosticNow() - allocationStartedAtMs
        session.initialAllocationMs += initialAllocationMs
        session.allocationMs += initialAllocationMs
      }
      sendLocalPcmStreamStart(session)
      if (session.settled) return
      if (
        isDev
        && session.expectedChannels !== null
        && session.expectedChannels !== session.channels
      ) {
        console.debug('[audio-decode] using probed channel count instead of stale metadata', {
          filePath: session.filePath,
          expectedChannels: session.expectedChannels,
          probedChannels: session.channels
        })
      }

      session.ffmpegStartedAtMs = mainDiagnosticNow()
      const ffmpeg = spawn(
        ffmpegPath,
        [
          '-v', 'error',
          '-nostdin',
          '-i', session.filePath,
          '-map', '0:a:0',
          '-vn',
          '-acodec', 'pcm_f32le',
          '-f', 'f32le',
          '-ar', String(session.sampleRate),
          'pipe:1'
        ],
        {
          stdio: ['pipe', 'pipe', 'pipe'],
          windowsHide: true
        }
      )
      session.ffmpeg = ffmpeg

      if (session.priority === 'background' && typeof ffmpeg.pid === 'number') {
        try {
          setPriority(ffmpeg.pid, osConstants.priority.PRIORITY_BELOW_NORMAL)
          session.backgroundPriorityApplied = true
        } catch (error) {
          if (isDev) {
            console.debug('[audio-decode] could not lower background ffmpeg priority', {
              pid: ffmpeg.pid,
              message: error instanceof Error ? error.message : String(error)
            })
          }
        }
      }

      ffmpeg.stderr.setEncoding('utf8')
      ffmpeg.stderr.on('data', (data: string | Buffer) => {
        session.stderrChunks.push(String(data))
        if (session.stderrChunks.length > 8) {
          session.stderrChunks.shift()
        }
      })

      ffmpeg.stdin.on('error', (error) => {
        if (session.settled || isRemoteStreamPipeTeardownError(error)) return
        settleLocalPcmDecodeSession(session, {
          type: 'failed',
          error: error instanceof Error ? error : new Error('Local FFmpeg input pipe failed.')
        })
      })

      ffmpeg.stdout.on('data', (chunk: Buffer) => {
        if (session.settled || chunk.byteLength === 0) return
        const nextTotalBytes = session.totalBytes + chunk.byteLength
        try {
          const output = ensureLocalPcmOutputCapacity(session, nextTotalBytes)
          if (session.settled) return
          chunk.copy(output, session.totalBytes)
          session.totalBytes = nextTotalBytes
          flushLocalPcmStreamChunks(session)
        } catch (error) {
          settleLocalPcmDecodeSession(session, {
            type: 'failed',
            error: error instanceof Error
              ? error
              : new Error('Decoded audio exceeds the Standard playback limit.')
          })
        }
      })

      ffmpeg.stdout.on('error', (error) => {
        if (session.settled) return
        settleLocalPcmDecodeSession(session, {
          type: 'failed',
          error: error instanceof Error ? error : new Error('Local FFmpeg output pipe failed.')
        })
      })

      ffmpeg.on('error', (error) => {
        settleLocalPcmDecodeSession(session, {
          type: 'failed',
          error: error instanceof Error ? error : new Error('Local FFmpeg decode failed to start.')
        })
      })

      ffmpeg.on('close', (code) => {
        if (session.settled) return
        const ffmpegCompletedAtMs = mainDiagnosticNow()
        session.ffmpegCompletedAtMs = ffmpegCompletedAtMs
        session.decodeCompletedAtMs = ffmpegCompletedAtMs
        if (session.cancelled) {
          settleLocalPcmDecodeSession(session, { type: 'cancelled' })
          return
        }
        if (code !== 0) {
          const stderr = session.stderrChunks.join(' ').trim()
          settleLocalPcmDecodeSession(session, {
            type: 'failed',
            error: new Error(
              stderr.length > 0
                ? `Local FFmpeg decode failed: ${stderr}`
                : `Local FFmpeg decode failed (exit ${code ?? 'unknown'}).`
            )
          })
          return
        }

        try {
          const pcm = session.outputBuffer
          if (!pcm || session.totalBytes === 0) {
            throw new Error('Local FFmpeg decode produced no PCM audio.')
          }
          const frameSizeBytes = session.channels * Float32Array.BYTES_PER_ELEMENT
          if (session.totalBytes > pcm.byteLength || session.totalBytes % frameSizeBytes !== 0) {
            throw new Error('FFmpeg produced invalid or frame-misaligned PCM audio.')
          }

          if (session.stream) {
            session.stream.pendingSuccess = {
              pcm,
              pcmByteLength: session.totalBytes
            }
            flushLocalPcmStreamChunks(session)
          } else {
            settleLocalPcmDecodeSession(session, {
              type: 'success',
              pcm,
              pcmByteLength: session.totalBytes
            })
          }
        } catch (error) {
          settleLocalPcmDecodeSession(session, {
            type: 'failed',
            error: error instanceof Error ? error : new Error('Local FFmpeg PCM assembly failed.')
          })
        }
      })

      try {
        if (!ffmpeg.stdin.destroyed) {
          ffmpeg.stdin.end()
        }
      } catch {
        // FFmpeg reads the local file directly; stdin is intentionally unused.
      }
    })().catch((error) => {
      settleLocalPcmDecodeSession(session, {
        type: 'failed',
        error: error instanceof Error ? error : new Error('Local FFmpeg decode failed.')
      })
    })
  })
}

function cancelLocalAudioDecode(sender: Electron.WebContents, requestIdValue: unknown): void {
  const requestId = Number(requestIdValue)
  if (!Number.isSafeInteger(requestId) || requestId < 0) return
  const session = localPcmDecodeSessions.get(localPcmDecodeSessionKey(sender, requestId))
  if (!session) return
  settleLocalPcmDecodeSession(session, { type: 'cancelled' })
}

function promoteLocalAudioDecode(sender: Electron.WebContents, requestIdValue: unknown): void {
  const requestId = Number(requestIdValue)
  if (!Number.isSafeInteger(requestId) || requestId < 0) return
  const session = localPcmDecodeSessions.get(localPcmDecodeSessionKey(sender, requestId))
  if (!session || session.settled || session.priority === 'interactive') return
  session.priority = 'interactive'
  const pid = session.ffmpeg?.pid
  if (typeof pid !== 'number') return
  try {
    setPriority(pid, osConstants.priority.PRIORITY_NORMAL)
  } catch (error) {
    if (isDev) {
      console.debug('[audio-decode] could not promote background ffmpeg priority', {
        pid,
        message: error instanceof Error ? error.message : String(error)
      })
    }
  }
}

interface TrackLoudnessAnalysisResult {
  loudnessLufs: number
  peakLinear: number | null
  method: string
  source?: 'cache' | 'analysis'
}

interface RendererTrackLoudnessPayload {
  loudnessLufs: number
  peakLinear?: number | null
  method?: string
}

const LOUDNESS_FFMPEG_TIMEOUT_MS = 180_000

interface LoudnessAnalysisJobPayload {
  filePath: string
  fileStat: { size: number; mtimeMs: number }
}

interface LoudnessAnalysisExecutionResult {
  result: TrackLoudnessAnalysisResult | null
  outcome: 'success' | 'aborted' | 'failed' | 'no-binary' | 'no-summary'
  capturedStderrBytes: number
  backgroundPriorityApplied: boolean
}

function execFileCaptureStderr(
  command: string,
  args: string[],
  options: ExecFileOptions = {},
  signal?: AbortSignal,
  onSpawn?: (pid: number | null) => void
): Promise<string> {
  return new Promise((resolve, reject) => {
    const child = execFile(
      command,
      args,
      {
        ...options,
        ...(signal ? { signal } : {}),
        encoding: 'utf8',
        windowsHide: true
      },
      (error, _stdout, stderr) => {
        if (error) {
          reject(error)
          return
        }
        resolve(stderr ?? '')
      }
    )
    onSpawn?.(child.pid ?? null)
  })
}

async function statForLoudness(filePath: string): Promise<{ size: number; mtimeMs: number } | null> {
  try {
    const stats = await stat(filePath)
    return { size: stats.size, mtimeMs: Math.round(stats.mtimeMs) }
  } catch {
    return null
  }
}

// Resolve a track's integrated loudness for playback normalization: stored DB
// value when fresh, otherwise a single queued ffmpeg ebur128 pass (native
// decode+analysis in a separate process, parallel to the renderer's decode).
async function runLoudnessAnalysisJob(
  job: LoudnessAnalysisJobPayload,
  context: LoudnessJobRunContext
): Promise<LoudnessAnalysisExecutionResult> {
  const ffmpegPath = await resolveBinary('ffmpeg')
  if (!ffmpegPath) {
    return {
      result: null,
      outcome: 'no-binary',
      capturedStderrBytes: 0,
      backgroundPriorityApplied: false
    }
  }

  let backgroundPriorityApplied = false
  let processHasBackgroundPriority = false
  let activePid: number | null = null
  const stopWatchingPriority = context.onPriorityChanged((priority) => {
    if (priority !== 'interactive' || activePid === null || !processHasBackgroundPriority) return
    try {
      setPriority(activePid, osConstants.priority.PRIORITY_NORMAL)
      processHasBackgroundPriority = false
    } catch (error) {
      if (isDev) {
        console.debug('[loudness] could not restore promoted ffmpeg priority', {
          pid: activePid,
          message: error instanceof Error ? error.message : String(error)
        })
      }
    }
  })
  try {
    let stderr: string
    try {
      stderr = await execFileCaptureStderr(
        ffmpegPath,
        buildEbur128Args(job.filePath),
        { timeout: LOUDNESS_FFMPEG_TIMEOUT_MS, maxBuffer: LOUDNESS_FFMPEG_MAX_STDERR_BYTES },
        context.signal,
        (pid) => {
          activePid = pid
          if (context.priority !== 'background' || pid === null) return
          try {
            setPriority(pid, osConstants.priority.PRIORITY_BELOW_NORMAL)
            backgroundPriorityApplied = true
            processHasBackgroundPriority = true
          } catch (error) {
            if (isDev) {
              console.debug('[loudness] could not lower background ffmpeg priority', {
                pid,
                message: error instanceof Error ? error.message : String(error)
              })
            }
          }
        }
      )
    } finally {
      activePid = null
      stopWatchingPriority()
    }
    const capturedStderrBytes = Buffer.byteLength(stderr, 'utf8')
    const parsed = parseEbur128Summary(stderr)
    if (!parsed) {
      console.warn(`Loudness analysis produced no summary for ${job.filePath}`)
      return {
        result: null,
        outcome: 'no-summary',
        capturedStderrBytes,
        backgroundPriorityApplied
      }
    }

    if (context.signal.aborted) {
      throw new Error('Loudness analysis was superseded before persistence.')
    }
    await library.setTrackLoudness({
      trackPath: job.filePath,
      loudnessLufs: parsed.loudnessLufs,
      peakLinear: parsed.peakLinear,
      method: 'ebur128',
      fileSize: job.fileStat.size,
      fileMtimeMs: job.fileStat.mtimeMs
    })
    return {
      result: { loudnessLufs: parsed.loudnessLufs, peakLinear: parsed.peakLinear, method: 'ebur128', source: 'analysis' },
      outcome: 'success',
      capturedStderrBytes,
      backgroundPriorityApplied
    }
  } catch (error) {
    if (context.signal.aborted) throw error
    console.warn(`Loudness analysis failed for ${job.filePath}:`, error)
    return {
      result: null,
      outcome: 'failed',
      capturedStderrBytes: 0,
      backgroundPriorityApplied
    }
  }
}

const loudnessAnalysisJobQueue = new LoudnessAnalysisJobQueue<
  LoudnessAnalysisJobPayload,
  LoudnessAnalysisExecutionResult
>({
  run: runLoudnessAnalysisJob,
  createAbortedResult: () => ({
    result: null,
    outcome: 'aborted',
    capturedStderrBytes: 0,
    backgroundPriorityApplied: false
  }),
  onSettled: (diagnostics, execution) => {
    if (!isDev) return
    console.log('[loudness] analysis job completed', {
      trackPath: diagnostics.key,
      initialPriority: diagnostics.initialPriority,
      finalPriority: diagnostics.finalPriority,
      durationMs: diagnostics.durationMs,
      queueDepthAtStart: diagnostics.queueDepthAtStart,
      attempts: diagnostics.attempts,
      wasPromoted: diagnostics.wasPromoted,
      wasAborted: diagnostics.wasAborted,
      outcome: execution?.outcome ?? 'failed',
      capturedStderrBytes: execution?.capturedStderrBytes ?? 0,
      backgroundPriorityApplied: execution?.backgroundPriorityApplied ?? false
    })
  }
})

let latestInteractiveLoudnessRequestId = 0

function supersedeInteractiveLoudness(filePath: string | null): void {
  latestInteractiveLoudnessRequestId += 1
  loudnessAnalysisJobQueue.supersedeInteractiveExcept(filePath ?? '')
}

function enqueueLoudnessAnalysisJob(
  filePath: string,
  fileStat: { size: number; mtimeMs: number },
  priority: LoudnessAnalysisPriority
): Promise<TrackLoudnessAnalysisResult | null> {
  return loudnessAnalysisJobQueue
    .enqueue(filePath, { filePath, fileStat }, priority)
    .then((execution) => execution.result)
}

async function analyzeTrackLoudness(
  filePath: string,
  priority: LoudnessAnalysisPriority = 'interactive'
): Promise<TrackLoudnessAnalysisResult | null> {
  if (!filePath || isSubsonicPath(filePath) || isJellyfinPath(filePath)) return null

  const interactiveRequestId = priority === 'interactive'
    ? ++latestInteractiveLoudnessRequestId
    : null
  if (priority === 'interactive') {
    loudnessAnalysisJobQueue.supersedeInteractiveExcept(filePath)
  }
  const isLatestInteractiveRequest = (): boolean => (
    interactiveRequestId === null || interactiveRequestId === latestInteractiveLoudnessRequestId
  )

  const fileStat = await statForLoudness(filePath)
  if (!isLatestInteractiveRequest()) return null
  if (!fileStat) return null

  const stored = library.getTrackLoudness(filePath)
  if (stored) {
    const matchesFile = (stored.fileSize == null || stored.fileSize === fileStat.size)
      && (stored.fileMtimeMs == null || stored.fileMtimeMs === fileStat.mtimeMs)
    if (matchesFile) {
      return {
        loudnessLufs: stored.loudnessLufs,
        peakLinear: stored.peakLinear,
        method: stored.method,
        source: 'cache'
      }
    }
    await library.deleteTrackLoudness(filePath)
    if (!isLatestInteractiveRequest()) return null
  }

  // The bundled ffmpeg (6.0) cannot read IAMF, so skip the doomed ebur128
  // spawn; the renderer's buffer-based analyzer computes and stores loudness
  // after the wasm decode instead (returned from the DB above on later plays).
  if (extname(filePath).toLowerCase() === '.iamf') return null
  return enqueueLoudnessAnalysisJob(filePath, fileStat, priority)
}

// Persist a loudness value the renderer computed via its JS fallback analyzer.
async function storeRendererTrackLoudness(filePath: string, payload: RendererTrackLoudnessPayload): Promise<boolean> {
  if (!filePath || isSubsonicPath(filePath) || isJellyfinPath(filePath)) return false
  if (typeof payload?.loudnessLufs !== 'number' || !Number.isFinite(payload.loudnessLufs)) return false

  const fileStat = await statForLoudness(filePath)
  await library.setTrackLoudness({
    trackPath: filePath,
    loudnessLufs: payload.loudnessLufs,
    peakLinear: typeof payload.peakLinear === 'number' && Number.isFinite(payload.peakLinear) ? payload.peakLinear : null,
    method: typeof payload.method === 'string' && payload.method.length > 0 ? payload.method : 'kweight-ungated',
    fileSize: fileStat?.size ?? null,
    fileMtimeMs: fileStat?.mtimeMs ?? null
  })
  return true
}

async function loadAudioMetadata(filePath: string): Promise<LoadedAudioMetadata | null> {
  if (isSubsonicPath(filePath) || isJellyfinPath(filePath)) {
    let tempDir: string | null = null
    const dbTrack = library.getTrackByPath(filePath)
    try {
      const payload = isSubsonicPath(filePath)
        ? await resolveSubsonicAudioPayload(filePath)
        : await resolveJellyfinAudioPayload(filePath)
      const temp = await writeTempAudioFileFromBuffer(payload.data, payload.track?.format)
      tempDir = temp.tempDir
      const parsed = await loadAudioMetadata(temp.filePath)
      if (parsed) {
        return {
          ...parsed,
          title: parsed.title ?? payload.track?.title ?? dbTrack?.title,
          artist: parsed.artist ?? payload.track?.artist ?? dbTrack?.artist,
          artistNames: parsed.artistNames && parsed.artistNames.length > 0 ? parsed.artistNames : dbTrack?.artist_names,
          album: parsed.album ?? payload.track?.album ?? dbTrack?.album,
          albumArtist: parsed.albumArtist ?? payload.track?.album_artist ?? dbTrack?.album_artist ?? undefined,
          albumArtistNames: parsed.albumArtistNames && parsed.albumArtistNames.length > 0 ? parsed.albumArtistNames : dbTrack?.album_artist_names,
          duration: parsed.duration ?? payload.track?.duration ?? dbTrack?.duration,
          format: payload.track?.format ?? dbTrack?.format ?? parsed.format,
          artworkHash: parsed.artworkHash ?? dbTrack?.artwork_hash ?? undefined,
          artwork: parsed.artworkHash || dbTrack?.artwork_hash ? undefined : parsed.artwork
        }
      }
    } catch {
      // Fall back to DB metadata below.
    } finally {
      if (tempDir) {
        await rm(tempDir, { recursive: true, force: true }).catch(() => undefined)
      }
    }

    if (!dbTrack) return null
    return {
      title: dbTrack.title,
      artist: dbTrack.artist,
      artistNames: dbTrack.artist_names,
      album: dbTrack.album,
      albumArtist: dbTrack.album_artist ?? undefined,
      albumArtistNames: dbTrack.album_artist_names,
      duration: dbTrack.duration,
      format: dbTrack.format,
      artworkHash: dbTrack.artwork_hash ?? undefined,
      channels: dbTrack.channels ?? undefined,
      codec: dbTrack.codec ?? undefined,
      codecProfile: dbTrack.codec_profile ?? undefined,
      isAtmosJoc: dbTrack.is_atmos_joc === 1,
      isIamf: dbTrack.is_iamf === 1,
      replayGainTrackDb: replayGainScanEnabled
        ? (dbTrack.replaygain_track_gain_db ?? undefined)
        : undefined,
      replayGainAlbumDb: replayGainScanEnabled
        ? (dbTrack.replaygain_album_gain_db ?? undefined)
        : undefined
    }
  }

  const name = basename(filePath)
  const fallbackTitle = name.replace(/\.[^.]+$/, '')
  const format = filePath.split('.').pop()?.toLowerCase() ?? 'unknown'
  const cachedDbTrack = library.getTrackByPath(filePath)

  // Extract metadata using music-metadata with ffprobe enrichment fallback.
  let metadata: LoadedAudioMetadata = {
    title: fallbackTitle,
    artist: 'Unknown Artist',
    album: 'Unknown Album',
    format
  }

  // IAMF (Eclipsa) sources: neither music-metadata nor the bundled ffprobe
  // (6.0) can read them; duration comes from the OBU walker / moov and
  // channels from the fixed 7.1.4 decode target.
  if (format === 'iamf') {
    try {
      const stats = collectIamfStreamStats(new Uint8Array(await readFile(filePath)))
      if (stats?.durationSeconds) metadata.duration = stats.durationSeconds
    } catch {
      // Filename-only metadata; playback surfaces the real error.
    }
    metadata.channels = 12
    metadata.codec = 'iamf'
    metadata.isIamf = true
    return metadata
  }
  if (format === 'mp4') {
    const moov = await library.readMp4MoovBox(filePath)
    if (moov && mp4HasIamfTrack(moov)) {
      metadata.duration = readMp4DurationSeconds(moov) ?? undefined
      metadata.channels = 12
      metadata.codec = 'iamf'
      metadata.isIamf = true
      return metadata
    }
    // Non-IAMF .mp4 falls through to the regular parsers (dialog-opened
    // files only; the library scanner rejects them).
  }

  try {
    const mm_metadata = await mm.parseFile(filePath, getMusicMetadataParseOptions(filePath))
    const common = mm_metadata.common
    const replayGain = extractReplayGainDb(mm_metadata)
    const parsedArtistNames = normalizeArtistNames(common.artists ?? [])
    const parsedAlbumArtistNames = normalizeArtistNames(common.albumartists ?? [])
    const artistDisplay = parsedArtistNames.length > 1
      ? formatArtistNames(parsedArtistNames)
      : common.artist || formatArtistNames(parsedArtistNames) || 'Unknown Artist'
    const albumArtistDisplay = parsedAlbumArtistNames.length > 1
      ? formatArtistNames(parsedAlbumArtistNames)
      : typeof common.albumartist === 'string'
        ? common.albumartist
        : formatArtistNames(parsedAlbumArtistNames) || undefined

    // Prefer cached artwork hashes so currentTrack does not retain large data URLs.
    let artworkHash = cachedDbTrack?.artwork_hash ?? undefined
    let artworkDataUrl: string | undefined
    if (!artworkHash && common.picture && common.picture.length > 0) {
      const pic = common.picture[0]
      const pictureData = Buffer.from(pic.data)
      artworkHash = (await library.cacheArtworkBuffer(pictureData, pic.format)) ?? undefined
      if (!artworkHash) {
        const base64 = pictureData.toString('base64')
        artworkDataUrl = `data:${pic.format};base64,${base64}`
      }
    }

    metadata = {
      title: common.title || fallbackTitle,
      artist: artistDisplay,
      artistNames: parsedArtistNames,
      album: common.album || 'Unknown Album',
      albumArtist: albumArtistDisplay,
      albumArtistNames: parsedAlbumArtistNames,
      duration: mm_metadata.format.duration,
      format,
      artworkHash,
      artwork: artworkDataUrl,
      channels: mm_metadata.format.numberOfChannels,
      codec: mm_metadata.format.codec,
      codecProfile: mm_metadata.format.codecProfile,
      isAtmosJoc: isAtmosJocStream(mm_metadata.format.codec, mm_metadata.format.codecProfile),
      replayGainTrackDb: replayGainScanEnabled
        ? (replayGain.trackGainDb ?? undefined)
        : undefined,
      replayGainAlbumDb: replayGainScanEnabled
        ? (replayGain.albumGainDb ?? undefined)
        : undefined
    }
  } catch {
    // Keep default metadata when parser fails.
  }

  if (shouldProbeWithFfprobe(filePath, metadata)) {
    const ffprobeMetadata = await probeAudioMetadataWithFfprobe(filePath)
    if (ffprobeMetadata) {
      metadata.channels = ffprobeMetadata.channels ?? metadata.channels
      metadata.codec = ffprobeMetadata.codec ?? metadata.codec
      metadata.codecProfile = ffprobeMetadata.codecProfile ?? metadata.codecProfile
      metadata.isAtmosJoc = Boolean(
        metadata.isAtmosJoc ||
        ffprobeMetadata.isAtmosJoc ||
        isAtmosJocStream(metadata.codec, metadata.codecProfile, ffprobeMetadata.hints)
      )
    }
  }

  return metadata
}

// readFile allocates an exact-size, non-pooled Buffer for anything >= Buffer.poolSize / 2
// (4KB), so audio payloads can hand out the underlying ArrayBuffer without a full copy.
function toStandaloneArrayBuffer(buffer: Buffer): ArrayBuffer {
  const underlying = buffer.buffer as ArrayBuffer
  return buffer.byteOffset === 0 && buffer.byteLength === underlying.byteLength
    ? underlying
    : underlying.slice(buffer.byteOffset, buffer.byteOffset + buffer.byteLength)
}

async function loadAudioFile(
  filePath: string,
  options: LoadAudioFileOptions = {},
  runtime: {
    onRemoteLoadProgress?: (progress: RemoteAudioLoadProgress) => void
  } = {}
) {
  const loadStartMs = Date.now()
  try {
    if (isSubsonicPath(filePath) || isJellyfinPath(filePath)) {
      const payload = isSubsonicPath(filePath)
        ? await resolveSubsonicAudioPayload(filePath, {
            onDownloadProgress: runtime.onRemoteLoadProgress
          })
        : await resolveJellyfinAudioPayload(filePath, {
            onDownloadProgress: runtime.onRemoteLoadProgress
          })
      const name = payload.track?.title ?? payload.parsed.sourceTrackId
      const response = {
        path: filePath,
        name,
        data: payload.data,
        metadata: options.metadataMode === 'none'
          ? undefined
          : (await loadAudioMetadata(filePath)) ?? undefined
      }

      const elapsedMs = Date.now() - loadStartMs
      if (isDev && elapsedMs > 1500) {
        console.warn(`[perf] loadAudioFile slow path (${elapsedMs}ms):`, {
          filePath,
          metadataMode: options.metadataMode ?? 'full',
          remote: true
        })
      }
      return response
    }

    // Read file as buffer
    const buffer = await readFile(filePath)
    const name = basename(filePath)
    if (options.metadataMode === 'none') {
      const elapsedMs = Date.now() - loadStartMs
      if (isDev && elapsedMs > 1500) {
        console.warn(`[perf] loadAudioFile slow path (${elapsedMs}ms):`, {
          filePath,
          metadataMode: 'none'
        })
      }
      return {
        path: filePath,
        name,
        data: toStandaloneArrayBuffer(buffer)
      }
    }

    const metadata = await loadAudioMetadata(filePath)

    const payload = {
      path: filePath,
      name: name,
      data: toStandaloneArrayBuffer(buffer),
      metadata: metadata ?? undefined
    }
    const elapsedMs = Date.now() - loadStartMs
    if (isDev && elapsedMs > 1500) {
      console.warn(`[perf] loadAudioFile slow path (${elapsedMs}ms):`, {
        filePath,
        metadataMode: 'full'
      })
    }
    return payload
  } catch (error) {
    const elapsedMs = Date.now() - loadStartMs
    console.error('Failed to load audio file:', error)
    if (isDev && elapsedMs > 1500) {
      console.warn(`[perf] loadAudioFile failed slow path (${elapsedMs}ms):`, {
        filePath,
        metadataMode: options.metadataMode ?? 'full'
      })
    }
    return null
  }
}

function isAtmosJocStream(codec?: string, codecProfile?: string, hints: string[] = []): boolean {
  const codecText = (codec ?? '').toLowerCase()
  const profileText = (codecProfile ?? '').toLowerCase()
  const hintText = hints.join(' ').toLowerCase()
  const combined = `${codecText} ${profileText} ${hintText}`
  const mentionsAtmos =
    combined.includes('joc') ||
    combined.includes('atmos') ||
    combined.includes('dby1')
  const isEc3Family =
    combined.includes('ec-3') ||
    combined.includes('eac3') ||
    combined.includes('ec3') ||
    combined.includes('e-ac-3') ||
    combined.includes('dolby digital plus') ||
    combined.includes('dd+')

  // JOC indicates Atmos in E-AC-3-based streams.
  if (combined.includes('joc')) return true

  return mentionsAtmos && isEc3Family
}
