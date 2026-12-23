import { useEffect } from "react";
import { Disc3, X } from "lucide-react";
import type { Song } from "../types";
import { formatDuration } from "../utils";
import { CoverArt } from "./CoverArt";

interface SongInfoModalProps {
  song: Song;
  onClose: () => void;
}

export function SongInfoModal({ song, onClose }: SongInfoModalProps) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const rows: { label: string; value: string }[] = [
    { label: "Formato", value: (song.suffix || "Desconocido").toUpperCase() },
    {
      label: "Bitrate",
      value: song.bitRate ? `${song.bitRate} kbps` : "—",
    },
    {
      label: "Profundidad",
      value: song.bitDepth ? `${song.bitDepth}-bit` : "—",
    },
    {
      label: "Frecuencia",
      value: song.samplingRate
        ? `${(song.samplingRate / 1000).toFixed(song.samplingRate % 1000 === 0 ? 0 : 1)} kHz`
        : "—",
    },
    { label: "Duración", value: formatDuration(song.duration) },
    { label: "Año", value: song.year ? String(song.year) : "—" },
    { label: "Álbum", value: song.album || "—" },
    { label: "Artista", value: song.artist || "—" },
    { label: "Pista", value: song.track ? String(song.track) : "—" },
  ];

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm animate-fade-in"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-[380px] overflow-hidden rounded-2xl border border-white/10 bg-[#14141B] shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-white/[0.06] px-5 py-3.5">
          <div className="flex items-center gap-2 text-sm font-semibold text-white">
            <Disc3 className="h-4 w-4 text-white/50" />
            Info de audio
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-white/45 transition hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          <div className="flex items-center gap-3.5">
            <CoverArt
              coverId={song.coverArt}
              alt={song.title}
              size={140}
              rounded="rounded-xl"
              className="h-14 w-14 shrink-0 ring-1 ring-white/10"
            />
            <div className="min-w-0">
              <div className="truncate text-sm font-semibold text-white">
                {song.title}
              </div>
              <div className="truncate text-xs text-white/55">{song.artist}</div>
            </div>
          </div>

          <div className="divide-y divide-white/[0.06] rounded-xl border border-white/[0.06] bg-white/[0.02]">
            {rows.map((row) => (
              <div
                key={row.label}
                className="flex items-center justify-between gap-3 px-3.5 py-2 text-xs"
              >
                <span className="text-white/45">{row.label}</span>
                <span className="truncate font-medium text-white/90 tabular-nums">
                  {row.value}
                </span>
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
