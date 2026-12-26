import assert from 'node:assert/strict'
import test from 'node:test'
import { releaseArrayBuffer } from './releaseArrayBuffer.ts'

test('releasing a buffer detaches it and its views', () => {
  const samples = new Float32Array(1024)
  releaseArrayBuffer(samples.buffer)
  assert.equal(samples.buffer.byteLength, 0)
  assert.equal(samples.length, 0)
  assert.doesNotThrow(() => releaseArrayBuffer(samples.buffer))
})

test('releasing shared memory leaves it untouched', () => {
  const shared = new SharedArrayBuffer(16)
  releaseArrayBuffer(shared)
  assert.equal(shared.byteLength, 16)
})
