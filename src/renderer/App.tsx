import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import TitleBar from './components/layout/TitleBar'
import Sidebar from './components/layout/Sidebar'
import AnalyzerDeck from './components/layout/AnalyzerDeck'
import ViewRouter from './components/layout/ViewRouter'
import TransportBar from './components/layout/TransportBar'
import QueuePanel from './components/queue/QueuePanel'
import QueuePanelBoundary from './components/queue/QueuePanelBoundary'
import TrackDragRuntime from './components/drag/TrackDragRuntime'
import CollectionQueueContextMenu from './components/queue/CollectionQueueContextMenu'
import InfoSidebar from './components/layout/InfoSidebar'
import FullscreenMode from './components/layout/FullscreenMode'
import QuickLaunchPalette from './components/layout/QuickLaunchPalette'
import DecodeFallbackCue from './components/layout/DecodeFallbackCue'
import OutputDelayCue from './components/layout/OutputDelayCue'
import UpdateAvailableCue from './components/layout/UpdateAvailableCue'
import AssociatedOpenCue from './components/layout/AssociatedOpenCue'
import BitPerfectFormatFailureDialog from './components/layout/BitPerfectFormatFailureDialog'
import ControllerHints from './components/layout/ControllerHints'
import ControllerFocusRing from './components/layout/ControllerFocusRing'
import ControllerRadialMenu from './components/layout/ControllerRadialMenu'
import LibraryIntegrityPanel from './components/library/LibraryIntegrityPanel'
import TrackIntegrityResultModal from './components/library/TrackIntegrityResultModal'
import MetadataEditorPanel from './components/metadata/MetadataEditorPanel'
import LyricsEditorPanel from './components/lyrics/LyricsEditorPanel'
import SignalShareModal from './components/signal/SignalShareModal'
import { useUIStore } from './stores/uiStore'
import { useLibraryStore } from './stores/libraryStore'
import { useRatingsStore } from './stores/ratingsStore'
import { useAudioSettingsStore } from './stores/audioSettingsStore'
import { useDiscordSettingsStore } from './stores/discordSettingsStore'
import { useThemeStore } from './stores/themeStore'
import { useUpdateStore } from './stores/updateStore'
import { useLastFmSettingsStore } from './stores/lastFmSettingsStore'
import { useLyricsStore } from './stores/lyricsStore'
import { useSubsonicSettingsStore } from './stores/subsonicSettingsStore'
import { useJellyfinSettingsStore } from './stores/jellyfinSettingsStore'
import { useGraphStore } from './stores/graphStore'
import { useListeningStatsStore } from './stores/listeningStatsStore'
import { usePlayerStore } from './stores/playerStore'
import { usePlaylistStore } from './stores/playlistStore'
import { useKeyboardShortcuts } from './hooks/useKeyboardShortcuts'
import { useMediaSession } from './hooks/useMediaSession'
import { useDiscordPresence } from './hooks/useDiscordPresence'
import { useMiniPlayerBridge } from './hooks/useMiniPlayerBridge'
import { useLyricsPopoutBridge } from './hooks/useLyricsPopoutBridge'
import { useScopePopoutBridge } from './hooks/useScopePopoutBridge'
import { useMemoryDiagnosticsBridge } from './hooks/useMemoryDiagnosticsBridge'
import { useCoverArtAccent } from './hooks/useCoverArtAccent'
import { useRuntimeAppIconSync } from './hooks/useRuntimeAppIconSync'
import { useTrayControlsBridge } from './hooks/useTrayControlsBridge'
import { usePointerFocusCleanup } from './hooks/usePointerFocusCleanup'
import { useControllerInput } from './hooks/useControllerInput'
import { usePresence } from './hooks/usePresence'
import type { Track } from './types/audio'
import { readSessionSnapshot } from './utils/sessionState'
import { installSessionPersistence } from './utils/sessionAutosave'

