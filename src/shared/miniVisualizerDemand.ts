import type { MiniPlayerVisualizerMode } from '../types/miniPlayer'

export function resolveMiniVisualizerDemand(mini: MiniPlayerVisualizerMode, active: boolean) {
  return {
    miniOscilloscope: active && mini === 'oscilloscope',
    miniSpectrum: active && mini === 'spectrum',
  }
}
