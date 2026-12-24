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

export function formatTransferRate(bytesPerSecond: number): string {
  const megabytes = bytesPerSecond >= 1_000_000;
  const rate = bytesPerSecond / (megabytes ? 1_000_000 : 1_000);
  return `${new Intl.NumberFormat("es-CL", { maximumFractionDigits: 2 }).format(rate)} ${megabytes ? "MB/s" : "KB/s"}`;
}

export function formatAudioBadge(
  song: Song | null,
  qualityLabel?: string
): { format: string; detail: string } | null {
  if (!song) return null;
  if (qualityLabel && qualityLabel !== "Original") {
    const [fmt, br] = qualityLabel.split(" ");
    return {
      format: fmt.toUpperCase(),
      detail: br ? `${br}kbps` : "",
    };
  }
  const format = (song.suffix || "AUDIO").toUpperCase();
  const parts: string[] = [];
  if (song.bitDepth && song.bitDepth >= 16) {
    parts.push(`${song.bitDepth}b`);
  }
  if (song.samplingRate && song.samplingRate > 0) {
    const khz = song.samplingRate / 1000;
    parts.push(`${Number.isInteger(khz) ? khz : khz.toFixed(1)}kHz`);
  } else if (song.bitRate && song.bitRate > 0) {
    parts.push(`${song.bitRate}kbps`);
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

export function formatEta(seconds: number | null | undefined): string | null {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return null;
  }
  const s = Math.round(seconds);
  if (s < 60) return `~${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  if (m < 60) return rem > 0 ? `~${m}m ${rem}s` : `~${m}m`;
  const h = Math.floor(m / 60);
  const rm = m % 60;
  return rm > 0 ? `~${h}h ${rm}m` : `~${h}h`;
}
