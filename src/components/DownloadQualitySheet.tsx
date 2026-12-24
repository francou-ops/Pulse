import { Check, Download, X } from "lucide-react";
import { useState } from "react";
import type { StreamingQuality } from "../types";

const choices: { value: StreamingQuality; label: string }[] = [
  { value: "original", label: "Original" },
  { value: "mp3_320", label: "MP3 320" },
  { value: "mp3_192", label: "MP3 192" },
  { value: "opus_160", label: "MP3 128" },
];

interface Props {
  title: string;
  initialQuality: StreamingQuality;
  onClose: () => void;
  onConfirm: (quality: StreamingQuality) => void;
}

export function DownloadQualitySheet({ title, initialQuality, onClose, onConfirm }: Props) {
  const [quality, setQuality] = useState(initialQuality);
  return (
    <div className="fixed inset-0 z-[65] flex items-end justify-center bg-black/60 backdrop-blur-sm md:items-center md:px-4" onClick={onClose}>
      <section role="dialog" aria-modal="true" aria-label="Calidad de descarga"
        onClick={event => event.stopPropagation()}
        className="w-full max-w-sm rounded-t-3xl border border-white/10 bg-[#1a191e] px-5 pt-4 pb-[max(1.25rem,env(safe-area-inset-bottom))] md:rounded-3xl">
        <div className="mx-auto mb-3 h-1 w-8 rounded-full bg-white/25 md:hidden" />
        <div className="mb-3 flex items-center justify-between gap-3">
          <div className="min-w-0">
            <h2 className="text-lg font-semibold">Calidad de descarga</h2>
            <p className="truncate text-sm text-white/55">{title}</p>
          </div>
          <button type="button" className="grid h-11 w-11 shrink-0 place-items-center rounded-full text-white/70"
            aria-label="Cerrar calidad de descarga" onClick={onClose}><X size={18}/></button>
        </div>
        <div className="space-y-1">
          {choices.map(choice => (
            <button key={choice.value} type="button" aria-pressed={quality === choice.value}
              onClick={() => setQuality(choice.value)}
              className="flex min-h-11 w-full items-center justify-between rounded-xl px-3 text-sm aria-pressed:bg-[rgb(var(--accent-rgb)/.15)] aria-pressed:text-[rgb(var(--accent-rgb))]">
              {choice.label}{quality === choice.value && <Check size={16}/>}
            </button>
          ))}
        </div>
        <button type="button" onClick={() => onConfirm(quality)}
          className="mt-4 flex min-h-11 w-full items-center justify-center gap-2 rounded-full bg-[rgb(var(--accent-rgb))] text-sm font-semibold text-[#151418]">
          <Download size={16}/> Descargar
        </button>
      </section>
    </div>
  );
}
