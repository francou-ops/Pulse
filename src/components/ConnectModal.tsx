import { useEffect, useState } from "react";
import { Laptop, Pause, Play, RefreshCw, Smartphone, SkipBack, SkipForward, X } from "lucide-react";
import { api } from "../api";

interface ConnectDevice {
  deviceId: string;
  deviceName: string;
  platform: string;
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
}

export function ConnectModal({ currentDeviceId, onClose, onToast }: ConnectModalProps) {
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
    const id = window.setInterval(refresh, 4000);
    return () => window.clearInterval(id);
  }, []);

  async function send(targetDeviceId: string, action: string) {
    try {
      await api.connectSendCommand({ targetDeviceId, action });
      onToast(`Comando "${action}" enviado`);
    } catch (err) {
      onToast(typeof err === "string" ? err : String(err));
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm">
      <div className="w-full max-w-md rounded-2xl border border-white/10 bg-[#12121A] p-5 shadow-2xl">
        <div className="flex items-center justify-between mb-4">
          <h2 className="text-base font-bold text-white">Pulse Connect</h2>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={refresh}
              className="rounded-lg p-1.5 text-white/60 hover:bg-white/10 hover:text-white"
            >
              <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg p-1.5 text-white/60 hover:bg-white/10 hover:text-white"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {devices.length === 0 ? (
          <div className="rounded-xl border border-dashed border-white/10 py-8 text-center text-xs text-white/50">
            No hay otros dispositivos activos en Pulse Connect.
            <div className="mt-1 text-white/35">
              Asegúrate de tener configurada la URL de music-req en Ajustes.
            </div>
          </div>
        ) : (
          <div className="space-y-2.5">
            {devices.map((d) => {
              const isSelf = d.deviceId === currentDeviceId;
              const Icon = d.platform?.toLowerCase().includes("android")
                ? Smartphone
                : Laptop;
              return (
                <div
                  key={d.deviceId}
                  className={`rounded-xl border p-3 ${
                    isSelf
                      ? "border-rose-400/40 bg-rose-500/10"
                      : "border-white/10 bg-white/[0.04]"
                  }`}
                >
                  <div className="flex items-center gap-3">
                    <Icon className="h-5 w-5 shrink-0 text-white/75" />
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-sm font-semibold text-white">
                        {d.deviceName} {isSelf ? "(este dispositivo)" : ""}
                      </div>
                      <div className="truncate text-xs text-white/50">
                        {d.title ? `${d.title} · ${d.artist || ""}` : "En espera"}
                      </div>
                    </div>
                  </div>
                  {!isSelf && (
                    <div className="mt-3 flex items-center justify-end gap-2">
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
