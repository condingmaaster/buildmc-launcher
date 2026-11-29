import { useCallback, useEffect, useMemo, useState } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon, type IconName } from "../components/Icon";
import { Badge, Button } from "../components/ui";
import { ago, num, playtime } from "../lib/format";
import type { Instance } from "../lib/types";
import { HomeUpdates } from "./HomeUpdates";
import "./home.css";

/* Startseite: das Spiel von gestern mit einem Klick fortsetzen, sehen, was
   dich betrifft (Abstürze, auffällige Mods, neue Versionen), und kurz, was
   bei Minecraft, Fabric und NeoForge passiert ist. Die Artikel selbst
   bleiben bei ihrer Quelle -- hier stehen Überschrift und Anriss. */

const DISMISSED_KEY = "buildmc.home.dismissed";

function readDismissed(): string[] {
  try { return JSON.parse(localStorage.getItem(DISMISSED_KEY) ?? "[]") as string[]; } catch { return []; }
}
function writeDismissed(v: string[]) {
  try { localStorage.setItem(DISMISSED_KEY, JSON.stringify(v)); } catch { /* egal */ }
}

const INSIGHT_ICON: Record<string, IconName> = {
  crash: "warn", security: "shield", version: "spark", mod_update: "refresh", loader: "puzzle",
};

const LOADER: Record<string, string> = { vanilla: "Vanilla", fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };

function greeting() {
  const h = new Date().getHours();
  if (h < 5) return "Noch wach";
  if (h < 11) return "Guten Morgen";
  if (h < 17) return "Hallo";
  if (h < 22) return "Guten Abend";
  return "Gute Nacht";
}

function dateLabel(s: string) {
  const t = Date.parse(s);
  return Number.isNaN(t) ? "" : ago(new Date(t).toISOString());
}

