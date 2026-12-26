import assert from 'node:assert/strict'
import test from 'node:test'
import { resolveMiniVisualizerDemand } from './miniVisualizerDemand.ts'

test('the mini player demands only the channel it shows', () => {
  assert.deepEqual(resolveMiniVisualizerDemand('spectrum', true), { miniSpectrum: true, miniOscilloscope: false })
  assert.deepEqual(resolveMiniVisualizerDemand('oscilloscope', true), { miniSpectrum: false, miniOscilloscope: true })
})
test('no stream is demanded while paused, disabled, or hidden', () => {
  assert.deepEqual(resolveMiniVisualizerDemand('spectrum', false), { miniSpectrum: false, miniOscilloscope: false })
  assert.deepEqual(resolveMiniVisualizerDemand('off', true), { miniSpectrum: false, miniOscilloscope: false })
})
