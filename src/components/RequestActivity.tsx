import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight, Disc3, Download, Music2, Trash2, X } from "lucide-react";
import type { MusicReqJob } from "../types";
import { formatDuration } from "../utils";

const labels: Record<MusicReqJob["status"], string> = {
  queued: "En espera", searching: "Buscando", downloading: "Descargando",
  tagging: "Preparando", done: "Importado", error: "No se pudo descargar",
};
const order = { downloading: 0, tagging: 1, searching: 2, queued: 3, error: 4, done: 5 };
const active = (job: MusicReqJob) => order[job.status] < order.error;

export function RequestProgress({ job }: { job: MusicReqJob }) {
  const percent = Math.round(Math.min(100, Math.max(0, job.progress || 0)));
  const format = new Intl.NumberFormat("es-CL", { maximumFractionDigits: 2 });
  return (
    <div className="mt-1.5 text-xs text-white/60">
      <div className="flex flex-wrap justify-between gap-x-3 gap-y-1 tabular-nums">
        <span className={job.status === "error" ? "text-rose-300" : "text-[rgb(var(--accent-rgb))]"}>
          {labels[job.status] ?? "Solicitado"}{job.status === "downloading" && ` · ${percent}%`}
        </span>
        {job.status === "downloading" && (
          <span className="flex gap-2">
            {job.speedBytesSec > 0 && <span>{format.format(job.speedBytesSec / 1_000_000)} MB/s</span>}
            {typeof job.etaSec === "number" && job.etaSec > 0 && <span>~{formatDuration(job.etaSec)} restantes</span>}
          </span>
        )}
      </div>
      {job.status === "downloading" && (
        <progress aria-label={`Progreso de ${job.title}`} max={100} value={percent}
          className="mt-1.5 block h-1.5 w-full accent-[rgb(var(--accent-rgb))]" />
      )}
    </div>
  );
}

function RequestTitle({ job }: { job: MusicReqJob }) {
  const Icon = job.type === "album" ? Disc3 : job.type === "track" ? Music2 : Download;
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2.5">
      <span className="grid h-9 w-9 shrink-0 place-items-center rounded-lg bg-[rgb(var(--accent-rgb)/.13)] text-[rgb(var(--accent-rgb))]">
        <Icon size={17} />
      </span>
      <span className="min-w-0">
        <strong className="block truncate text-sm font-semibold">{job.title}</strong>
        <span className="block truncate text-xs text-white/55">
          {job.type === "album" ? "Álbum · " : job.type === "track" ? "Canción · " : ""}{job.artist}
        </span>
      </span>
    </div>
  );
}

export function RequestStack({ jobs, onOpen }: { jobs: MusicReqJob[]; onOpen: () => void }) {
  const top = [...jobs].sort((a, b) => (order[a.status] ?? 4) - (order[b.status] ?? 4))[0];
  const running = jobs.filter(job => active(job) && job.status !== "queued").length;
  const queued = jobs.filter(job => job.status === "queued").length;
  const count = [running ? `${running} en curso` : "", queued ? `${queued} en espera` : ""].filter(Boolean).join(" · ");
  return (
    <div className="relative isolate mx-1 mb-3 pb-2">
      {jobs.length > 1 && <span aria-hidden className="pointer-events-none absolute inset-x-1.5 bottom-1 top-2 -z-10 rounded-2xl border border-white/10 bg-[#232129]"/>}
      {jobs.length > 2 && <span aria-hidden className="pointer-events-none absolute inset-x-3.5 bottom-0 top-3 -z-20 rounded-2xl border border-white/10 bg-[#1e1c24]"/>}
      <button type="button" aria-label="Ver solicitudes" onClick={onOpen}
        className="w-full rounded-2xl border border-white/10 bg-[#211f27] p-3 text-left transition active:scale-[.99]">
        <span className="mb-2 flex items-center justify-between gap-2">
          <strong className="text-sm font-semibold">Solicitudes</strong>
          <span className="flex items-center gap-1 text-xs text-white/55">
            {count || (jobs.length ? `${jobs.length} pedidos` : "Sin pedidos")} <ChevronRight size={14}/>
          </span>
        </span>
        {top && <><RequestTitle job={top}/><RequestProgress job={top}/></>}
      </button>
    </div>
  );
}

interface SheetProps {
  jobs: MusicReqJob[];
  offline: boolean;
  onRetry: (job: MusicReqJob) => Promise<unknown>;
  onRemove: (id: string) => Promise<void>;
  onFind: (title: string) => void;
  onClose: () => void;
}