function toAssociatedExternalTrack(filePath: string): Track {
  const normalizedPath = filePath.replace(/\\/g, '/')
  const fileName = normalizedPath.split('/').pop() ?? filePath
  const extensionIndex = fileName.lastIndexOf('.')
  const title = extensionIndex > 0 ? fileName.slice(0, extensionIndex) : fileName
  const format = extensionIndex > 0 ? fileName.slice(extensionIndex + 1).toLowerCase() : 'unknown'

  return {
    id: filePath,
    path: filePath,
    origin: 'associated-external',
    title,
    artist: 'Unknown Artist',
    album: 'Unknown Album',
    duration: 0,
    format,
  }
}

function getAssociatedOpenSourceLabel(platform: NodeJS.Platform): string {
  if (platform === 'darwin') return 'Finder'
  if (platform === 'win32') return 'File Explorer'
  return 'File Manager'
}

/**
 * Runtime integrations intentionally live below App. Their playback-clock and
 * settings subscriptions can update frequently, but none of those updates
 * should reconcile the application shell or analyzer rack.
 */
function PointerFocusRuntime(): null {
  usePointerFocusCleanup()
  return null
}

function KeyboardShortcutsRuntime(): null {
  useKeyboardShortcuts()
  return null
}

function MediaSessionRuntime(): null {
  useMediaSession()
  return null
}

function DiscordPresenceRuntime(): null {
  useDiscordPresence()
  return null
}

function MiniPlayerBridgeRuntime(): null {
  useMiniPlayerBridge()
  return null
}

function LyricsPopoutBridgeRuntime(): null {
  useLyricsPopoutBridge()
  return null
}

function ScopePopoutBridgeRuntime(): null {
  useScopePopoutBridge()
  return null
}

function MemoryDiagnosticsBridgeRuntime(): null {
  useMemoryDiagnosticsBridge()
  return null
}

function CoverArtAccentRuntime(): null {
  useCoverArtAccent()
  return null
}

function RuntimeAppIconSync(): null {
  useRuntimeAppIconSync()
  return null
}

function TrayControlsBridgeRuntime(): null {
  useTrayControlsBridge()
  return null
}

function RuntimeBridges() {
  return (
    <>
      <PointerFocusRuntime />
      <KeyboardShortcutsRuntime />
      <MediaSessionRuntime />
      <DiscordPresenceRuntime />
      <MiniPlayerBridgeRuntime />
      <LyricsPopoutBridgeRuntime />
      <ScopePopoutBridgeRuntime />
      <MemoryDiagnosticsBridgeRuntime />
      <CoverArtAccentRuntime />
      <RuntimeAppIconSync />
      <TrayControlsBridgeRuntime />
    </>
  )
}

function ActiveViewEligibilityGuard(): null {
  const activeView = useUIStore((state) => state.activeView)
  const replaceActiveView = useUIStore((state) => state.replaceActiveView)
  const graphEnabled = useGraphStore((state) => state.enabled)
  const listeningStatsEnabled = useListeningStatsStore((state) => state.enabled)

  useEffect(() => {
    if (activeView === 'graph' && !graphEnabled) {
      replaceActiveView('home')
    }
    if (activeView === 'stats' && !listeningStatsEnabled) {
      replaceActiveView('home')
    }
  }, [activeView, graphEnabled, listeningStatsEnabled, replaceActiveView])

  return null
}

function ControllerRuntime({ showOverlays }: { showOverlays: boolean }) {
  const controllerInput = useControllerInput()

  if (!showOverlays) return null

  return (
    <>
      <ControllerFocusRing active={controllerInput.active} />
      <ControllerRadialMenu
        active={controllerInput.active}
        family={controllerInput.family}
        canOpenContext={controllerInput.canOpenContext}
        radialMenu={controllerInput.radialMenu}
      />
      <ControllerHints active={controllerInput.active} family={controllerInput.family} />
    </>
  )
}

