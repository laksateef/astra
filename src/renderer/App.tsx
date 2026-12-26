import { useEffect, useMemo, type CSSProperties } from 'react'
import TitleBar from './components/layout/TitleBar'
import Sidebar from './components/layout/Sidebar'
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
import LibraryIntegrityPanel from './components/library/LibraryIntegrityPanel'
import TrackIntegrityResultModal from './components/library/TrackIntegrityResultModal'
import MetadataEditorPanel from './components/metadata/MetadataEditorPanel'
import LyricsEditorPanel from './components/lyrics/LyricsEditorPanel'
import { useUIStore } from './stores/uiStore'
import { useLibraryStore } from './stores/libraryStore'
import { useRatingsStore } from './stores/ratingsStore'
import { useAudioSettingsStore } from './stores/audioSettingsStore'
import { useThemeStore } from './stores/themeStore'
import { useUpdateStore } from './stores/updateStore'
import { useLyricsStore } from './stores/lyricsStore'
import { useSubsonicSettingsStore } from './stores/subsonicSettingsStore'
import { useJellyfinSettingsStore } from './stores/jellyfinSettingsStore'
import { useGraphStore } from './stores/graphStore'
import { useListeningStatsStore } from './stores/listeningStatsStore'
import { usePlayerStore } from './stores/playerStore'
import { usePlaylistStore } from './stores/playlistStore'
import { useKeyboardShortcuts } from './hooks/useKeyboardShortcuts'
import { useMediaSession } from './hooks/useMediaSession'
import { useMiniPlayerBridge } from './hooks/useMiniPlayerBridge'
import { useLyricsPopoutBridge } from './hooks/useLyricsPopoutBridge'
import { useMemoryDiagnosticsBridge } from './hooks/useMemoryDiagnosticsBridge'
import { useCoverArtAccent } from './hooks/useCoverArtAccent'
import { useRuntimeAppIconSync } from './hooks/useRuntimeAppIconSync'
import { useTrayControlsBridge } from './hooks/useTrayControlsBridge'
import { usePointerFocusCleanup } from './hooks/usePointerFocusCleanup'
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
 * should reconcile the application shell.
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

function MiniPlayerBridgeRuntime(): null {
  useMiniPlayerBridge()
  return null
}

function LyricsPopoutBridgeRuntime(): null {
  useLyricsPopoutBridge()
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
      <MiniPlayerBridgeRuntime />
      <LyricsPopoutBridgeRuntime />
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
      replaceActiveView('library')
    }
    if (activeView === 'stats' && !listeningStatsEnabled) {
      replaceActiveView('library')
    }
  }, [activeView, graphEnabled, listeningStatsEnabled, replaceActiveView])

  return null
}

function App() {

  const showQueue = useUIStore((s) => s.showQueue)
  const showInfoSidebar = useUIStore((s) => s.showInfoSidebar)
  const isFullscreen = useUIStore((s) => s.isFullscreen)
  const uiScalePercent = useUIStore((s) => s.uiScalePercent)
  const queuePresence = usePresence(showQueue)
  const infoSidebarPresence = usePresence(showInfoSidebar)
  const fullscreenPresence = usePresence(isFullscreen, 180)

  const appStyle = useMemo(() => {
    const uiScale = uiScalePercent / 100
    return {
      '--ui-scale': String(uiScale),
      '--ui-scale-size': `${100 / uiScale}%`,
    } as CSSProperties
  }, [uiScalePercent])

  // Native traffic lights don't follow the CSS scale, so main re-centers them in the title bar.
  useEffect(() => {
    if (window.electronAPI?.platform !== 'darwin') return
    window.electronAPI.setUIScale?.(uiScalePercent / 100)
  }, [uiScalePercent])

  useEffect(() => {
    let sessionPersistenceCleanup: (() => void) | null = null
    let associatedOpenReady = false
    let didUnmount = false
    const sessionSnapshot = readSessionSnapshot()

    useThemeStore.getState().initFromSaved()
    useAudioSettingsStore.getState().initFromSaved()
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
      <div className="app">
        <TitleBar />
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
        <CollectionQueueContextMenu />
        <TrackDragRuntime />
        {fullscreenPresence.shouldRender && <FullscreenMode presencePhase={fullscreenPresence.phase} />}
      </div>
    </div>
  )
}

export default App
