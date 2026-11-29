import { useEffect, useMemo, useState, type ReactNode } from "react";
import * as api from "../../lib/api";
import { useApp } from "../../lib/store";
import { Icon } from "../../components/Icon";
import { ProjectIcon } from "../../components/Avatar";
import { Button, Meter } from "../../components/ui";
import type { Instance, ProjectType, RadarReport, SearchResult, VersionEntry, Watch } from "../../lib/types";
import { modLoader } from "../../lib/format";
import { suggestions } from "./suggest";
import { discardTrial, keepTrial, loadTrials, type Trial } from "./trials";

type Sort = "downloads" | "updated" | "newest";

const RAILS: { sort: Sort; title: string }[] = [
  { sort: "downloads", title: "Beliebt" },
  { sort: "updated",   title: "Frisch aktualisiert" },
  { sort: "newest",    title: "Neu erschienen" },
];

/** Startseite des Entdecken-Reiters, solange nichts gesucht wird. */
export function DiscoverHome({ inst, type, installedIds, card, onOpen, onShowAll, trialsVersion }: {
  inst: Instance | undefined;
  type: ProjectType;
  installedIds: Set<string>;
  card: (r: SearchResult, reason?: string) => ReactNode;
  onOpen: (r: SearchResult) => void;
  onShowAll: (sort: Sort) => void;
  /** Wird hochgezaehlt, wenn eine neue Probe oder ein Wecker dazukam. */
  trialsVersion: number;
}) {
  const filterMc = type === "modpack" ? null : inst?.mc_version ?? null;
  const filterLoader = type === "modpack" || type === "shader" || type === "resourcepack" || type === "datapack"
    ? null : inst?.loader ?? null;

  return (
    <div className="dhome">
      <Trials version={trialsVersion} />
      <Watches inst={inst} onOpen={onOpen} version={trialsVersion} />
      {type === "mod" && inst && (
        <Suggestions inst={inst} installedIds={installedIds} card={card} />
      )}
      {type === "mod" && inst && <Radar inst={inst} />}
      {RAILS.map((rail) => (
        <Rail key={rail.sort} title={rail.title} type={type} sort={rail.sort}
              mc={filterMc} loader={filterLoader} card={card}
              suffix={filterMc ? ` für ${filterMc}${filterLoader ? ` · ${filterLoader}` : ""}` : ""}
              onShowAll={() => onShowAll(rail.sort)} />
      ))}
    </div>
  );
}

function Section({ icon, title, hint, action, children }: {
  icon: Parameters<typeof Icon>[0]["name"]; title: string; hint?: string;
  action?: ReactNode; children: ReactNode;
}) {
  return (
    <section className="dsec u-rise">
      <header className="dsec__head">
        <Icon name={icon} size={16} />
        <h2>{title}</h2>
        {hint && <span className="dsec__hint">{hint}</span>}
        {action && <div className="dsec__action">{action}</div>}
      </header>
      {children}
    </section>
  );
}

/* ---- Reihen ---------------------------------------------------------- */

function Rail({ title, suffix, type, sort, mc, loader, card, onShowAll }: {
  title: string; suffix: string; type: ProjectType; sort: Sort;
  mc: string | null; loader: string | null;
  card: (r: SearchResult) => ReactNode; onShowAll: () => void;
}) {
  const [items, setItems] = useState<SearchResult[] | null>(null);

  useEffect(() => {
    let weg = false;
    setItems(null);
    api.mods.search("", mc, loader as never, type, 0, sort)
      .then((r) => { if (!weg) setItems(r.results.slice(0, 6)); })
      .catch(() => { if (!weg) setItems([]); });
    return () => { weg = true; };
  }, [type, sort, mc, loader]);

  if (items && !items.length) return null;
  return (
    <Section icon={sort === "downloads" ? "download" : sort === "updated" ? "refresh" : "spark"}
             title={title + suffix}
             action={<Button tone="ghost" size="sm" iconRight="chevron" onClick={onShowAll}>Alle</Button>}>
      <div className="browse__grid">
        {items ? items.map((r) => card(r))
               : Array.from({ length: 3 }, (_, i) => <div className="skel" key={i} />)}
      </div>
    </Section>
  );
}

/* ---- Passt zu deinen Mods -------------------------------------------- */

