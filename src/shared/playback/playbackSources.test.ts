import assert from 'node:assert/strict'
import test from 'node:test'
import { normalizePlaybackSourceContext, playbackSourceKey, resolveCurrentPlaybackSource } from './playbackSources.ts'

test('source identities distinguish explicit tracks and collections and normalize artist, genre, and year keys', () => {
  assert.equal(playbackSourceKey({ type: 'artist', artist: '  REOL ' }), playbackSourceKey({ type: 'artist', artist: 'Reol' }))
  assert.equal(playbackSourceKey({ type: 'genre', genre: ' Electronic ' }), 'genre:electronic')
  assert.equal(playbackSourceKey({ type: 'year', year: 'unknown' }), 'year:unknown')
  assert.notEqual(playbackSourceKey({ type: 'track', trackPath: '/music/single.flac' }), playbackSourceKey({ type: 'album', album: 'single' }))
  for (const invalid of [null, {}, { type: 'playlist', playlistId: 0 }, { type: 'playlist', playlistId: -2 }, { type: 'year', year: Infinity }, { type: 'track', trackPath: '' }]) {
    assert.equal(normalizePlaybackSourceContext(invalid), null)
  }
  assert.deepEqual(normalizePlaybackSourceContext({ type: 'playlist', playlistId: -1 }), { type: 'playlist', playlistId: -1 })
})

test('the actual item owns attribution during manual interruptions and automatic continuation', () => {
  const source = { type: 'playlist', playlistId: 4 } as const
  const queueItems = [
    { queueId: 'playlist', entry: { path: '/one' }, sourceContext: source, sourcePlaylistId: 4 },
    { queueId: 'manual', entry: { path: '/two' }, sourceContext: { type: 'track', trackPath: '/two' } as const, sourcePlaylistId: null },
    { queueId: 'automatic', entry: { path: '/three' }, sourceContext: null, sourcePlaylistId: null }
  ]
  const state = { currentTrack: { path: '/one' }, currentQueueItemId: 'playlist', queueItems }
  assert.deepEqual(resolveCurrentPlaybackSource(state), source)
  assert.deepEqual(resolveCurrentPlaybackSource({ ...state, currentQueueItemId: 'manual', currentTrack: { path: '/two' } }), { type: 'track', trackPath: '/two' })
  assert.equal(resolveCurrentPlaybackSource({ ...state, currentQueueItemId: 'automatic', currentTrack: { path: '/three' } }), null)
  assert.equal(resolveCurrentPlaybackSource({ ...state, currentQueueItemId: 'manual' }), null, 'a pending item must not misattribute the old track')
  assert.equal(resolveCurrentPlaybackSource({ ...state, currentTrack: { path: '/one', origin: 'associated-external' } }), null)
  assert.deepEqual(resolveCurrentPlaybackSource({ ...state, currentQueueItemId: null }), { type: 'track', trackPath: '/one' })
})
