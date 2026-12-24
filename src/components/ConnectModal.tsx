import { invoke } from "@tauri-apps/api/core";
import { Check, Laptop, Loader2, Pause, Play, Radio, RefreshCw, SkipBack, SkipForward, Smartphone, Tv, Volume2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../api";

export interface ConnectDevice {
  deviceId: string;
  deviceName: string;
  platform: string;
  songId?: string;
  title?: string;
  artist?: string;
  album?: string;
  coverArt?: string;
  volume?: number;
  isPlaying?: boolean;
  positionSec?: number;
  updatedAt?: number;
  durationSec?: number;
}

export function currentPosition(device: ConnectDevice, now = Date.now()) {
  const elapsed = device.isPlaying && device.updatedAt
    ? Math.min(8, Math.max(0, (now - device.updatedAt) / 1000))
    : 0;
  return Math.min(device.durationSec || Infinity, (device.positionSec ?? 0) + elapsed);
}

interface Props {
  self: ConnectDevice;
  output: ConnectDevice | null;
  relayConfigured: boolean;
  onSelect: (device: ConnectDevice) => Promise<void>;
  onBringHere: (device: ConnectDevice) => Promise<void>;
  onReceiver: (receiver: {id: string; name: string} | null) => void;
  receiver: {id: string; name: string} | null;
  onClose: () => void;
}

function RemoteVolume({ device, onError }: { device: ConnectDevice; onError: (error: string) => void }) {
  const volume = Math.round(100 * (device.volume ?? 1));
  const [draft, setDraft] = useState<number | null>(null);
  const timer = useRef<number>();
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const displayed = draft ?? volume;
  return <label className="mt-3 flex items-center gap-3 rounded-xl bg-white/5 px-3 py-3 text-xs">
    <Volume2 size={17} className="shrink-0" />
    <span className="min-w-0 max-w-36 truncate">Volumen de {device.deviceName}</span>
    <input type="range" min={0} max={100} value={displayed}
      className="min-w-0 flex-1 accent-violet-300" onChange={event => {
        const next = Number(event.currentTarget.value);
        setDraft(next);
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => {
          void api.connectSendCommand({targetDeviceId: device.deviceId, action: "volume", value: next / 100})
            .then(() => { timer.current = window.setTimeout(() => setDraft(null), 1800); })
            .catch(error => { setDraft(null); onError(String(error)); });
        }, 150);
      }}/>
    <output className="w-8 text-right tabular-nums">{displayed}%</output>
  </label>;
}

