import { useEffect, useState } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon } from "../components/Icon";
import { Button } from "../components/ui";
import type { PlayerProfile } from "../lib/types";

/** Was in das Spielerprofil einfließt -- an einer Stelle, damit
 *  Einrichtung, Einstellungen und Karte dasselbe sagen. */
export const PROFILE_EXPLAINED =
  "Der Launcher wertet lokal aus, wie du spielst: die Statistiken deiner Welten (Strecke, Kämpfe, " +
  "Abbau, Bauen, Tode), die Spielprotokolle deiner Instanzen – auch rückwirkend, also Zeit auf Servern, " +
  "Fortschritte, Tode und besiegte Spieler – und, solange er offen ist, das laufende Spiel. Für Server " +
  "kannst du zusätzlich deine Statistik-Datei importieren. Chat-Nachrichten werden nie gespeichert, " +
  "nichts verlässt deinen Rechner. Daraus entstehen Empfehlungen, und der Assistent muss weniger fragen.";

/** Karte "Dein Spielerprofil" -- oder, solange es aus ist, das Angebot. */
export function PlayerProfileCard() {
  const config = useApp((s) => s.config);
  const patchConfig = useApp((s) => s.patchConfig);
  const go = useApp((s) => s.go);
  const notify = useApp((s) => s.notify);
  const playing = useApp((s) => s.running.length > 0);
  const [profile, setProfile] = useState<PlayerProfile | null>(null);
  const [busy, setBusy] = useState(false);
  const enabled = !!config?.player_profile;

  const reload = () => void api.profile.get().then(setProfile).catch(() => setProfile(null));
  useEffect(() => {
    if (!enabled) { setProfile(null); return; }
    reload();
    // Während gespielt wird, alle 30 s nachsehen -- die Live-Zeile lebt davon.
    if (!playing) return;
    const t = setInterval(reload, 30_000);
    return () => clearInterval(t);
  }, [enabled, playing]);

  async function importStats() {
    setBusy(true);
    try {
      const got = await api.profile.importStats();
      if (got.length) {
        notify({ kind: "ok", title: "Statistik importiert", detail: got.join(", ") });
        reload();
      }
    } catch (e) {
      notify({ kind: "risk", title: "Import fehlgeschlagen", detail: String(e).replace(/^BackendError:\s*/, "") });
    } finally { setBusy(false); }
  }

  const importRow = profile && (
    <div className="pprof__import">
      {profile.import_hint && (
        <p className="pprof__text">
          Du spielst vor allem auf Servern ({profile.server_hours.toFixed(0)} h). Strecke, Abbau und Bauen
          speichert dort der Server — importiere deine Statistik-Datei
          (<code>world/players/stats/&lt;uuid&gt;.json</code>, bei älteren Servern <code>world/stats/</code>),
          dann wird dein Profil vollständig.
        </p>
      )}
      <div className="pprof__imports">
        {profile.imported.map((l) => (
          <span className="asst__chip" key={l}>
            <strong>{l}</strong>
            <button className="pprof__x" aria-label={`${l} entfernen`} title="Import entfernen"
                    onClick={() => void api.profile.unimport(l).then(reload)}>
              <Icon name="close" size={12} />
            </button>
          </span>
        ))}
        <Button size="sm" tone={profile.import_hint ? "primary" : "ghost"} icon="download" busy={busy}
                onClick={() => void importStats()}>
          Server-Statistik importieren
        </Button>
      </div>
    </div>
  );

  const liveRow = profile?.live && (
    <p className="pprof__live">
      <span className="pprof__dot" />
      Live: seit {profile.live.minutes} min{profile.live.server ? ` auf ${profile.live.server}` : ""}
      {profile.live.pvp_kills > 0 && ` · ${profile.live.pvp_kills} Spieler besiegt`}
      {profile.live.advancements > 0 && ` · ${profile.live.advancements} Fortschritt${profile.live.advancements > 1 ? "e" : ""}`}
      {profile.live.deaths > 0 && ` · ${profile.live.deaths}× gestorben`}
    </p>
  );

  if (!config) return null;

  if (!enabled) {
    return (
      <section className="pprof pprof--off u-rise">
        <div className="pprof__head">
          <Icon name="spark" size={16} />
          <strong>Spielerprofil</strong>
          <span className="pprof__tag">aus</span>
        </div>
        <p className="pprof__text">{PROFILE_EXPLAINED}</p>
        <Button size="sm" tone="primary" onClick={() => void patchConfig({ player_profile: true })}>
          Einschalten
        </Button>
      </section>
    );
  }

  if (!profile) {
    return <section className="pprof u-rise"><p className="pprof__text">Profil wird ausgewertet …</p></section>;
  }

  if (!profile.enough) {
    return (
      <section className="pprof u-rise">
        <div className="pprof__head"><Icon name="spark" size={16} /><strong>Spielerprofil</strong></div>
        <p className="pprof__text">
          Noch zu wenig gespielt, um etwas Sinnvolles zu sagen — ab etwa einer Stunde Spielzeit
          (in Welten oder auf Servern) entsteht dein Profil. Bisher: {profile.hours.toFixed(1).replace(".", ",")} h.
        </p>
        {liveRow}
        {importRow}
      </section>
    );
  }

  return (
    <section className="pprof u-rise">
      <div className="pprof__head">
        <Icon name="spark" size={16} />
        <strong>Dein Spielerprofil</strong>
        <span className="pprof__headline">{profile.headline}</span>
      </div>
      {liveRow}

      <ul className="pprof__traits">
        {profile.traits.map((t) => (
          <li key={t.id} title={t.detail}>
            <span>{t.label}</span>
            <span className="pprof__bar"><span style={{ width: `${Math.round(t.score * 100)}%` }} /></span>
          </li>
        ))}
      </ul>

      <div className="pprof__facts">
        {profile.facts.map((f) => (
          <span key={f.label}><em>{f.label}</em> {f.value}</span>
        ))}
      </div>

      {profile.suggestions.length > 0 && (
        <div className="pprof__tips">
          <h3 className="asst__h3">Passend zu dir</h3>
          {profile.suggestions.map((s) => (
            <div className="pprof__tip" key={s.title}>
              <span><strong>{s.title}</strong><span>{s.detail}</span></span>
              {s.query && (
                <Button size="sm" tone="ghost" icon="search"
                        onClick={() => go({ name: "browse", query: s.query! })}>
                  Ansehen
                </Button>
              )}
            </div>
          ))}
        </div>
      )}

      {importRow}

      <div className="pprof__foot">
        <span>Nur auf diesem Rechner · {profile.recent_advancements.length
          ? `zuletzt erreicht: ${profile.recent_advancements.slice(0, 3).join(", ")}`
          : "Fortschritte werden mitgezählt, während der Launcher offen ist"}</span>
        <button className="pprof__link" onClick={() => {
          void api.profile.forget().then(() => {
            notify({ kind: "ok", title: "Gelerntes gelöscht",
                     detail: "Profil und Gedächtnis des Assistenten sind zurückgesetzt." });
            reload();
          });
        }}>Gelerntes löschen</button>
      </div>
    </section>
  );
}
