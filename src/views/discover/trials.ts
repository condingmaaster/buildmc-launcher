/* "Auf Probe": eine Mod samt mitgebrachten Abhaengigkeiten installieren
   und spaeter mit einem Klick behalten oder wieder entfernen.

   Gemerkt wird, welche Dateien durch die Installation *neu* in den
   Mod-Ordner kamen -- nur die werden beim Verwerfen entfernt, nie etwas,
   das vorher schon da war. Die Liste liegt im Fenster-Speicher: sie ist
   eine Gedaechtnisstuetze dieses Rechners, keine Instanzdaten. */

import * as api from "../../lib/api";

export interface Trial {
  instanceId: string;
  instanceName: string;
  title: string;
  iconUrl: string | null;
  files: string[];
  at: number;
}

const KEY = "buildmc.trials";

export function loadTrials(): Trial[] {
  try {
    const raw = localStorage.getItem(KEY);
    return raw ? (JSON.parse(raw) as Trial[]) : [];
  } catch {
    return [];
  }
}

function save(list: Trial[]) {
  try { localStorage.setItem(KEY, JSON.stringify(list)); } catch { /* egal */ }
}

/** Fuehrt `install` aus und merkt sich die neu hinzugekommenen Dateien. */
export async function installOnTrial(
  instanceId: string, instanceName: string, title: string, iconUrl: string | null,
  install: () => Promise<void>,
): Promise<Trial | null> {
  const before = new Set((await api.mods.installed(instanceId)).map((m) => m.filename));
  await install();
  const after = await api.mods.installed(instanceId);
  const files = after.map((m) => m.filename).filter((f) => !before.has(f));
  if (!files.length) return null;
  const trial: Trial = { instanceId, instanceName, title, iconUrl, files, at: Date.now() };
  save([...loadTrials().filter((t) => !(t.instanceId === instanceId && t.title === title)), trial]);
  return trial;
}

export function keepTrial(t: Trial) {
  save(loadTrials().filter((x) => !(x.instanceId === t.instanceId && x.at === t.at)));
}

/** Entfernt genau die Dateien der Probe. Schon von Hand geloeschte
    Dateien sind kein Fehler. */
export async function discardTrial(t: Trial) {
  const present = new Set((await api.mods.installed(t.instanceId)).map((m) => m.filename));
  for (const f of t.files) {
    if (present.has(f)) await api.mods.remove(t.instanceId, f);
  }
  keepTrial(t);
}