export function Home() {
  const instances = useApp((s) => s.instances);
  const running = useApp((s) => s.running);
  const accounts = useApp((s) => s.accounts);
  const go = useApp((s) => s.go);
  const start = useApp((s) => s.startInstance);
  const stop = useApp((s) => s.stopInstance);
  const [data, setData] = useState<api.HomeDashboard | null>(null);
  const [loading, setLoading] = useState(true);
  const [source, setSource] = useState<string>("alle");
  const [dismissed, setDismissed] = useState<string[]>(readDismissed);
  const [starting, setStarting] = useState<string | null>(null);

  const load = useCallback((force = false) => {
    setLoading(true);
    void api.news.dashboard(force).then(setData).catch(() => setData(null)).finally(() => setLoading(false));
  }, []);
  useEffect(() => { load(); }, [load]);

  const recent = useMemo(() =>
    [...instances].filter((i) => i.last_played).sort((a, b) => b.last_played.localeCompare(a.last_played)),
  [instances]);
  const hero = recent[0] ?? instances[0];
  const others = recent.filter((i) => i.id !== hero?.id).slice(0, 4);

  const stats = useMemo(() => ({
    time: instances.reduce((n, i) => n + (i.play_seconds ?? 0), 0),
    starts: instances.reduce((n, i) => n + (i.launch_count ?? 0), 0),
    mods: instances.reduce((n, i) => n + i.mods.length, 0),
  }), [instances]);

  const insights = (data?.insights ?? []).filter((i) => !dismissed.includes(i.kind + i.title + i.detail));
  const sources = [...new Set((data?.headlines ?? []).map((h) => h.source))];
  // Fällt die gewählte Quelle nach dem Aktualisieren weg, wieder alle zeigen.
  const picked = sources.includes(source) ? source : "alle";
  const news = (data?.headlines ?? []).filter((h) => picked === "alle" || h.source === picked);
  const name = accounts.find((a) => a.active)?.username;

  function dismiss(key: string) {
    const next = [...dismissed, key].slice(-50);
    setDismissed(next);
    writeDismissed(next);
  }

  async function play(i: Instance) {
    setStarting(i.id);
    try { await start(i.id); } catch { /* Meldung kommt vom Store */ } finally { setStarting(null); }
  }

  function act(kind: string, instanceId: string | null) {
    if (kind === "security") go({ name: "security" });
    else if (instanceId) go({ name: "instance", id: instanceId });
    else go({ name: "library" });
  }

  return (
    <>
      <header className="topbar">
        <div className="topbar__lead">
          <h1 className="topbar__title">{greeting()}{name ? `, ${name}` : ""}</h1>
        </div>
        <div className="topbar__spacer" />
        <Button tone="ghost" size="sm" icon="refresh" busy={loading} onClick={() => load(true)}>Aktualisieren</Button>
      </header>

      <div className="home u-scroll">
        <div className="home__top">
          {hero ? (
            <HeroCard inst={hero} running={running.some((r) => r.instance_id === hero.id)} busy={starting === hero.id}
                      onPlay={() => void play(hero)} onStop={() => void stop(hero.id)}
                      onOpen={() => go({ name: "instance", id: hero.id })} />
          ) : (
            <section className="home__hero is-empty">
              <h2>Noch keine Instanz</h2>
              <p>Leg in der Bibliothek deine erste an – Vanilla, Fabric oder ein ganzes Modpack.</p>
              <Button tone="primary" icon="plus" onClick={() => go({ name: "library" })}>Zur Bibliothek</Button>
            </section>
          )}

          <section className="home__side">
            <dl className="home__stats">
              <div><dt>Gespielt</dt><dd>{playtime(stats.time)}</dd></div>
              <div><dt>Instanzen</dt><dd>{num(instances.length)}</dd></div>
              <div><dt>Starts</dt><dd>{num(stats.starts)}</dd></div>
              <div><dt>Mods</dt><dd>{num(stats.mods)}</dd></div>
            </dl>
            {others.length > 0 && (
              <ul className="home__recent">
                {others.map((i) => {
                  const on = running.some((r) => r.instance_id === i.id);
                  return (
                    <li key={i.id}>
                      <button className="home__recent-main" onClick={() => go({ name: "instance", id: i.id })}>
                        <span className="home__recent-name u-truncate">{i.name}</span>
                        <span className="home__recent-meta">{i.mc_version} · {ago(i.last_played)}</span>
                      </button>
                      <button className={`home__mini${on ? " is-on" : ""}`} aria-label={on ? `${i.name} beenden` : `${i.name} spielen`}
                              disabled={starting === i.id}
                              onClick={() => (on ? void stop(i.id) : void play(i))}>
                        <Icon name={on ? "stop" : "play"} size={14} />
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
        </div>

        {insights.length > 0 && (
          <section className="home__block">
            <h2 className="home__h">Für dich</h2>
            <ul className="home__insights">
              {insights.map((i) => {
                const key = i.kind + i.title + i.detail;
                return (
                  <li key={key} className={`home__insight is-w${i.weight}`}>
                    <span className="home__insight-icon"><Icon name={INSIGHT_ICON[i.kind] ?? "spark"} size={17} /></span>
                    <div className="home__insight-text">
                      <strong>{i.title}</strong>
                      <span>{i.detail}</span>
                    </div>
                    <Button size="sm" tone="outline" onClick={() => act(i.kind, i.instance_id)}>
                      {i.kind === "crash" ? "Ursache ansehen" : i.kind === "security" ? "Prüfen" : "Ansehen"}
                    </Button>
                    <button className="home__x" aria-label="Ausblenden" onClick={() => dismiss(key)}>
                      <Icon name="close" size={13} />
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        )}

        <HomeUpdates />

        <section className="home__block">
          <div className="home__news-head">
            <h2 className="home__h">Neuigkeiten</h2>
            {sources.length > 1 && (
              <div className="home__chips" role="tablist" aria-label="Quelle">
                {["alle", ...sources].map((s) => (
                  <button key={s} role="tab" aria-selected={picked === s}
                          className={`home__chip${picked === s ? " is-on" : ""}`} onClick={() => setSource(s)}>
                    {s === "alle" ? "Alle" : s}
                  </button>
                ))}
              </div>
            )}
          </div>
          {loading && !data ? (
            <div className="home__news">{[0, 1, 2].map((k) => <div key={k} className="home__news-card is-skeleton" />)}</div>
          ) : news.length ? (
            <div className="home__news">
              {news.map((n) => (
                <a key={n.source + n.link} href={n.link} className="home__news-card"
                   onClick={(e) => { e.preventDefault(); void api.system.openExternal(n.link); }}>
                  <span className="home__news-meta">
                    <Badge tone="accent">{n.source}</Badge>
                    <span>{dateLabel(n.published)}</span>
                  </span>
                  <strong>{n.title}</strong>
                  {n.summary && <span className="home__news-sum">{n.summary}</span>}
                  <span className="home__news-more">Bei {n.source} lesen <Icon name="chevron" size={12} /></span>
                </a>
              ))}
            </div>
          ) : (
            <p className="home__empty">Gerade keine Neuigkeiten erreichbar – ohne Internet bleibt dieser Teil leer.</p>
          )}
        </section>
      </div>
    </>
  );
}

function HeroCard({ inst, running, busy, onPlay, onStop, onOpen }: {
  inst: Instance; running: boolean; busy: boolean; onPlay: () => void; onStop: () => void; onOpen: () => void;
}) {
  const style = inst.accent ? { ["--hero" as string]: inst.accent } : undefined;
  return (
    <section className={`home__hero${running ? " is-running" : ""}`} style={style}>
      <span className="home__hero-kicker">{running ? "Läuft gerade" : inst.last_played ? "Weiterspielen" : "Bereit"}</span>
      <h2 className="u-truncate">{inst.name}</h2>
      <p className="home__hero-meta">
        <span>Minecraft {inst.mc_version}</span>
        <span>{LOADER[inst.loader] ?? inst.loader}</span>
        {inst.mods.length > 0 && <span>{inst.mods.length} Mods</span>}
        {inst.last_played && <span>zuletzt {ago(inst.last_played)}</span>}
        {(inst.play_seconds ?? 0) > 0 && <span>{playtime(inst.play_seconds ?? 0)} gespielt</span>}
      </p>
      <div className="home__hero-actions">
        {running
          ? <Button tone="danger" icon="stop" onClick={onStop}>Beenden</Button>
          : <Button tone="primary" icon="play" busy={busy} onClick={onPlay}>Spielen</Button>}
        <Button tone="ghost" onClick={onOpen}>Instanz öffnen</Button>
      </div>
    </section>
  );
}
