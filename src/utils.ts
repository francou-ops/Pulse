import type { Song } from "./types";

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
  const total = Math.floor(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function formatAudioBadge(
  song: Song | null,
  qualityLabel?: string
): { format: string; detail: string } | null {
  if (!song) return null;
  if (qualityLabel && qualityLabel !== "Original") {
    return {
      format: qualityLabel.split(" ")[0].toUpperCase(),
      detail: qualityLabel.split(" ")[1] ? `${qualityLabel.split(" ")[1]} kbps` : "",
    };
  }
  const format = (song.suffix || "AUDIO").toUpperCase();
  const parts: string[] = [];
  if (song.bitDepth && song.bitDepth >= 16) {
    parts.push(`${song.bitDepth}b`);
  }
  if (song.samplingRate && song.samplingRate > 0) {
    const khz = song.samplingRate / 1000;
    parts.push(`${Number.isInteger(khz) ? khz : khz.toFixed(1)} kHz`);
  } else if (song.bitRate && song.bitRate > 0) {
    parts.push(`${song.bitRate} kbps`);
  }
  return { format, detail: parts.join(" · ") };
}

export function totalDurationLabel(songs: Song[]): string {
  const totalSecs = songs.reduce((acc, s) => acc + (s.duration || 0), 0);
  const mins = Math.round(totalSecs / 60);
  if (mins >= 60) {
    const h = Math.floor(mins / 60);
    const m = mins % 60;
    return `${h} h ${m} min`;
  }
  return `${mins} min`;
}
