import { PlaybackGlyph, playbackControlLabel, type PlaybackControlState } from './PlaybackGlyph'

export default function LibraryCardPlaybackControl({ title, state, onPlay, className = '' }: {
  title: string
  state: PlaybackControlState
  onPlay: () => void
  className?: string
}) {
  const label = playbackControlLabel(title, state)
  return (
    <button
      type="button"
      className={`library-card-playback home-playback-control ${className}`}
      // Native disabled drops keyboard focus during an async playback request.
      aria-disabled={state.disabled}
      tabIndex={state.disabled ? -1 : 0}
      aria-label={label}
      aria-busy={state.pending}
      title={label}
      onClick={() => { if (!state.disabled) onPlay() }}
    >
      <PlaybackGlyph state={state} />
    </button>
  )
}