function App() {
  const rackShellRef = useRef<HTMLDivElement | null>(null)
  const collapseToggleRef = useRef<HTMLButtonElement | null>(null)

  const showQueue = useUIStore((s) => s.showQueue)
  const showInfoSidebar = useUIStore((s) => s.showInfoSidebar)
  const isAnalyzerEditMode = useUIStore((s) => s.isAnalyzerEditMode)
  const isAnalyzerRackVisible = useUIStore((s) => s.isAnalyzerRackVisible)
  const showAnalyzerRack = useUIStore((s) => s.showAnalyzerRack)
  const hideAnalyzerRack = useUIStore((s) => s.hideAnalyzerRack)
  const isFullscreen = useUIStore((s) => s.isFullscreen)
  const analyzerHeightPx = useUIStore((s) => s.analyzerHeightPx)
  const uiScalePercent = useUIStore((s) => s.uiScalePercent)
  const [analyzerHeightPreviewPx, setAnalyzerHeightPreviewPx] = useState<number | null>(null)
  const [isCollapseToggleNearby, setIsCollapseToggleNearby] = useState(false)
  const queuePresence = usePresence(showQueue)
  const infoSidebarPresence = usePresence(showInfoSidebar)
  const fullscreenPresence = usePresence(isFullscreen, 180)

  const appStyle = useMemo(() => {
    const uiScale = uiScalePercent / 100
    return {
      '--analyzer-height': `${isAnalyzerRackVisible ? (analyzerHeightPreviewPx ?? analyzerHeightPx) : 0}px`,
      '--ui-scale': String(uiScale),
      '--ui-scale-size': `${100 / uiScale}%`,
    } as CSSProperties
  }, [analyzerHeightPreviewPx, analyzerHeightPx, isAnalyzerRackVisible, uiScalePercent])

  // Native traffic lights don't follow the CSS scale, so main re-centers them in the title bar.
  useEffect(() => {
    if (window.electronAPI?.platform !== 'darwin') return
    window.electronAPI.setUIScale?.(uiScalePercent / 100)
  }, [uiScalePercent])

  useEffect(() => {
    if (!isAnalyzerRackVisible) {
      setAnalyzerHeightPreviewPx(null)
    }
  }, [isAnalyzerRackVisible])

  useEffect(() => {
    if (!isAnalyzerRackVisible || isAnalyzerEditMode) {
      setIsCollapseToggleNearby(false)
      return
    }

    const horizontalRevealMarginPx = 24
    const topRevealMarginPx = 12
    const bottomRevealMarginPx = 24

    const updateNearbyState = (nextValue: boolean) => {
      setIsCollapseToggleNearby((currentValue) => currentValue === nextValue ? currentValue : nextValue)
    }

    const handlePointerMove = (event: PointerEvent) => {
      if (event.pointerType !== 'mouse') {
        updateNearbyState(false)
        return
      }

      const rackShell = rackShellRef.current
      const collapseToggle = collapseToggleRef.current
      if (!rackShell || !collapseToggle) {
        updateNearbyState(false)
        return
      }

      const rackRect = rackShell.getBoundingClientRect()
      const toggleRect = collapseToggle.getBoundingClientRect()
      const isInsideRack =
        event.clientX >= rackRect.left &&
        event.clientX <= rackRect.right &&
        event.clientY >= rackRect.top &&
        event.clientY <= rackRect.bottom

      if (isInsideRack) {
        updateNearbyState(false)
        return
      }

      // Reveal the hidden collapse control as the cursor approaches its resting position.
      const isNearToggle =
        event.clientX >= toggleRect.left - horizontalRevealMarginPx &&
        event.clientX <= toggleRect.right + horizontalRevealMarginPx &&
        event.clientY >= toggleRect.top - topRevealMarginPx &&
        event.clientY <= toggleRect.bottom + bottomRevealMarginPx

      updateNearbyState(isNearToggle)
    }

    const handleWindowBlur = () => {
      updateNearbyState(false)
    }

    window.addEventListener('pointermove', handlePointerMove)
    window.addEventListener('blur', handleWindowBlur)

    return () => {
      window.removeEventListener('pointermove', handlePointerMove)
      window.removeEventListener('blur', handleWindowBlur)
    }
  }, [isAnalyzerEditMode, isAnalyzerRackVisible])

  useEffect(() => {
    let sessionPersistenceCleanup: (() => void) | null = null
    let associatedOpenReady = false
    let didUnmount = false
    const sessionSnapshot = readSessionSnapshot()

    useThemeStore.getState().initFromSaved()
    useAudioSettingsStore.getState().initFromSaved()
    useDiscordSettingsStore.getState().initFromSaved()
    void useLastFmSettingsStore.getState().init()
    void useLyricsStore.getState().init()
    void useSubsonicSettingsStore.getState().init()
    void useJellyfinSettingsStore.getState().init()

    const handleAssociatedOpenFiles = async (rawPaths: string[]) => {
      const queuePaths = [...new Set(
        rawPaths
          .filter((path): path is string => typeof path === 'string')
          .map((path) => path.trim())
          .filter((path) => path.length > 0)
      )]
      if (queuePaths.length === 0) {
        return
      }

      const queueTracks = queuePaths.map(toAssociatedExternalTrack)
      const player = usePlayerStore.getState()
      await player.startPlaybackContext(queueTracks, 0, {
        contextLabel: getAssociatedOpenSourceLabel(window.electronAPI.platform)
      })
      if (usePlayerStore.getState().currentTrack?.path === queueTracks[0]?.path) {
        const firstTrack = queueTracks[0]
        player.showAssociatedOpenNotice({
          trackPath: firstTrack.path,
          title: firstTrack.title,
          fileCount: queueTracks.length,
          sourceLabel: getAssociatedOpenSourceLabel(window.electronAPI.platform)
        })
      }
    }

    const unsubscribeAssociatedOpenFiles = window.electronAPI.associatedOpenFiles.onOpenFiles((paths) => {
      void handleAssociatedOpenFiles(paths).catch((error) => {
        console.error('Failed to handle associated open files:', error)
      })
    })

    void (async () => {
      try {
        if (sessionSnapshot?.ui) {
          useUIStore.getState().restoreSession(sessionSnapshot.ui)
        }

        const libraryStore = useLibraryStore.getState()
        void useRatingsStore.getState().loadRatings()
        await libraryStore.loadLibrary()
        if (sessionSnapshot?.library) {
          await libraryStore.restoreSession(sessionSnapshot.library)
        }

        const playlistStore = usePlaylistStore.getState()
        await playlistStore.loadPlaylists()
        if (sessionSnapshot?.playlist) {
          await playlistStore.restoreSession(sessionSnapshot.playlist)
        }

        if (sessionSnapshot?.player) {
          await usePlayerStore.getState().restoreSession(sessionSnapshot.player)
        }
      } catch (error) {
        console.error('Failed to restore Astra session:', error)
      } finally {
        if (!didUnmount) {
          sessionPersistenceCleanup = installSessionPersistence({
            persistedSessionSavedAt: sessionSnapshot?.savedAt ?? null
          })
          window.electronAPI.associatedOpenFiles.markReady()
          associatedOpenReady = true
        }
      }
    })()

    const updatesStore = useUpdateStore.getState()
    if (updatesStore.autoCheckEnabled) {
      void updatesStore.checkForUpdates()
    }
    const unsubscribeFileCreatedAtBackfill = window.electronAPI.library.onFileCreatedAtBackfillComplete(() => {
      void useLibraryStore.getState().loadLibrary()
    })
    const unsubscribeBackfill = window.electronAPI.library.onAudioMetadataBackfillComplete(() => {
      void useLibraryStore.getState().loadLibrary()
    })
    // A mobile LAN sync mutates favorites/playlists in the main process.
    const unsubscribeExternalLibraryMutation = window.electronAPI.library.onExternalLibraryMutation(() => {
      void useLibraryStore.getState().loadFavorites()
      void usePlaylistStore.getState().loadPlaylists()
    })
    return () => {
      didUnmount = true
      unsubscribeFileCreatedAtBackfill()
      unsubscribeBackfill()
      unsubscribeExternalLibraryMutation()
      unsubscribeAssociatedOpenFiles()
      sessionPersistenceCleanup?.()
      if (!associatedOpenReady) {
        window.electronAPI.associatedOpenFiles.markReady()
      }
    }
  }, [])

  return (
    <div className="app-scale-host" style={appStyle}>
      <RuntimeBridges />
      <ActiveViewEligibilityGuard />
      <div
        className={`app ${isAnalyzerEditMode ? 'is-analyzer-editing' : ''}`.trim()}
      >
        <TitleBar />
        {isAnalyzerRackVisible && (
          <div
            ref={rackShellRef}
            className={`analyzer-rack-shell ${isCollapseToggleNearby ? 'is-collapse-toggle-nearby' : ''}`.trim()}
          >
            <AnalyzerDeck onAnalyzerHeightPreviewChange={setAnalyzerHeightPreviewPx} />
            {!isAnalyzerEditMode && (
              <button
                ref={collapseToggleRef}
                type="button"
                className="analyzer-rack-toggle analyzer-rack-collapse-toggle"
                onClick={hideAnalyzerRack}
                title="Hide analyzer rack"
                aria-label="Hide analyzer rack"
              >
                <svg width="14" height="8" viewBox="0 0 14 8" fill="none" aria-hidden="true">
                  <path
                    d="M1 7l6-5 6 5"
                    stroke="currentColor"
                    strokeWidth="1.5"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </button>
            )}
          </div>
        )}
        {!isAnalyzerRackVisible && (
          <button
            type="button"
            className="analyzer-rack-toggle analyzer-rack-restore-toggle"
            onClick={showAnalyzerRack}
            title="Show analyzer rack"
            aria-label="Show analyzer rack"
          >
            <svg width="14" height="8" viewBox="0 0 14 8" fill="none" aria-hidden="true">
              <path
                d="M1 7l6-5 6 5"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </button>
        )}
        <div className="app-body">
          <Sidebar />
          <div className="app-content">
            <ViewRouter />
            {queuePresence.shouldRender && (
              <div
                className="queue-sidebar"
                data-presence={queuePresence.phase}
                aria-hidden={queuePresence.phase === 'exiting'}
              >
                <QueuePanelBoundary>
                  <QueuePanel />
                </QueuePanelBoundary>
              </div>
            )}
            {infoSidebarPresence.shouldRender && (
              <div
                className="info-sidebar-presence"
                data-presence={infoSidebarPresence.phase}
                aria-hidden={infoSidebarPresence.phase === 'exiting'}
              >
                <InfoSidebar />
              </div>
            )}
          </div>
        </div>
        <TransportBar />
        <DecodeFallbackCue />
        <OutputDelayCue />
        <AssociatedOpenCue />
        <UpdateAvailableCue />
        <BitPerfectFormatFailureDialog />
        <QuickLaunchPalette />
        <LibraryIntegrityPanel />
        <TrackIntegrityResultModal />
        {!isFullscreen && (
          <>
            <MetadataEditorPanel />
            <LyricsEditorPanel />
          </>
        )}
        <SignalShareModal />
        <CollectionQueueContextMenu />
        <TrackDragRuntime />
        {fullscreenPresence.shouldRender && <FullscreenMode presencePhase={fullscreenPresence.phase} />}
        <ControllerRuntime showOverlays />
      </div>
    </div>
  )
}

export default App
