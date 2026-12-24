import { useEffect, useRef, useState, type PointerEvent, type WheelEvent } from "react";
import {
  Check,
  Heart,
  ListMusic,
  Loader2,
  Mic2,
  MonitorSpeaker,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import type { PlaybackState, RepeatMode, Song, StreamingQuality } from "../types";
import { formatAudioBadge, formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

const QUALITY_OPTIONS: {
  value: StreamingQuality;
  label: string;
  desc: string;
}[] = [
  { value: "original", label: "Original", desc: "FLAC / sin transcodificar" },
  { value: "mp3_320", label: "MP3 320", desc: "Alta calidad" },
  { value: "mp3_192", label: "MP3 192", desc: "Equilibrado (Tailscale)" },
  { value: "opus_160", label: "MP3 128", desc: "Ahorro de datos · universal" },
];

interface PlayerBarProps {
  remote?: boolean;
  playback: PlaybackState;
  showLyrics: boolean;
  showQueue: boolean;
  currentQuality: StreamingQuality;
  onSelectQuality: (quality: StreamingQuality, applyNow: boolean) => void;
  onTogglePause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onSeek: (secs: number) => void;
  onVolume: (vol: number) => void;
  onToggleShuffle: () => void;
  onCycleRepeat: (next: RepeatMode) => void;
  onToggleStar: (song: Song) => void;
  onToggleLyrics: () => void;
  onToggleQueue?: () => void;
  onAccent: (rgb: string) => void;
  onOpenAlbum: (albumId: string) => void;
  onOpenArtist: (artistId: string) => void;
  onOpenMobileNowPlaying?: () => void;
  onOpenConnect?: () => void;
}

export function PlayerBar({
  remote = false,
  playback,
  showLyrics,
  showQueue,
  currentQuality,
  onSelectQuality,
  onTogglePause,
  onNext,
  onPrev,
  onSeek,
  onVolume,
  onToggleShuffle,
  onCycleRepeat,
  onToggleStar,
  onToggleLyrics,
  onToggleQueue,
  onAccent,
  onOpenAlbum,
  onOpenArtist,
  onOpenMobileNowPlaying,
  onOpenConnect,
}: PlayerBarProps) {
  const song = playback.currentSong;
  const barRef = useRef<HTMLDivElement | null>(null);
  const [swipeOffsetX, setSwipeOffsetX] = useState(0);
  const [swipeAnimating, setSwipeAnimating] = useState(false);
  const touchStartRef = useRef<{ x: number; y: number } | null>(null);
  const qualityMenuRef = useRef<HTMLDivElement | null>(null);
  const pendingSeekRef = useRef<{ target: number; until: number } | null>(null);
  const [seeking, setSeeking] = useState(false);
  const [draftPos, setDraftPos] = useState(0);
  const [mutedPrev, setMutedPrev] = useState(0.8);
  const [qualityOpen, setQualityOpen] = useState(false);
  const [applyNow, setApplyNow] = useState(false);

  const duration = playback.durationSecs > 0 ? playback.durationSecs : song?.duration || 0;
  const pendingSeek = pendingSeekRef.current;
  const holdPending =
    !seeking &&
    pendingSeek !== null &&
    Date.now() < pendingSeek.until &&
    Math.abs(playback.positionSecs - pendingSeek.target) > 1.5;

  const displayedPos = seeking
    ? draftPos
    : holdPending
      ? pendingSeek.target
      : playback.positionSecs;
  const progressPct = duration > 0 ? Math.min(100, Math.max(0, (displayedPos / duration) * 100)) : 0;
  const badge = formatAudioBadge(song, playback.qualityLabel);

  useEffect(() => {
    const p = pendingSeekRef.current;
    if (p && (Date.now() >= p.until || Math.abs(playback.positionSecs - p.target) <= 1.5)) {
      pendingSeekRef.current = null;
    }
    if (!seeking && !pendingSeekRef.current) {
      setDraftPos(playback.positionSecs);
    }
  }, [playback.positionSecs, seeking]);

  useEffect(() => {
    if (!qualityOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setQualityOpen(false);
    };
    const onClickOutside = (e: MouseEvent) => {
      if (
        qualityMenuRef.current &&
        !qualityMenuRef.current.contains(e.target as Node)
      ) {
        setQualityOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onClickOutside);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onClickOutside);
    };
  }, [qualityOpen]);

  const nextRepeat: RepeatMode =
    playback.repeat === "off"
      ? "all"
      : playback.repeat === "all"
        ? "one"
        : "off";

  function handleMuteToggle() {
    if (playback.volume > 0.001) {
      setMutedPrev(playback.volume);
      onVolume(0);
    } else {
      onVolume(mutedPrev > 0.05 ? mutedPrev : 0.8);
    }
  }

  function handleVolumeWheel(e: WheelEvent<HTMLDivElement>) {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 0.04 : -0.04;
    const next = Math.min(1, Math.max(0, playback.volume + delta));
    onVolume(Number(next.toFixed(2)));
  }

  function calcSeekSeconds(clientX: number): number {
    const el = barRef.current;
    if (!el || duration <= 0) return 0;
    const rect = el.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return ratio * duration;
  }

  function handleSeekPointerDown(e: PointerEvent<HTMLDivElement>) {
    if (!song || duration <= 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    pendingSeekRef.current = null;
    setSeeking(true);
    setDraftPos(calcSeekSeconds(e.clientX));
  }

  function handleSeekPointerMove(e: PointerEvent<HTMLDivElement>) {
    if (!seeking || !song) return;
    e.preventDefault();
    setDraftPos(calcSeekSeconds(e.clientX));
  }

  function handleSeekPointerUp(e: PointerEvent<HTMLDivElement>) {
    if (!seeking || !song) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const target = calcSeekSeconds(e.clientX);
    pendingSeekRef.current = { target, until: Date.now() + 650 };
    setSeeking(false);
    setDraftPos(target);
    onSeek(target);
  }

  return (
    <footer className="tinta-dock relative z-30 flex h-[64px] md:h-[80px] shrink-0 items-center justify-between gap-2 md:gap-4 border-t border-white/[0.06] bg-[#111117]/92 px-3 md:px-4 backdrop-blur-2xl">
      {/* Subtle accent tint along top edge (also serves as mobile progress bar) */}
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-[1px] opacity-40 transition-colors duration-700"
        style={{
          background: `linear-gradient(90deg, transparent, rgba(var(--accent-rgb), 0.7), transparent)`,
        }}
      />
      {song && (
        <div className="md:hidden pointer-events-none absolute inset-x-0 top-0 h-[2px] bg-white/10">
          <div
            className="h-full origin-left"
            style={{
              transform: `scaleX(${progressPct / 100})`,
              backgroundColor: "rgb(var(--accent-rgb))",
            }}
          />
        </div>
      )}

      {/* Mobile Mini-Player (< 768px) */}
      <div
        className="tinta-mini flex md:hidden w-full items-center gap-1.5 overflow-hidden rounded-2xl bg-[rgb(var(--accent-rgb)/.10)] px-1.5 py-1"
        onTouchStart={(e) => {
          const t = e.touches[0];
          if (!t) return;
          setSwipeAnimating(false);
          touchStartRef.current = { x: t.clientX, y: t.clientY };
        }}
        onTouchMove={(e) => {
          const start = touchStartRef.current;
          const t = e.touches[0];
          if (!start || !t) return;
          const dx = t.clientX - start.x;
          const dy = t.clientY - start.y;
          if (Math.abs(dx) > Math.abs(dy)) {
            setSwipeOffsetX(Math.max(-90, Math.min(90, dx)));
          }
        }}
        onTouchEnd={(e) => {
          const start = touchStartRef.current;
          touchStartRef.current = null;
          const t = e.changedTouches[0];
          if (!start || !t) {
            setSwipeAnimating(true);
            setSwipeOffsetX(0);
            return;
          }
          const dx = t.clientX - start.x;
          const dy = t.clientY - start.y;
          setSwipeAnimating(true);
          if (dy < -45 && Math.abs(dy) > Math.abs(dx) && song && onOpenMobileNowPlaying) {
            setSwipeOffsetX(0);
            onOpenMobileNowPlaying();
          } else if (Math.abs(dx) > 55 && Math.abs(dx) > Math.abs(dy)) {
            setSwipeOffsetX(dx < 0 ? -110 : 110);
            window.setTimeout(() => {
              if (dx < 0) onNext();
              else onPrev();
              setSwipeAnimating(false);
              setSwipeOffsetX(0);
            }, 140);
          } else {
            setSwipeOffsetX(0);
          }
        }}
      >
        <button
          type="button"
          onClick={() =>
            song && (onOpenMobileNowPlaying ? onOpenMobileNowPlaying() : onToggleLyrics())
          }
          className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
          style={{
            transform: `translate3d(${swipeOffsetX}px, 0, 0)`,
            opacity: Math.max(0.35, 1 - Math.abs(swipeOffsetX) / 140),
            transition: swipeAnimating ? "transform 160ms ease-out, opacity 160ms ease-out" : "none",
          }}
        >
          <CoverArt
            coverId={song?.coverArt}
            alt={song?.title || "Sin reproducción"}
            size={96}
            rounded="rounded-lg"
            onAccent={onAccent}
            className="h-10 w-10 shrink-0 shadow-md ring-1 ring-white/[0.08]"
          />
          <div className="min-w-0 flex-1">
            {song ? (
              <>
                <div className="truncate text-[13px] font-semibold text-white">
                  {song.title}
                </div>
                <div className="flex min-w-0 items-center gap-1.5">
                  <span className="truncate text-[11px] text-white/55">{song.artist}</span>
                  {badge && !remote && (
                    <span className="shrink-0 rounded bg-[rgb(var(--accent-rgb)/.16)] px-1 text-[9px] font-bold text-[rgb(var(--accent-rgb))]">
                      {badge.format}{playback.qualityLabel.startsWith("MP3 ") ? " " + playback.qualityLabel.slice(4) : ""}
                    </span>
                  )}
                </div>
              </>
            ) : (
              <div className="text-xs text-white/35">Nada reproduciéndose</div>
            )}
          </div>
        </button>

        {onOpenConnect && <button aria-label="Pulse Connect" className="p-2 text-white/70" onClick={onOpenConnect}>
          <MonitorSpeaker className="h-5 w-5"/>
        </button>}
        <button
          type="button"
          onClick={onTogglePause}
          disabled={!song && playback.queue.length === 0}
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-white text-[#0B0B0F] shadow-md disabled:opacity-40"
        >
          {playback.isLoading ? (
            <Loader2 className="h-4 w-4 animate-spin" />
          ) : playback.isPlaying ? (
            <Pause className="h-4 w-4 fill-current" />
          ) : (
            <Play className="h-4 w-4 fill-current ml-0.5" />
          )}
        </button>

        <button
          type="button"
          onClick={onNext}
          disabled={!song}
          className="hidden p-1.5 text-white/75 disabled:opacity-30"
        >
          <SkipForward className="h-[18px] w-[18px] fill-current" />
        </button>
      </div>

      {/* Left (desktop): Now Playing + Confirmed Audio Quality Badge */}
      <div className="hidden md:flex w-[30%] min-w-[220px] items-center gap-3">
        <button
          type="button"
          onClick={() => song?.albumId && onOpenAlbum(song.albumId)}
          disabled={!song?.albumId}
          title={song?.album ? `Ir al álbum: ${song.album}` : undefined}
          className={`shrink-0 rounded-lg focus:outline-none ${
            song?.albumId ? "cursor-pointer transition hover:opacity-90 active:scale-95" : "cursor-default"
          }`}
        >
          <CoverArt
            coverId={song?.coverArt}
            alt={song?.title || "Sin reproducción"}
            size={96}
            rounded="rounded-lg"
            onAccent={onAccent}
            className="h-12 w-12 shrink-0 shadow-md ring-1 ring-white/[0.08]"
          />
        </button>
        <div className="min-w-0 flex-1">
          {song ? (
            <>
              <div className="flex items-center gap-2 min-w-0">
                <button
                  type="button"
                  onClick={() => song.albumId && onOpenAlbum(song.albumId)}
                  disabled={!song.albumId}
                  title={song.album ? `Ir al álbum: ${song.album}` : song.title}
                  className={`min-w-0 truncate text-left text-[13px] font-semibold text-white ${
                    song.albumId ? "cursor-pointer hover:underline" : "cursor-default"
                  }`}
                >
                  {song.title}
                </button>
                {badge && (
                  <div ref={qualityMenuRef} className="relative shrink-0">
                    <button
                      type="button"
                      onClick={() => setQualityOpen((p) => !p)}
                      title={`Calidad: ${badge.format} ${badge.detail} (clic para cambiar)`.trim()}
                      className="inline-flex items-center gap-1 rounded border border-white/[0.12] bg-white/[0.06] px-1.5 py-[1px] text-[9.5px] font-semibold tracking-wide text-white/85 tabular-nums transition hover:border-white/25 hover:bg-white/[0.12]"
                    >
                      <span style={{ color: "rgb(var(--accent-rgb))" }}>
                        {badge.format}
                      </span>
                      {badge.detail && (
                        <span className="text-white/55 font-medium">
                          {badge.detail}
                        </span>
                      )}
                    </button>

                    {qualityOpen && (
                      <div className="absolute bottom-[calc(100%+12px)] left-0 z-50 w-[236px] rounded-xl border border-white/[0.11] bg-[#16161F]/95 p-2 shadow-[0_18px_48px_-10px_rgba(0,0,0,0.85)] backdrop-blur-2xl animate-fade-in">
                        <div className="px-2 pb-1.5 pt-0.5 text-[10.5px] font-semibold uppercase tracking-wider text-white/40">
                          Calidad de audio
                        </div>
                        <div className="space-y-0.5">
                          {QUALITY_OPTIONS.map((opt) => {
                            const selected = currentQuality === opt.value;
                            return (
                              <button
                                key={opt.value}
                                type="button"
                                onClick={() => {
                                  onSelectQuality(opt.value, applyNow);
                                  setQualityOpen(false);
                                }}
                                className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition ${
                                  selected
                                    ? "bg-white/[0.1] text-white"
                                    : "text-white/75 hover:bg-white/[0.06] hover:text-white"
                                }`}
                              >
                                <div className="min-w-0">
                                  <div className="text-xs font-semibold leading-tight">
                                    {opt.label}
                                  </div>
                                  <div className="text-[10.5px] text-white/40">
                                    {opt.desc}
                                  </div>
                                </div>
                                {selected && (
                                  <Check
                                    className="h-3.5 w-3.5 shrink-0"
                                    style={{ color: "rgb(var(--accent-rgb))" }}
                                  />
                                )}
                              </button>
                            );
                          })}
                        </div>

                        <div className="my-1.5 border-t border-white/[0.08]" />

                        <label className="flex cursor-pointer items-center justify-between rounded-lg px-2 py-1.5 transition hover:bg-white/[0.05]">
                          <div>
                            <div className="text-[11.5px] font-medium text-white/85">
                              Aplicar ahora
                            </div>
                            <div className="text-[10px] text-white/40">
                              {applyNow
                                ? "Recarga en el segundo actual"
                                : "Desde la siguiente canción"}
                            </div>
                          </div>
                          <input
                            type="checkbox"
                            checked={applyNow}
                            onChange={(e) => setApplyNow(e.target.checked)}
                            className="h-3.5 w-3.5 accent-violet-500"
                          />
                        </label>
                      </div>
                    )}
                  </div>
                )}
              </div>
              <button
                type="button"
                onClick={() => song.artistId && onOpenArtist(song.artistId)}
                disabled={!song.artistId}
                title={song.artistId ? `Ir al artista: ${song.artist}` : song.artist}
                className={`block max-w-full truncate text-left text-[11.5px] text-white/50 ${
                  song.artistId ? "cursor-pointer hover:text-white/80 hover:underline" : "cursor-default"
                }`}
              >
                {song.artist}
              </button>
            </>
          ) : (
            <div className="text-xs text-white/35">Nada reproduciéndose</div>
          )}
        </div>
        {song && (
          <button
            onClick={() => onToggleStar(song)}
            className={`rounded-lg p-1.5 transition shrink-0 ${
              song.starred
                ? "text-pink-400"
                : "text-white/35 hover:text-white"
            }`}
            title={song.starred ? "Quitar de favoritos" : "Favorito"}
          >
            <Heart className={`h-4 w-4 ${song.starred ? "fill-current" : ""}`} />
          </button>
        )}
      </div>

      {/* Center (desktop): Controls & Interactive Pointer Seek Bar */}
      <div className="hidden md:flex max-w-[520px] flex-1 flex-col items-center gap-1.5">
        <div className="flex items-center gap-4">
          <button
            disabled={remote}
            onClick={onToggleShuffle}
            title="Aleatorio"
            className={`transition ${
              playback.shuffle
                ? "text-white"
                : "text-white/40 hover:text-white/80"
            }`}
            style={
              playback.shuffle
                ? { color: "rgb(var(--accent-rgb))" }
                : undefined
            }
          >
            <Shuffle className="h-[15px] w-[15px]" />
          </button>

          <button
            onClick={onPrev}
            disabled={!song}
            title="Anterior"
            className="text-white/75 transition hover:text-white disabled:opacity-30"
          >
            <SkipBack className="h-[18px] w-[18px] fill-current" />
          </button>

          <button
            onClick={onTogglePause}
            disabled={!song && playback.queue.length === 0}
            title={playback.isPlaying ? "Pausar" : "Reproducir"}
            className="flex h-9 w-9 items-center justify-center rounded-full bg-white text-[#0B0B0F] shadow-lg transition hover:scale-105 active:scale-95 disabled:opacity-40"
          >
            {playback.isLoading ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : playback.isPlaying ? (
              <Pause className="h-4 w-4 fill-current" />
            ) : (
              <Play className="h-4 w-4 fill-current ml-0.5" />
            )}
          </button>

          <button
            onClick={onNext}
            disabled={!song}
            title="Siguiente"
            className="text-white/75 transition hover:text-white disabled:opacity-30"
          >
            <SkipForward className="h-[18px] w-[18px] fill-current" />
          </button>

          {onToggleQueue && (
            <button
              disabled={remote}
              onClick={() => onCycleRepeat(nextRepeat)}
              title={`Repetir: ${playback.repeat}`}
              className={`transition ${
                playback.repeat !== "off"
                  ? "text-white"
                  : "text-white/40 hover:text-white/80"
              }`}
              style={
                playback.repeat !== "off"
                  ? { color: "rgb(var(--accent-rgb))" }
                  : undefined
              }
            >
              {playback.repeat === "one" ? (
                <Repeat1 className="h-[15px] w-[15px]" />
              ) : (
                <Repeat className="h-[15px] w-[15px]" />
              )}
            </button>
          )}
        </div>

        <div className="flex w-full items-center gap-2.5">
          <span className="w-9 text-right text-[10.5px] tabular-nums text-white/45">
            {formatDuration(displayedPos)}
          </span>
          <div
            ref={barRef}
            onPointerDown={handleSeekPointerDown}
            onPointerMove={handleSeekPointerMove}
            onPointerUp={handleSeekPointerUp}
            onPointerCancel={() => setSeeking(false)}
            className={`group relative flex h-4 flex-1 items-center touch-none ${
              song ? "cursor-pointer" : "cursor-default"
            }`}
            role="slider"
            aria-label="Progreso de reproducción"
            aria-valuemin={0}
            aria-valuemax={Math.floor(duration)}
            aria-valuenow={Math.floor(displayedPos)}
          >
            <div className="relative h-[4px] w-full overflow-hidden rounded-full bg-white/15 group-hover:h-[5px] transition-[height]">
              <div
                className="h-full w-full origin-left rounded-full will-change-transform"
                style={{
                  transform: `scaleX(${progressPct / 100})`,
                  backgroundColor: song
                    ? "rgb(var(--accent-rgb))"
                    : "rgba(255,255,255,0.4)",
                }}
              />
            </div>
            {song && (
              <div
                className={`pointer-events-none absolute top-1/2 h-3 w-3 rounded-full bg-white shadow-[0_2px_8px_rgba(0,0,0,0.55)] ${
                  seeking
                    ? "opacity-100"
                    : "opacity-0 group-hover:opacity-100 transition-opacity"
                }`}
                style={{
                  left: `${progressPct}%`,
                  transform: seeking
                    ? "translate3d(-50%, -50%, 0) scale(1.12)"
                    : "translate3d(-50%, -50%, 0) scale(1)",
                }}
              />
            )}
          </div>
          <span className="w-9 text-[10.5px] tabular-nums text-white/45">
            {formatDuration(duration)}
          </span>
        </div>
      </div>

      {/* Right (desktop): Lyrics, Queue, Volume (with mouse-wheel support) */}
      <div className="hidden md:flex w-[26%] min-w-[180px] items-center justify-end gap-2">
        <button
          onClick={onToggleLyrics}
          title="Letras"
          className={`rounded-lg p-1.5 transition ${
            showLyrics
              ? "bg-white/15 text-white"
              : "text-white/45 hover:bg-white/[0.07] hover:text-white"
          }`}
          style={showLyrics ? { color: "rgb(var(--accent-rgb))" } : undefined}
        >
          <Mic2 className="h-4 w-4" />
        </button>

        <button
          disabled={remote}
            onClick={onToggleQueue}
          title="Cola de reproducción"
          className={`rounded-lg p-1.5 transition ${
            showQueue
              ? "bg-white/15 text-white"
              : "text-white/45 hover:bg-white/[0.07] hover:text-white"
          }`}
          style={showQueue ? { color: "rgb(var(--accent-rgb))" } : undefined}
        >
          <ListMusic className="h-4 w-4" />
        </button>

        {onOpenConnect && (
          <button
            onClick={onOpenConnect}
            title="Pulse Connect (dispositivos)"
            className="rounded-lg p-1.5 text-white/45 transition hover:bg-white/[0.07] hover:text-white"
          >
            <MonitorSpeaker className="h-4 w-4" />
          </button>
        )}

        <div
          onWheel={handleVolumeWheel}
          className="flex items-center gap-1.5 pl-1 py-2"
          title={`Volumen: ${Math.round(playback.volume * 100)}% (usa la rueda del ratón)`}
        >
          <button
            onClick={handleMuteToggle}
            className="text-white/50 transition hover:text-white"
            title="Silenciar"
          >
            {playback.volume <= 0.001 ? (
              <VolumeX className="h-4 w-4" />
            ) : (
              <Volume2 className="h-4 w-4" />
            )}
          </button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            value={playback.volume}
            onChange={(e) => onVolume(Number(e.target.value))}
            className="pulse-slider w-20"
            aria-label="Volumen"
          />
        </div>
      </div>
    </footer>
  );
}
