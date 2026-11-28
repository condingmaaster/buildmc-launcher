import { useEffect } from "react";
import { useApp } from "../lib/store";
import { discover } from "../lib/api";

/* Versions-Wecker: kurz nach dem Start und danach alle sechs Stunden
   nachsehen, ob eine vorgemerkte Mod inzwischen fuer die Version da ist. */
const FIRST_MS = 8_000;
const AGAIN_MS = 6 * 60 * 60 * 1000;

export function WatchCheck() {
  const notify = useApp((s) => s.notify);

  useEffect(() => {
    const look = () => {
      void discover.checkWatches().then((ready) => {
        for (const w of ready) {
          notify({ kind: "ok", title: `${w.title} gibt es jetzt für ${w.mc_version}`,
                   detail: `Fassung ${w.ready_version} · unter Entdecken → Versions-Wecker` });
        }
      }).catch(() => {});
    };
    const first = setTimeout(look, FIRST_MS);
    const again = setInterval(look, AGAIN_MS);
    return () => { clearTimeout(first); clearInterval(again); };
  }, [notify]);

  return null;
}