function Suggestions({ inst, installedIds, card }: {
  inst: Instance; installedIds: Set<string>;
  card: (r: SearchResult, reason?: string) => ReactNode;
}) {
  const list = useMemo(
    () => suggestions(installedIds, inst.loader, installedIds.size).slice(0, 8),
    [installedIds, inst.loader],
  );
  const [found, setFound] = useState<SearchResult[] | null>(null);
  const key = list.map((s) => s.id).join(",");

  useEffect(() => {
    let weg = false;
    if (!list.length) { setFound([]); return; }
    api.discover.suggest(list.map((s) => s.id))
      .then((r) => { if (!weg) setFound(r); })
      .catch(() => { if (!weg) setFound([]); });
    return () => { weg = true; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  const loader = modLoader(inst.loader);
  const passend = (found ?? []).filter((r) =>
    (!r.loaders.length || r.loaders.includes(loader as never)) &&
    (!r.game_versions.length || r.game_versions.includes(inst.mc_version)));
  const ordered = list
    .map((s) => ({ s, r: passend.find((p) => p.project_id === s.id) }))
    .filter((x): x is { s: typeof list[number]; r: SearchResult } => !!x.r)
    .slice(0, 6);

  if (found && !ordered.length) return null;
  return (
    <Section icon="puzzle" title="Passt zu deinen Mods"
             hint={`abgeleitet aus den ${installedIds.size} Mods in ${inst.name}`}>
      <div className="browse__grid">
        {found ? ordered.map(({ s, r }) => card(r, s.reason))
               : Array.from({ length: 3 }, (_, i) => <div className="skel" key={i} />)}
      </div>
    </Section>
  );
}

/* ---- Upgrade-Radar --------------------------------------------------- */

function Radar({ inst }: { inst: Instance }) {
  const [versions, setVersions] = useState<VersionEntry[]>([]);
  const [target, setTarget] = useState("");
  const [report, setReport] = useState<RadarReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void api.manifest.versions().then((all) => {
      const own = all.find((v) => v.id === inst.mc_version);
      const newer = all
        .filter((v) => v.channel === "release")
        .filter((v) => !own || v.released_at > own.released_at)
        .slice(0, 8);
      setVersions(newer);
      setTarget(newer[0]?.id ?? "");
    }).catch(() => setVersions([]));
    setReport(null);
  }, [inst.mc_version]);

  async function run() {
    setBusy(true);
    setError(null);
    try {
      setReport(await api.discover.radar(inst.id, target));
    } catch (e) {
      setError(String(e).replace(/^BackendError:\s*/, ""));
    } finally {
      setBusy(false);
    }
  }

  if (!versions.length) return null;
  const neo = report?.neoforge ?? [];
  const total = report ? report.ready.length + report.missing.length + neo.length + report.unknown.length : 0;

  return (
    <Section icon="refresh" title="Upgrade-Radar"
             hint={`Kann ${inst.name} auf eine neuere Minecraft-Version?`}>
      <div className="radar">
        <div className="radar__ask">
          <span>Von <strong>{inst.mc_version}</strong> auf</span>
          <select className="input" value={target} onChange={(e) => { setTarget(e.target.value); setReport(null); }}
                  aria-label="Zielversion">
            {versions.map((v) => <option key={v.id} value={v.id}>{v.id}</option>)}
          </select>
          <Button tone="primary" size="sm" icon="search" busy={busy} disabled={!target} onClick={() => void run()}>
            Prüfen
          </Button>
        </div>
        {error && <p className="radar__error">{error}</p>}
        {report && total === 0 && <p className="radar__note">Diese Instanz hat keine aktiven Mods.</p>}
        {report && total > 0 && (
          <div className="radar__result u-rise">
            <div className="radar__score">
              <strong>{report.ready.length} von {total}</strong>
              <span>
                {report.missing.length === 0 && report.unknown.length === 0 && neo.length === 0
                  ? `Alle Mods gibt es schon für ${report.target}. Der Wechsel kann losgehen.`
                  : `Mods gibt es schon für ${report.target}.`}
                {neo.length > 0 && ` Mit NeoForge statt Forge wären es ${report.ready.length + neo.length}.`}
              </span>
            </div>
            <Meter value={report.ready.length} max={total}
                   tone={report.missing.length ? "accent" : "ok"} label="bereit" />
            {report.missing.length > 0 && (
              <div className="radar__list">
                <span className="radar__label">Fehlen noch ({report.missing.length})</span>
                <ul>
                  {report.missing.map((m) => (
                    <li key={m.filename}><ProjectIcon title={m.name} url={m.icon_url} size={20} />{m.name}</li>
                  ))}
                </ul>
              </div>
            )}
            {neo.length > 0 && (
              <div className="radar__list">
                <span className="radar__label">Gibt es nur für NeoForge ({neo.length})</span>
                <ul>
                  {neo.map((m) => (
                    <li key={m.filename}><ProjectIcon title={m.name} url={m.icon_url} size={20} />{m.name}</li>
                  ))}
                </ul>
              </div>
            )}
            {report.unknown.length > 0 && (
              <p className="radar__note">
                {report.unknown.length} {report.unknown.length === 1 ? "Mod ist" : "Mods sind"} nicht bei Modrinth
                und lassen sich nicht prüfen: {report.unknown.map((m) => m.name).join(", ")}
              </p>
            )}
          </div>
        )}
      </div>
    </Section>
  );
}

/* ---- Versions-Wecker ------------------------------------------------- */

function Watches({ inst, onOpen, version }: { inst: Instance | undefined; onOpen: (r: SearchResult) => void; version: number }) {
  const instances = useApp((s) => s.instances);
  const [list, setList] = useState<Watch[]>([]);

  useEffect(() => { void api.discover.watches().then(setList).catch(() => setList([])); }, [inst?.id, version]);

  if (!list.length) return null;
  const sorted = [...list].sort((a, b) => Number(!!b.ready_version) - Number(!!a.ready_version));

  async function open(w: Watch) {
    const [r] = w.provider === "modrinth" ? await api.discover.suggest([w.project_id]) : [];
    if (r) onOpen(r);
  }

  return (
    <Section icon="clock" title="Versions-Wecker"
             hint="Mods, die es für deine Version noch nicht gab">
      <ul className="watch">
        {sorted.map((w) => {
          const name = instances.find((i) => i.id === w.instance_id)?.name ?? "gelöschte Instanz";
          return (
            <li key={`${w.provider}-${w.project_id}-${w.instance_id}`}
                className={`watch__row${w.ready_version ? " is-ready" : ""}`}>
              <ProjectIcon title={w.title} url={w.icon_url} size={30} />
              <div className="watch__text">
                <strong>{w.title}</strong>
                <span>
                  {w.ready_version
                    ? `Jetzt da für ${w.mc_version}: Fassung ${w.ready_version}`
                    : `wartet auf ${w.mc_version} · ${w.loader}`} · {name}
                </span>
              </div>
              {w.ready_version && w.provider === "modrinth" && (
                <Button tone="primary" size="sm" onClick={() => void open(w)}>Ansehen</Button>
              )}
              <button className="watch__x" aria-label="Nicht mehr beobachten"
                      onClick={() => void api.discover.unwatch(w.provider, w.project_id, w.instance_id).then(setList)}>
                <Icon name="close" size={14} />
              </button>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

/* ---- Auf Probe -------------------------------------------------------- */

function Trials({ version }: { version: number }) {
  const notify = useApp((s) => s.notify);
  const [list, setList] = useState<Trial[]>(() => loadTrials());
  const [busy, setBusy] = useState<number | null>(null);

  useEffect(() => { setList(loadTrials()); }, [version]);

  if (!list.length) return null;

  async function discard(t: Trial) {
    setBusy(t.at);
    try {
      await discardTrial(t);
      notify({ kind: "ok", title: `${t.title} entfernt`,
               detail: `${t.files.length} ${t.files.length === 1 ? "Datei" : "Dateien"} aus ${t.instanceName}` });
    } catch (e) {
      notify({ kind: "risk", title: "Entfernen fehlgeschlagen", detail: String(e) });
    } finally {
      setBusy(null);
      setList(loadTrials());
    }
  }

  return (
    <Section icon="spark" title="Auf Probe" hint="Ausprobiert? Behalten oder spurlos entfernen.">
      <ul className="watch">
        {list.map((t) => (
          <li key={t.at} className="watch__row is-trial">
            <ProjectIcon title={t.title} url={t.iconUrl} size={30} />
            <div className="watch__text">
              <strong>{t.title}</strong>
              <span>
                in {t.instanceName}
                {t.files.length > 1 ? ` · mit ${t.files.length - 1} Abhängigkeit${t.files.length > 2 ? "en" : ""}` : ""}
              </span>
            </div>
            <Button tone="ghost" size="sm" busy={busy === t.at} onClick={() => void discard(t)}>
              Entfernen
            </Button>
            <Button tone="primary" size="sm" icon="check" disabled={busy === t.at}
                    onClick={() => { keepTrial(t); setList(loadTrials()); }}>
              Behalten
            </Button>
          </li>
        ))}
      </ul>
    </Section>
  );
}
