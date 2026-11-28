import { useEffect } from "react";
import { useApp } from "../lib/store";
import { on } from "../lib/bridge";
import type { Watch } from "../lib/types";

/* Versions-Wecker: geprueft wird im Backend (laeuft auch, wenn das Fenster
   im Infobereich liegt, und meldet sich dann als Systembenachrichtigung).
   Hier kommt nur der Hinweis im Fenster an. */
export function WatchCheck() {
  const notify = useApp((s) => s.notify);

  useEffect(() => {
    let off: (() => void) | undefined;
    let weg = false;
    void on<Watch>("watch-ready", (w) => {
      notify({ kind: "ok", title: `${w.title} gibt es jetzt für ${w.mc_version}`,
               detail: `Fassung ${w.ready_version} · unter Entdecken → Versions-Wecker` });
    }).then((u) => { if (weg) u(); else off = u; });
    return () => { weg = true; off?.(); };
  }, [notify]);

  return null;
}
