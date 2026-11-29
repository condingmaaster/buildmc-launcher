import { useState } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Button } from "../components/ui";
import type { InstalledMod } from "../lib/types";

/* Mod-Updates über alle Instanzen: ein Knopf statt sieben Instanzen
   einzeln zu öffnen. Geprüft wird nacheinander, damit Modrinth nicht mit
   allen Anfragen auf einmal überrannt wird. Das Ergebnis bleibt bis zum
   Neustart des Launchers stehen, auch wenn man den Tab wechselt. */

type Found = { id: string; mods: InstalledMod[] };

let last: { at: number; found: Found[]; failed: number } | null = null;

export function HomeUpdates() {
  const instances = useApp((s) => s.instances);
  const running = useApp((s) => s.running);
  const notify = useApp((s) => s.notify);
  const go = useApp((s) => s.go);
  const [result, setResult] = useState(last);
  const [progress, setProgress] = useState<[number, number] | null>(null);
  const [updating, setUpdating] = useState<string | null>(null);

  const modded = instances.filter((i) => i.loader !== "vanilla" && i.mods.length > 0);
  if (!modded.length) return null;

  async function checkAll() {
    const found: Found[] = [];
    let failed = 0;
    for (const [n, inst] of modded.entries()) {
      setProgress([n + 1, modded.length]);
      try {
        const mods = (await api.mods.checkUpdates(inst.id)).filter((m) => m.update_available);
        if (mods.length) found.push({ id: inst.id, mods });
      } catch {
        failed++;
      }
    }
    setProgress(null);
    last = { at: Date.now(), found, failed };
    setResult(last);
  }

  async function update(id: string) {
    setUpdating(id);
    try {
      await api.mods.updateAll(id);
      const n = result?.found.find((f) => f.id === id)?.mods.length ?? 0;
      notify({ kind: "ok", title: `${n} Mod${n === 1 ? "" : "s"} aktualisiert` });
      last = result && { ...result, found: result.found.filter((f) => f.id !== id) };
      setResult(last);
    } catch (e) {
      notify({ kind: "risk", title: "Aktualisieren fehlgeschlagen", detail: String(e) });
    } finally {
      setUpdating(null);
    }
  }

  const names = new Map(instances.map((i) => [i.id, i.name]));
  const total = result?.found.reduce((n, f) => n + f.mods.length, 0) ?? 0;

  return (
    <section className="home__block">
      <div className="home__news-head">
        <h2 className="home__h">Mod-Updates</h2>
        <Button size="sm" tone="ghost" icon="refresh" busy={!!progress} onClick={() => void checkAll()}>
          {progress ? `Prüfe ${progress[0]}/${progress[1]} …` : result ? "Erneut prüfen" : `${modded.length} Instanzen prüfen`}
        </Button>
      </div>
      {!result && !progress && (
        <p className="home__empty">Sieht bei Modrinth und CurseForge nach, ob es für deine Mods neuere Fassungen gibt.</p>
      )}
      {result && !progress && (
        result.found.length === 0 ? (
          <p className="home__empty">
            Alles aktuell{result.failed ? ` – ${result.failed} Instanz(en) ließen sich nicht prüfen` : ""}.
          </p>
        ) : (
          <>
            <p className="home__empty">
              {total} Update{total === 1 ? "" : "s"} in {result.found.length} Instanz{result.found.length === 1 ? "" : "en"}
              {result.failed ? ` · ${result.failed} nicht prüfbar` : ""}.
            </p>
            <ul className="home__updates">
              {result.found.map((f) => {
                const on = running.some((r) => r.instance_id === f.id);
                return (
                  <li key={f.id}>
                    <button className="home__recent-main" onClick={() => go({ name: "instance", id: f.id })}>
                      <span className="home__recent-name u-truncate">{names.get(f.id) ?? f.id}</span>
                      <span className="home__recent-meta u-truncate">
                        {f.mods.slice(0, 4).map((m) => `${m.name} → ${m.update_available}`).join(" · ")}
                        {f.mods.length > 4 ? ` · +${f.mods.length - 4}` : ""}
                      </span>
                    </button>
                    <Button size="sm" tone="primary" icon="refresh" busy={updating === f.id}
                            disabled={on || (updating !== null && updating !== f.id)}
                            title={on ? "Erst das Spiel beenden" : undefined}
                            onClick={() => void update(f.id)}>
                      {f.mods.length} aktualisieren
                    </Button>
                  </li>
                );
              })}
            </ul>
          </>
        )
      )}
    </section>
  );
}
