import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import {
  ArrowDownToLine,
  Laptop,
  Pause,
  Play,
  RefreshCw,
  SkipBack,
  SkipForward,
  Smartphone,
  Volume2,
  X,
} from "lucide-react";
import { api } from "../api";
import { formatDuration } from "../utils";

export interface ConnectDevice {
  deviceId: string;
  deviceName: string;
  platform: string;
  songId?: string;
  title?: string;
  artist?: string;
  isPlaying?: boolean;
  positionSec?: number;
  durationSec?: number;
  volume?: number;
}

interface ConnectModalProps {
  currentDeviceId: string;
  onClose: () => void;
  onToast: (msg: string) => void;
  onTransferHere?: (device: ConnectDevice) => void;
}

export function ConnectModal({
  currentDeviceId,
  onClose,
  onToast,
  onTransferHere,
}: ConnectModalProps) {
  const [lan, setLan] = useState<[string,string][]>([]);
  const [busy, setBusy] = useState(false);
  async function local(id?: string, action?: string) {
    setBusy(true);
    try {
      if (id) {
        await invoke("control_lan",{id,action});
        onToast("Comando enviado a "+id);
      } else {
        const found = await invoke<[string,string][]>("discover_lan");
        setLan(found);
        if (!found.length) onToast("No se encontraron receptores en la red local");
      }
    } catch(err) { onToast(String(err)); }
    finally { setBusy(false); }
  }
  const [devices, setDevices] = useState<ConnectDevice[]>([]);
  const [loading, setLoading] = useState(true);

  async function refresh() {
    setLoading(true);
    try {
      const list = await api.connectGetDevices();
      setDevices(list as unknown as ConnectDevice[]);
    } catch {
      setDevices([]);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    refresh();
    const id = window.setInterval(refresh, 3500);
    return () => window.clearInterval(id);
  }, []);

  async function send(
    targetDeviceId: string,
    action: string,
    extra?: { value?: number; songId?: string }
  ) {
    try {
      await api.connectSendCommand({
        targetDeviceId,
        action,
        ...(extra?.value !== undefined ? { value: extra.value } : {}),
        ...(extra?.songId ? { songId: extra.songId } : {}),
      });
      if (action === "play" || action === "pause" || action === "next" || action === "prev") {
        onToast(`Comando "${action}" enviado`);
        window.setTimeout(refresh, 400);
      }
    } catch (err) {
      onToast(typeof err === "string" ? err : String(err));
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        className="max-h-[90dvh] overflow-y-auto w-full max-w-md rounded-2xl border border-white/10 bg-[#12121A] p-5 shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-4 flex items-center justify-between">
          <div>
            <h2 className="text-base font-bold text-white">Pulse Connect</h2>
            <p className="text-[11px] text-white/45">
              Controla la reproducción entre tus dispositivos
            </p>
          </div>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={refresh}
              className="rounded-lg p-1.5 text-white/60 hover:bg-white/10 hover:text-white"
              title="Actualizar dispositivos"
            >
              <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg p-1.5 text-white/60 hover:bg-white/10 hover:text-white"
              title="Cerrar"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <section className="mb-4 space-y-3 border-b border-white/10 pb-4 text-xs">
          <button className="rounded-full bg-white/10 px-4 py-2" disabled={busy} onClick={() => local()}>
            {busy ? "Conectando…" : "Buscar en red local · Chromecast y DLNA"}
          </button>
          {lan.map(([id,name]) => <div key={id}>
            <div className="truncate text-white/70">{name} · {id}</div>
            <div className="mt-2 flex flex-wrap gap-2">
              {Object.entries({Load:"Enviar canción",Play:"Reproducir",Pause:"Pausa",Stop:"Parar"}).map(([action,label]) =>
                <button key={action} className="rounded-lg bg-white/10 p-2" disabled={busy}
                  onClick={() => local(id,action)}>{label}</button>)}
            </div>
          </div>)}
        </section>
        {devices.length === 0 ? (
          <div className="rounded-xl border border-dashed border-white/10 py-8 text-center text-xs text-white/50">
            No hay dispositivos activos en Pulse Connect.
            <div className="mt-1 text-white/35">
              Configura la URL de music-req en Ajustes.
            </div>
          </div>
        ) : (
          <div className="space-y-3">
            {devices.map((d) => {
              const isSelf = d.deviceId === currentDeviceId;
              const Icon = d.platform?.toLowerCase().includes("android")
                ? Smartphone
                : Laptop;
              const dur = d.durationSec || 0;
              const pos = Math.min(d.positionSec || 0, dur || 0);
              const vol = typeof d.volume === "number" ? d.volume : 0.8;

              return (
                <div
                  key={d.deviceId}
                  className={`rounded-xl border p-3.5 ${
                    isSelf
                      ? "border-rose-400/40 bg-rose-500/10"
                      : "border-white/10 bg-white/[0.04]"
                  }`}
                >
                  <div className="flex items-center gap-3">
                    <div
                      className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl ${
                        isSelf ? "bg-rose-500/20 text-rose-300" : "bg-white/10 text-white/75"
                      }`}
                    >
                      <Icon className="h-4.5 w-4.5" />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-sm font-semibold text-white">
                        {d.deviceName}{" "}
                        {isSelf && (
                          <span className="ml-1 text-[10px] font-medium text-rose-300">
                            (este dispositivo)
                          </span>
                        )}
                      </div>
                      <div className="truncate text-xs text-white/55">
                        {d.title ? `${d.title} · ${d.artist || ""}` : "En espera"}
                      </div>
                    </div>
                  </div>

                  {!isSelf && (
                    <div className="mt-3 space-y-2.5 border-t border-white/10 pt-3">
                      {/* Remote seek bar */}
                      {dur > 0 && (
                        <div>
                          <input
                            type="range"
                            min={0}
                            max={dur}
                            step={1}
                            value={pos}
                            onChange={(e) =>
                              send(d.deviceId, "seek", { value: Number(e.target.value) })
                            }
                            className="w-full accent-white"
                          />
                          <div className="flex justify-between text-[10px] text-white/40 tabular-nums">
                            <span>{formatDuration(Math.floor(pos))}</span>
                            <span>{formatDuration(Math.floor(dur))}</span>
                          </div>
                        </div>
                      )}

                      {/* Controls + Volume + Transfer */}
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => send(d.deviceId, "prev")}
                            className="rounded-lg bg-white/10 p-1.5 text-white hover:bg-white/20"
                          >
                            <SkipBack className="h-3.5 w-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={() => send(d.deviceId, d.isPlaying ? "pause" : "play")}
                            className="rounded-lg bg-white p-1.5 text-[#0B0B0F]"
                          >
                            {d.isPlaying ? (
                              <Pause className="h-3.5 w-3.5 fill-current" />
                            ) : (
                              <Play className="h-3.5 w-3.5 fill-current" />
                            )}
                          </button>
                          <button
                            type="button"
                            onClick={() => send(d.deviceId, "next")}
                            className="rounded-lg bg-white/10 p-1.5 text-white hover:bg-white/20"
                          >
                            <SkipForward className="h-3.5 w-3.5" />
                          </button>
                        </div>

                        <div className="flex items-center gap-1.5">
                          <Volume2 className="h-3.5 w-3.5 text-white/50" />
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.05}
                            value={vol}
                            onChange={(e) =>
                              send(d.deviceId, "volume", { value: Number(e.target.value) })
                            }
                            className="w-20 accent-white"
                          />
                        </div>

                        {d.songId && onTransferHere && (
                          <button
                            type="button"
                            onClick={() => {
                              onTransferHere(d);
                              onClose();
                            }}
                            className="flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] font-medium text-white/80 hover:bg-white/15"
                          >
                            <ArrowDownToLine className="h-3 w-3" />
                            Traer aquí
                          </button>
                        )}
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
