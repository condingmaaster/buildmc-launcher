import { useEffect, useState } from "react";
import * as api from "../lib/api";
import { Button } from "../components/ui";
import type { BlockedFile } from "../lib/types";

/** Dateien eines CurseForge-Modpacks, die ihr Autor nur ueber die eigene
 *  Seite herausgibt. Der Nutzer laedt sie mit einem Klick im Browser, der
 *  Launcher findet sie im Downloads-Ordner und sortiert sie selbst ein --
 *  kein Suchen nach dem richtigen Ordner, kein Umbenennen. */
export function BlockedFiles({ id, notify, onAdded }: {
  id: string; notify: (t: any) => void; onAdded: () => void;
}) {
  const [list, setList] = useState<BlockedFile[]>([]);

  useEffect(() => { void api.blocked.list(id).then(setList).catch(() => setList([])); }, [id]);

  /* Solange etwas fehlt, alle paar Sekunden nachsehen -- der Download im
     Browser soll ohne weiteren Klick ankommen. */
  useEffect(() => {
    if (!list.length) return;
    let weg = false;
    const look = async () => {
      if (document.hidden) return;
      try {
        const r = await api.blocked.collect(id);
        if (weg || !r.added.length) return;
        setList(r.remaining);
        onAdded();
        notify({ kind: "ok", title: r.added.length === 1 ? `${r.added[0]} eingefügt` : `${r.added.length} Dateien eingefügt`,
                 detail: r.remaining.length ? `Noch ${r.remaining.length} offen.` : "Das Modpack ist jetzt vollständig." });
      } catch { /* naechster Versuch */ }
    };
    const t = window.setInterval(() => void look(), 4000);
    void look();
    return () => { weg = true; window.clearInterval(t); };
  }, [id, list.length]);

  if (!list.length) return null;

  return (
    <div className="blocked" role="status">
      <div className="blocked__head">
        <strong>{list.length} Datei{list.length === 1 ? "" : "en"} musst du selbst bei CurseForge holen</strong>
        <span>Die Autoren erlauben den Download nur über ihre Seite. Klick auf „Herunterladen“ –
          sobald die Datei in deinem Downloads-Ordner liegt, sortiert der Launcher sie automatisch ein.</span>
      </div>
      <ul className="blocked__list">
        {list.map((b) => (
          <li key={b.page_url}>
            <span className="u-truncate"><strong>{b.title}</strong>{b.filename && <em> · {b.filename}</em>}</span>
            <Button size="sm" onClick={() => void api.system.openExternal(b.page_url)}>Herunterladen</Button>
          </li>
        ))}
      </ul>
    </div>
  );
}
