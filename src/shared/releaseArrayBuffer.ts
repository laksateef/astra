type TransferableArrayBuffer = ArrayBuffer & { transfer?: (newByteLength?: number) => ArrayBuffer }

/**
 * Frees a large buffer now instead of waiting for a garbage collection, which can be
 * minutes away because the memory sits outside the JavaScript heap. The buffer is
 * detached, so nothing may read it (or any view on it) afterwards.
 */
export function releaseArrayBuffer(buffer: ArrayBufferLike): void {
  if (!(buffer instanceof ArrayBuffer) || buffer.byteLength === 0) return
  try {
    (buffer as TransferableArrayBuffer).transfer?.(0)
  } catch {
    // A buffer that cannot be detached is left to the garbage collector.
  }
}
