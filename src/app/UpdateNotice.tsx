import { useEffect, useState } from "react";
import { useApp } from "../lib/store";
import { updater } from "../lib/api";
import type { UpdateInfo } from "../lib/types";
import { Button } from "../components/ui";
import { Icon } from "../components/Icon";

/* Erst nach dem Start nachsehen, damit die Bibliothek nicht wartet, und
   danach alle sechs Stunden -- viele lassen den Launcher tagelang offen. */
const FIRST_CHECK_MS = 4_000;
const RECHECK_MS = 6 * 60 * 60 * 1000;
const LAST_VERSION_KEY = "buildmc.lastVersion";

function readLast(): string | null {
  try { return localStorage.getItem(LAST_VERSION_KEY); } catch { return null; }
}
function writeLast(v: string) {
  try { localStorage.setItem(LAST_VERSION_KEY, v); } catch { /* egal */ }
}

/** Hinweis "Update verfuegbar" mit Jetzt/Spaeter, und nach einem Update
 *  einmal "wurde aktualisiert". "Spaeter" gilt bis zum naechsten Start. */
export function UpdateNotice() {
  const notify = useApp((s) => s.notify);
  const playing = useApp((s) => s.running.length > 0);
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [later, setLater] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void updater.version().then((now) => {
      const before = readLast();
      if (before && before !== now) {
        notify({ kind: "ok", title: `Launcher auf ${now} aktualisiert`,
                 detail: "Alle Instanzen und Einstellungen sind geblieben." });
      }
      writeLast(now);
    }).catch(() => {});

    const look = () => { void updater.check().then(setInfo).catch(() => {}); };
    const first = setTimeout(look, FIRST_CHECK_MS);
    const again = setInterval(look, RECHECK_MS);
    return () => { clearTimeout(first); clearInterval(again); };
  }, [notify]);

  if (!info || later === info.version) return null;

  const manual = info.install === "manual";

  async function now() {
    if (!info) return;
    setBusy(true);
    setError(null);
    try {
      if (manual) {
        const path = await updater.install(info.url, info.filename);
        notify({ kind: "ok", title: "Update heruntergeladen", detail: path });
        setLater(info.version);
      } else {
        // Der Launcher beendet sich gleich und startet neu.
        await updater.apply();
      }
    } catch (e) {
      setError(String(e).replace(/^BackendError:\s*/, ""));
    } finally {
      setBusy(false);
    }
  }

  return (
    <aside className="upd" role="dialog" aria-label="Launcher-Update">
      <div className="upd__head">
        <Icon name="download" size={17} />
        <div className="upd__title">
          <strong>Für deinen Launcher ist ein Update verfügbar</strong>
          <span>Version {info.version.replace(/^v/, "")}</span>
        </div>
      </div>
      <ul className="upd__notes">
        {(info.summary.length ? info.summary : ["Fehlerbehebungen und Verbesserungen"])
          .map((line) => <li key={line}>{line}</li>)}
      </ul>
      {busy && !manual && (
        <p className="upd__hint">Wird geladen und eingespielt, danach startet der Launcher neu …</p>
      )}
      {playing && !busy && (
        <p className="upd__hint">Beende erst das Spiel, dann kann der Launcher neu starten.</p>
      )}
      {error && <p className="upd__error">{error}</p>}
      <div className="upd__actions">
        <Button tone="ghost" size="sm" disabled={busy} onClick={() => setLater(info.version)}>
          Später
        </Button>
        <Button tone="primary" size="sm" icon="download" busy={busy} disabled={playing}
                onClick={() => void now()}>
          {manual ? "Herunterladen" : "Jetzt aktualisieren"}
        </Button>
      </div>
    </aside>
  );
}
