import { useEffect, useRef, useState } from 'react'
import { usePlayerStore } from '../stores/playerStore'
import { useLibraryStore } from '../stores/libraryStore'
import { resolveOutputDeviceLabel, useAudioSettingsStore } from '../stores/audioSettingsStore'
import { useThemeStore } from '../stores/themeStore'
import { useUIStore } from '../stores/uiStore'
import type {
  MiniPlayerResolvedArtwork,
  MiniPlayerSnapshot
} from '../../types/miniPlayer'
import { selectMiniPlayerTrackArtworkData } from '../../types/miniPlayer'

const SNAPSHOT_THROTTLE_MS = 120
function toSafeTime(value: number): number {
  return Number.isFinite(value) ? Math.max(0, value) : 0
}

function clampSeekTime(time: number, duration: number): number {
  const safeTime = toSafeTime(time)
  const safeDuration = toSafeTime(duration)
  if (safeDuration <= 0) return 0
  return Math.max(0, Math.min(safeDuration, safeTime))
}

export function useMiniPlayerBridge(): void {
  const currentTrack = usePlayerStore((s) => s.currentTrack)
  const playbackState = usePlayerStore((s) => s.playbackState)
  const currentTime = usePlayerStore((s) => s.currentTime)
  const duration = usePlayerStore((s) => s.duration)
  const volume = usePlayerStore((s) => s.volume)
  const isMuted = usePlayerStore((s) => s.isMuted)
  const queueLength = usePlayerStore((s) => s.getResolvedQueueLength())
  const shuffle = usePlayerStore((s) => s.shuffle)
  const repeat = usePlayerStore((s) => s.repeat)
  const timeDisplayMode = useUIStore((s) => s.waveformTimeDisplayMode)

  const favorites = useLibraryStore((s) => s.favorites)
  const getArtwork = useLibraryStore((s) => s.getArtwork)
  const selectedDeviceId = useAudioSettingsStore((s) => s.selectedDeviceId)
  const availableDevices = useAudioSettingsStore((s) => s.availableDevices)
  const accentColor = useThemeStore((s) => s.resolvedTokens.accent)

  const [resolvedArtwork, setResolvedArtwork] = useState<MiniPlayerResolvedArtwork | null>(null)
  const publishTimerRef = useRef<number | null>(null)
  const lastPublishRef = useRef(0)
  const latestPendingRef = useRef<MiniPlayerSnapshot | null>(null)
  const previousTrackIdRef = useRef<string | null>(null)
  const previousPlaybackStateRef = useRef(playbackState)
  const previousTimeDisplayModeRef = useRef(timeDisplayMode)
  const previousArtworkRef = useRef<string | null>(null)
  const previousShuffleRef = useRef(shuffle)
  const previousRepeatRef = useRef(repeat)

  useEffect(() => {
    let isActive = true
    const track = currentTrack

    if (!track) {
      setResolvedArtwork(null)
      return () => {
        isActive = false
      }
    }

    if (track.artworkData) {
      setResolvedArtwork({
        trackPath: track.path,
        dataUrl: track.artworkData
      })
      return () => {
        isActive = false
      }
    }

    if (!track.artworkHash) {
      setResolvedArtwork({
        trackPath: track.path,
        dataUrl: null
      })
      return () => {
        isActive = false
      }
    }

    setResolvedArtwork({
      trackPath: track.path,
      dataUrl: null
    })
    void getArtwork(track.artworkHash, { variant: 'card', format: 'data-url' }).then((url) => {
      if (!isActive) return
      setResolvedArtwork({
        trackPath: track.path,
        dataUrl: url
      })
    })

    return () => {
      isActive = false
    }
  }, [currentTrack, getArtwork])

  useEffect(() => {
    return () => {
      if (publishTimerRef.current !== null) {
        window.clearTimeout(publishTimerRef.current)
        publishTimerRef.current = null
      }
    }
  }, [])

  useEffect(() => {
    const unsubscribe = window.electronAPI.miniPlayer.onCommand((command) => {
      const player = usePlayerStore.getState()
      const library = useLibraryStore.getState()

      switch (command.type) {
        case 'toggleMute':
          player.toggleMute()
          break
        case 'setVolume':
          if (Number.isFinite(command.volume)) player.setVolume(Math.max(0, Math.min(1, command.volume)))
          break
        case 'play':
          void player.play()
          break
        case 'pause':
          player.pause()
          break
        case 'togglePlay':
          void player.togglePlay()
          break
        case 'playNext':
          void player.playNext()
          break
        case 'playPrevious':
          void player.playPrevious()
          break
        case 'toggleTimeDisplayMode':
          useUIStore.getState().toggleWaveformTimeDisplayMode()
          break
        case 'toggleFavoriteCurrent': {
          const currentTrackPath = player.currentTrack?.path
          if (!currentTrackPath) break
          void library.toggleFavorite(currentTrackPath)
          break
        }
        case 'toggleShuffle':
          player.toggleShuffle()
          break
        case 'toggleRepeat':
          player.toggleRepeat()
          break
        case 'seek': {
          const seekTarget = clampSeekTime(command.time, player.duration)
          void player.seek(seekTarget)
          break
        }
        case 'toggleFavorite':
          void library.toggleFavorite(command.trackPath)
          break
      }
    })

    return () => unsubscribe()
  }, [])

  useEffect(() => {
    const outputDeviceLabel = resolveOutputDeviceLabel(selectedDeviceId, availableDevices, {
      defaultRouteFallbackLabel: 'System Default Output',
      selectedFallbackLabel: 'Selected Output'
    }).label

    const isFavorite = currentTrack ? favorites.has(currentTrack.path) : false
    const currentTrackId = currentTrack?.id ?? null
    const effectiveArtworkData = selectMiniPlayerTrackArtworkData(currentTrack, resolvedArtwork)
    const shouldIncludeArtwork = previousTrackIdRef.current !== currentTrackId ||
      previousArtworkRef.current !== effectiveArtworkData
    const shouldForce = shouldIncludeArtwork ||
      previousPlaybackStateRef.current !== playbackState ||
      previousTimeDisplayModeRef.current !== timeDisplayMode ||
      previousShuffleRef.current !== shuffle ||
      previousRepeatRef.current !== repeat

    const snapshot: MiniPlayerSnapshot = {
      playbackState,
      currentTime: toSafeTime(currentTime),
      duration: toSafeTime(duration),
      queueLength,
      shuffle,
      repeat,
      volume,
      isMuted,
      outputDeviceLabel,
      timeDisplayMode,
      accentColor,
      currentTrack: currentTrack
        ? {
            id: currentTrack.id,
            path: currentTrack.path,
            title: currentTrack.title,
            artist: currentTrack.artist,
            artistNames: currentTrack.artistNames,
            album: currentTrack.album,
            albumArtist: currentTrack.albumArtist ?? null,
            albumArtistNames: currentTrack.albumArtistNames,
            artworkHash: currentTrack.artworkHash ?? null,
            artworkData: shouldIncludeArtwork ? effectiveArtworkData : undefined,
            isFavorite,
            duration: currentTrack.duration,
            year: currentTrack.year ?? null,
            genres: currentTrack.genres ?? (currentTrack.genre ? [currentTrack.genre] : []),
            format: currentTrack.format || null,
            sampleRate: currentTrack.sampleRate ?? null,
            bitDepth: currentTrack.bitDepth ?? null,
            channels: currentTrack.channels ?? null,
          }
        : null
    }

    previousTrackIdRef.current = currentTrackId
    previousPlaybackStateRef.current = playbackState
    previousTimeDisplayModeRef.current = timeDisplayMode
    previousArtworkRef.current = effectiveArtworkData
    previousShuffleRef.current = shuffle
    previousRepeatRef.current = repeat

    latestPendingRef.current = snapshot

    const publishLatest = () => {
      if (!latestPendingRef.current) return
      window.electronAPI.miniPlayer.publishSnapshot(latestPendingRef.current)
      lastPublishRef.current = Date.now()
      latestPendingRef.current = null
    }

    if (shouldForce) {
      if (publishTimerRef.current !== null) {
        window.clearTimeout(publishTimerRef.current)
        publishTimerRef.current = null
      }
      publishLatest()
      return
    }

    const elapsed = Date.now() - lastPublishRef.current
    if (elapsed >= SNAPSHOT_THROTTLE_MS) {
      if (publishTimerRef.current !== null) {
        window.clearTimeout(publishTimerRef.current)
        publishTimerRef.current = null
      }
      publishLatest()
      return
    }

    if (publishTimerRef.current !== null) return
    publishTimerRef.current = window.setTimeout(() => {
      publishTimerRef.current = null
      publishLatest()
    }, SNAPSHOT_THROTTLE_MS - elapsed)
  }, [
    currentTrack,
    playbackState,
    currentTime,
    duration,
    queueLength,
    shuffle,
    repeat,
    volume,
    isMuted,
    timeDisplayMode,
    selectedDeviceId,
    availableDevices,
    favorites,
    resolvedArtwork,
    accentColor
  ])
}