export function ConnectModal({ self, output, relayConfigured, onSelect, onBringHere, onReceiver, receiver, onClose }: Props) {
  const [peers, setPeers] = useState<ConnectDevice[]>([]);
  const [receivers, setReceivers] = useState<[string, string][]>([]);
  const [scan, setScan] = useState<"idle" | "scanning" | "done">("idle");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [relayError, setRelayError] = useState(false);
  const [scanError, setScanError] = useState("");
  const [rename, setRename] = useState(false);
  useEffect(() => {
    if (!relayConfigured) return;
    let active = true;
    let pending = false;
    async function refresh() {
      if (pending) return;
      pending = true;
      try {
        const list = await api.connectGetDevices() as unknown as ConnectDevice[];
        if (active) { setPeers(list); setRelayError(false); }
      } catch {
        if (active) setRelayError(true);
      } finally { pending = false; }
    }
    void refresh();
    const timer = window.setInterval(refresh, 2000);
    return () => { active = false; window.clearInterval(timer); };
  }, [relayConfigured]);

  async function discover() {
    setScanError("");
    setScan("scanning");
    try { setReceivers(await invoke<[string, string][]>("discover_lan")); }
    catch (err) { setScanError(String(err)); }
    finally { setScan("done"); }
  }

  useEffect(() => { void discover(); }, []);

  useEffect(() => {
    function escape(event: KeyboardEvent) { if (event.key === "Escape") onClose(); }
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [onClose]);

  async function run(id: string, task: () => Promise<void>) {
    setError("");
    setBusy(id);
    try { await task(); }
    catch (err) { setError(String(err)); }
    finally { setBusy(null); }
  }
  const selected = peers.find(peer => peer.deviceId === output?.deviceId) ?? output;
  const devices = [self, ...peers.filter(peer => peer.deviceId !== self.deviceId && peer.deviceId !== self.deviceId.replace(/^p2-/, ""))];
  const hasTrack = Boolean((selected ?? self).songId);
  return (
    <div className="fixed inset-0 z-[60] flex items-end justify-center bg-black/65 backdrop-blur-sm md:items-center md:p-6" onClick={onClose}>
      <section role="dialog" aria-modal="true" aria-label="Salida de audio" onClick={event => event.stopPropagation()}
        className="w-full max-w-md max-h-[86dvh] overflow-y-auto overscroll-contain rounded-t-3xl border border-white/10 bg-[#15151F] px-5 pt-5 pb-[max(1.25rem,env(safe-area-inset-bottom))] shadow-2xl md:rounded-3xl">
        <header className="mb-4 flex items-center justify-between">
          <div className="flex items-center gap-3">
            <Radio className="text-violet-300" size={20} />
            <h2 className="text-lg font-semibold">Salida de audio</h2>
          </div>
          <button type="button" aria-label="Cerrar" onClick={onClose} className="rounded-full bg-white/5 p-2"><X size={18}/></button>
        </header>
        <div className="space-y-1.5">
          {devices.map(device => {
            const local = device.deviceId === self.deviceId;
            const active = !receiver && device.deviceId === (selected?.deviceId ?? self.deviceId);
            const Icon = device.platform === "android" ? Smartphone : Laptop;
            return (
              <div key={device.deviceId} className={`flex items-center gap-1 rounded-2xl ${active ? "bg-violet-400/15 ring-1 ring-inset ring-violet-300/25" : "hover:bg-white/5"}`}>
                <button type="button" disabled={Boolean(busy) || active || (!hasTrack && !device.songId)} aria-pressed={active}
                  onClick={() => void run(device.deviceId, () => onSelect(device))}
                  className="flex min-w-0 flex-1 items-center gap-3 px-3 py-3 text-left">
                  <Icon size={21} className={active ? "shrink-0 text-violet-300" : "shrink-0 text-white/55"} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-medium">{device.deviceName}</span>
                    <span className="block truncate text-xs text-white/60">
                      {local ? "Este dispositivo" : "Pulse disponible"}
                      {active ? (device.isPlaying ? " · Reproduciendo" : " · Salida elegida") : ""}
                      {device.title ? " · " + device.title : ""}
                    </span>
                  </span>
                  {busy === device.deviceId ? <Loader2 className="animate-spin" size={16}/> : active ? <Check size={18} className="text-violet-300"/> : null}
                </button>
                {!local && device.songId && !active && !receiver && (
                  <button type="button" disabled={Boolean(busy)} className="mr-2 shrink-0 p-2 text-xs text-violet-200"
                    onClick={() => void run(device.deviceId, () => onBringHere(device))}>Traer aquí</button>
                )}
                {local && <button type="button" className="mr-2 p-2 text-xs text-violet-200" onClick={() => setRename(!rename)}>Nombre</button>}
              </div>
            );
          })}
        </div>
        {rename && <form className="mt-3 flex gap-2" onSubmit={event => {
          event.preventDefault();
          const name = String(new FormData(event.currentTarget).get("device")).trim();
          if (name) {
            localStorage.setItem("pulse_connect_name", name);
            window.dispatchEvent(new Event("pulse-device-renamed"));
            setRename(false);
          }
        }}>
          <input name="device" required maxLength={40} defaultValue={self.deviceName} aria-label="Nombre del dispositivo" className="min-w-0 flex-1 rounded-lg bg-white/10 px-3 py-2"/>
          <button type="submit" className="px-2 text-sm text-violet-200">Guardar</button>
        </form>}
        {selected && !receiver && <div className="mt-3 flex justify-center gap-3">
          {([{ action: "prev", Icon: SkipBack, label: "Anterior" },
            { action: selected.isPlaying ? "pause" : "play", Icon: selected.isPlaying ? Pause : Play, label: selected.isPlaying ? "Pausa" : "Reproducir" },
            { action: "next", Icon: SkipForward, label: "Siguiente" }]).map(({ action, Icon, label }) =>
            <button key={action} type="button" aria-label={label} disabled={Boolean(busy)} className="rounded-full bg-white/10 p-3"
              onClick={() => void run("controls", () => api.connectSendCommand({targetDeviceId:selected.deviceId,action}))}><Icon size={18}/></button>)}
        </div>}
        {selected && !receiver && <RemoteVolume key={selected.deviceId} device={selected} onError={setError} />}
        {!relayConfigured && <p className="mt-3 text-xs text-white/60">Configura el mismo servicio music-req en tus dispositivos para elegir entre ellos.</p>}
        {relayError && <p role="status" className="mt-3 text-xs text-amber-200">Pulse Connect no pudo consultar el servicio music-req.</p>}
        <div className="mt-5 border-t border-white/10 pt-4">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold">TV y altavoces en tu red</h3>
            <button type="button" aria-label="Buscar receptores" disabled={scan === "scanning"} onClick={() => void discover()} className="p-2 text-white/65">
              <RefreshCw size={16} className={scan === "scanning" ? "animate-spin" : ""}/>
            </button>
          </div>
          {scanError && <p role="alert" className="text-xs text-amber-200">{scanError}</p>}
          {scan === "done" && !receivers.length && !scanError && <p className="mt-2 text-xs leading-relaxed text-white/60">No encontré receptores compatibles. Enciende la TV y conéctala a la misma red que Pulse.</p>}
          {receivers.map(([id,name]) => <div key={id} className="flex items-center gap-2">
            <button type="button" disabled={Boolean(busy) || !self.songId || receiver?.id === id} className="flex min-w-0 flex-1 items-center gap-3 rounded-xl px-3 py-3 text-left hover:bg-white/5"
              onClick={() => void run(id, async () => { await invoke("control_lan",{id,action:"Load"}); onReceiver({id,name}); })}>
              <Tv size={19} className="shrink-0 text-white/55"/>
              <span className="min-w-0 flex-1 truncate text-sm">{name}</span>
              <span className="text-xs text-white/55">{id.startsWith("Cast") ? "Google Cast" : "DLNA"}</span>
            </button>
            {receiver?.id === id && <button type="button" disabled={Boolean(busy)} className="p-2 text-xs text-violet-200"
              onClick={() => void run(id, async () => { await invoke("control_lan",{id,action:"Stop"}); onReceiver(null); })}>Detener</button>}
          </div>)}
        </div>
        {error && <p role="alert" className="mt-3 rounded-xl bg-rose-400/10 p-3 text-xs text-rose-200">{error}</p>}
      </section>
    </div>
  );
}
