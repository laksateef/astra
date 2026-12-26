import assert from 'node:assert/strict'
import test from 'node:test'
import type { MiniPlayerSnapshot } from '../../types/miniPlayer.ts'
import { buildTrayMenuModel } from './trayMenu.ts'

function createSnapshot(overrides: Partial<MiniPlayerSnapshot> = {}): MiniPlayerSnapshot {
  return {
    playbackState: 'playing',
    currentTime: 10,
    duration: 180,
    queueLength: 2,
    shuffle: true,
    repeat: 'all',
    outputDeviceLabel: 'Speakers',
    currentTrack: {
      id: 'track-1',
      path: '/music/track.flac',
      title: 'Blue Hour',
      artist: 'Astra',
      album: 'Orbit',
      isFavorite: true,
    },
    timeDisplayMode: 'remaining',
    visualizerLineColor: '#0097ff',
    ...overrides,
  }
}

test('tray menu model reflects active playback and renderer controls', () => {
  const model = buildTrayMenuModel({
    mainWindowVisible: false,
    miniPlayerOpen: true,
    rendererReady: true,
    snapshot: createSnapshot(),
    rendererState: {
      sleepTimerExpiresAtMs: 130_000,
      globalHotkeysSuspended: true,
      configuredGlobalHotkeyCount: 2,
    },
    nowMs: 10_000,
  })

  assert.equal(model.nowPlayingLabel, 'Astra — Blue Hour · Astra')
  assert.equal(model.mainWindowActionLabel, 'Open Astra')
  assert.equal(model.playbackToggleLabel, 'Pause')
  assert.equal(model.favoriteChecked, true)
  assert.equal(model.shuffleChecked, true)
  assert.equal(model.repeatLabel, 'Repeat: All')
  assert.equal(model.sleepTimerLabel, 'Sleep Timer: 2 min')
  assert.equal(model.miniPlayerOpen, true)
  assert.equal(model.hotkeysPaused, true)
  assert.equal(model.hotkeysCanPause, true)
})

test('tray menu model disables renderer actions when playback state is unavailable', () => {
  const model = buildTrayMenuModel({
    mainWindowVisible: true,
    miniPlayerOpen: false,
    rendererReady: false,
    snapshot: null,
    rendererState: {
      sleepTimerExpiresAtMs: null,
      globalHotkeysSuspended: false,
      configuredGlobalHotkeyCount: 0,
    },
    nowMs: 10_000,
  })

  assert.equal(model.nowPlayingLabel, 'Astra — Nothing Playing')
  assert.equal(model.mainWindowActionLabel, 'Hide Astra')
  assert.equal(model.playbackEnabled, false)
  assert.equal(model.sleepTimerCanStart, false)
  assert.equal(model.miniPlayerEnabled, false)
  assert.equal(model.hotkeysCanPause, false)
})

test('tray menu model offers play while paused', () => {
  const model = buildTrayMenuModel({
    mainWindowVisible: true,
    miniPlayerOpen: false,
    rendererReady: true,
    snapshot: createSnapshot({ playbackState: 'paused' }),
    rendererState: {
      sleepTimerExpiresAtMs: null,
      globalHotkeysSuspended: false,
      configuredGlobalHotkeyCount: 1,
    },
    nowMs: 10_000,
  })

  assert.equal(model.playbackToggleLabel, 'Play')
})
