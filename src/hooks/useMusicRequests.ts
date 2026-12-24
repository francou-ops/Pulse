import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { MusicReqJob, MusicReqRequestBody } from "../types";

export function requestKey(item: { title: string; artist: string; type?: "track" | "album" }) {
  const normalize = (text: string) => text.normalize("NFKD").replace(/\p{M}/gu, "").trim().toLowerCase();
  return [item.type ?? "track", normalize(item.title), normalize(item.artist)].join("\0");
}

type SavedRequests = Record<string, MusicReqRequestBody>;

function readRequests(key: string): SavedRequests {
  try { return JSON.parse(localStorage.getItem(key) || "{}") || {}; }
  catch { return {}; }
}

export function useMusicRequests(scope: string, enabled: boolean, onCompleted: () => void) {
  const [jobs, setJobs] = useState<MusicReqJob[]>([]);
  const [offline, setOffline] = useState(false);
  const [revision, setRevision] = useState(0);
  const metadata = useRef<SavedRequests>({});
  const recentlyRemoved = useRef(new Set<string>());
  const pending = useRef(new Map<string, MusicReqJob>());
  const activeScope = useRef(scope);
  const inFlight = useRef(new Set<string>());
  const storageKey = "pulse.requests." + scope;

  useEffect(() => {
    activeScope.current = scope;
    metadata.current = enabled ? readRequests(storageKey) : {};
    pending.current.clear();
    recentlyRemoved.current.clear();
    inFlight.current.clear();
    setJobs([]);
    setOffline(false);
    if (!enabled) return;
    let active = true;
    let polling = false;
    let seen = new Set<string>();
    let initial = true;
    async function refresh() {
      if (polling) return;
      polling = true;
      try {
        const list = (await api.musicReqJobs()).filter(job => !recentlyRemoved.current.has(job.jobId));
        if (!active) return;
        for (const job of list) pending.current.delete(job.jobId);
        const merged = list.map(job => ({...job, type: job.type ?? metadata.current[job.jobId]?.type}));
        setJobs([...pending.current.values(), ...merged]);
        setOffline(false);
        const done = new Set(list.filter(job => job.status === "done").map(job => job.jobId));
        if (!initial && [...done].some(id => !seen.has(id))) {
          onCompleted();
          setRevision(value => value + 1);
        }
        seen = done;
        initial = false;
      } catch {
        if (active) setOffline(true);
      } finally { polling = false; }
    }
    void refresh();
    const timer = window.setInterval(refresh, 2500);
    return () => { active = false; window.clearInterval(timer); };
  }, [enabled, onCompleted, scope, storageKey]);

  const submit = useCallback(async (body: MusicReqRequestBody) => {
    const key = requestKey(body);
    if (inFlight.current.has(key)) return;
    inFlight.current.add(key);
    try {
      const { jobId, status } = await api.musicReqRequest(body);
      if (!jobId) throw new Error("El servidor no devolvió un identificador para la solicitud.");
      if (activeScope.current !== scope) return;
      metadata.current = Object.fromEntries([[jobId, body], ...Object.entries(metadata.current)
        .filter(([id]) => id !== jobId)].slice(0, 60));
      try { localStorage.setItem(storageKey, JSON.stringify(metadata.current)); } catch {}
      const known = ["queued", "searching", "downloading", "tagging", "done", "error"].includes(status);
      const submitted: MusicReqJob = {
        jobId, type: body.type, title: body.title, artist: body.artist, coverUrl: body.coverUrl,
        status: known ? status as MusicReqJob["status"] : "queued", progress: 0,
        speedBytesSec: 0, etaSec: null, errorMsg: null, retryCount: 0,
      };
      pending.current.set(jobId, submitted);
      setJobs(current => [submitted, ...current.filter(job => job.jobId !== jobId)]);
      if (status === "done") { onCompleted(); setRevision(value => value + 1); }
    } finally {
      if (activeScope.current === scope) inFlight.current.delete(key);
    }
  }, [onCompleted, scope, storageKey]);

  const retry = (job: MusicReqJob) => {
    const body = metadata.current[job.jobId];
    if (body) return submit(body);
    if (!job.type) return Promise.reject(new Error("Busca el título para volver a solicitarlo."));
    return submit({type: job.type, title: job.title, artist: job.artist, album: job.type === "album" ? job.title : "",
      coverUrl: job.coverUrl, durationSec: 0, year: null});
  };

  const remove = async (jobId: string) => {
    await api.musicReqDeleteJob(jobId);
    if (activeScope.current !== scope) return;
    recentlyRemoved.current.add(jobId);
    pending.current.delete(jobId);
    delete metadata.current[jobId];
    try { localStorage.setItem(storageKey, JSON.stringify(metadata.current)); } catch {}
    setJobs(current => current.filter(job => job.jobId !== jobId));
  };
  return { jobs, offline, revision, submit, retry, remove };
}
