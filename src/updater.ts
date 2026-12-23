import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

export async function checkForUpdateSafe(): Promise<Update | null> {
  try {
    return await check();
  } catch {
    return null;
  }
}

export async function installUpdateAndRelaunch(
  update: Update,
  onProgress?: (label: string) => void
): Promise<void> {
  let downloaded = 0;
  let total = 0;
  await update.downloadAndInstall((event) => {
    switch (event.event) {
      case "Started":
        total = event.data.contentLength ?? 0;
        onProgress?.("Descargando…");
        break;
      case "Progress":
        downloaded += event.data.chunkLength;
        if (total > 0) {
          const pct = Math.min(100, Math.round((downloaded / total) * 100));
          onProgress?.(`Descargando ${pct}%`);
        }
        break;
      case "Finished":
        onProgress?.("Instalando…");
        break;
    }
  });
  await relaunch();
}
