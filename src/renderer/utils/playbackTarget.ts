import type { PlaybackSourceContext } from '../../types/playbackSource'
import { playbackSourceKey } from '../../shared/playback/playbackSources'

export interface PlaybackTargetContext {
  currentSource: PlaybackSourceContext | null
  currentTrackPath: string | null
}

export function isPlaybackTargetActive(target: PlaybackSourceContext, context: PlaybackTargetContext): boolean {
  if (target.type === 'track') return target.trackPath === context.currentTrackPath
  return context.currentSource !== null && playbackSourceKey(target) === playbackSourceKey(context.currentSource)
}

/** Resolve before fetching a new collection so resuming never replaces the queue. */
export async function activatePlaybackTarget(
  target: PlaybackSourceContext,
  context: PlaybackTargetContext,
  actions: { toggle: () => Promise<void>; start: () => Promise<void> }
): Promise<void> {
  if (isPlaybackTargetActive(target, context)) await actions.toggle()
  else await actions.start()
}
