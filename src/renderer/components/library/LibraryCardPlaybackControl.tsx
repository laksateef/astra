import { HomePlaybackGlyph, homePlaybackLabel, type HomePlaybackControlState } from '../home/HomePlaybackControl'

export default function LibraryCardPlaybackControl({ title, state, onPlay, className = '' }: {
  title: string
  state: HomePlaybackControlState
  onPlay: () => void
  className?: string
}) {
  const label = homePlaybackLabel(title, state)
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
      <HomePlaybackGlyph state={state} />
    </button>
  )
}