export function RequestActivity({ jobs, offline, onRetry, onRemove, onFind, onClose }: SheetProps) {
  const [filter, setFilter] = useState<"all" | "active" | "history">("all");
  const [retrying, setRetrying] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    const escape = (event: KeyboardEvent) => { if (event.key === "Escape") onClose(); };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [onClose]);

  const visible = [...jobs].filter(job => filter === "all" || active(job) === (filter === "active"))
    .sort((a, b) => (order[a.status] ?? 4) - (order[b.status] ?? 4));

  async function retry(job: MusicReqJob) {
    setRetrying(job.jobId);
    setError("");
    try { await onRetry(job); }
    catch (cause) { setError(String(cause)); }
    finally { setRetrying(null); }
  }

  async function remove(id: string) {
    setRemoving(id);
    setError("");
    try { await onRemove(id); setConfirm(null); }
    catch (cause) { setError(String(cause)); }
    finally { setRemoving(null); }
  }

  return (
    <div className="fixed inset-0 z-[65] flex items-end justify-center bg-black/60 backdrop-blur-sm md:items-center md:p-4" onClick={onClose}>
      <section role="dialog" aria-modal="true" aria-label="Solicitudes" onClick={event => event.stopPropagation()}
        className="flex max-h-[85dvh] w-full max-w-md flex-col rounded-t-3xl border border-white/10 bg-[#19181e] md:rounded-3xl">
        <header className="shrink-0 px-5 pt-3">
          <div className="mx-auto mb-2 h-1 w-8 rounded-full bg-white/25 md:hidden"/>
          <div className="flex items-center justify-between">
            <h2 className="text-lg font-semibold">Solicitudes <span className="ml-1 text-xs font-normal text-white/50">{jobs.length}</span></h2>
            <button type="button" onClick={onClose} aria-label="Cerrar solicitudes" className="grid h-11 w-11 place-items-center"><X size={18}/></button>
          </div>
          <div className="mb-3 flex flex-wrap gap-2">
            {([["all", "Todas"], ["active", "Activas"], ["history", "Historial"]] as const).map(([key, label]) => (
              <button key={key} type="button" aria-pressed={filter === key} onClick={() => setFilter(key)}
                className="min-h-9 rounded-full px-3 text-xs text-white/60 aria-pressed:bg-[rgb(var(--accent-rgb)/.16)] aria-pressed:text-[rgb(var(--accent-rgb))]">{label}</button>
            ))}
          </div>
        </header>
        <div className="min-h-0 space-y-2 overflow-y-auto overscroll-contain px-5 pb-[max(1.25rem,env(safe-area-inset-bottom))]">
          {offline && <p role="status" className="text-xs text-amber-200">No se pudo actualizar el progreso.</p>}
          {error && <p role="alert" className="text-xs text-rose-200">{error}</p>}
          {!visible.length && <p className="py-4 text-sm text-white/50">No hay pedidos en este estado.</p>}
          {visible.map(job => (
            <details key={job.jobId} className="group rounded-xl border border-white/[.08] bg-white/[.04] px-3 py-2">
              <summary className="cursor-pointer list-none [&::-webkit-details-marker]:hidden">
                <div className="flex items-center gap-2"><RequestTitle job={job}/><ChevronDown size={15} className="shrink-0 text-white/55 group-open:rotate-180"/></div>
                <RequestProgress job={job}/>
              </summary>
              <div className="mt-2 space-y-1.5 pb-1 text-xs text-white/60">
                {job.type === "album" && job.trackCount != null && (
                  <p>{job.tracksDone != null ? `${job.tracksDone} de ` : ""}{job.trackCount} pistas</p>
                )}
                {job.status === "error" && (
                  <>
                    {job.errorMsg && <p className="break-words text-rose-200">{job.errorMsg}</p>}
                    <button type="button" disabled={retrying !== null} onClick={() => void retry(job)}
                      className="min-h-9 rounded-lg bg-white/10 px-3 disabled:opacity-50">
                      {retrying === job.jobId ? "Reintentando…" : "Reintentar"}
                    </button>
                    <button type="button" onClick={() => onFind(job.title)} className="ml-2 min-h-9 px-2">Buscar título</button>
                  </>
                )}
                {job.status === "done" && (
                  <button type="button" onClick={() => onFind(job.title)} className="min-h-9 rounded-lg bg-white/10 px-3">Buscar en biblioteca</button>
                )}
                {confirm === job.jobId ? (
                  <div className="flex flex-wrap items-center gap-2 pt-2">
                    <span>{active(job) ? "¿Cancelar este pedido?" : "¿Quitar este pedido del historial?"}</span>
                    <button type="button" disabled={removing !== null} onClick={() => void remove(job.jobId)}
                      className="min-h-9 rounded-lg bg-rose-400/15 px-2.5 text-rose-200">Confirmar</button>
                    <button type="button" disabled={removing !== null} onClick={() => setConfirm(null)} className="min-h-9 px-2">Volver</button>
                  </div>
                ) : (
                  <button type="button" onClick={() => setConfirm(job.jobId)} className="ml-1 inline-flex min-h-9 items-center gap-1.5 px-2 text-rose-200">
                    <Trash2 size={14}/> {active(job) ? "Cancelar pedido" : "Quitar del historial"}
                  </button>
                )}
              </div>
            </details>
          ))}
        </div>
      </section>
    </div>
  );
}
