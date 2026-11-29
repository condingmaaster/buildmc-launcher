import { useEffect, useRef, useState } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon } from "../components/Icon";
import { ProjectIcon } from "../components/Avatar";
import { Badge, Button, Empty, Segmented } from "../components/ui";
import { LOADER_LABEL, ago, compact, modLoader } from "../lib/format";
import type { AiStatus, Instance, ModVersion, ProjectType, SearchIntent, SearchResult } from "../lib/types";
import { DiscoverHome } from "./discover/DiscoverHome";
import { ProjectBody } from "./discover/ProjectBody";
import { installOnTrial } from "./discover/trials";
import "./browse.css";

/* Modrinth und CurseForge liefern beide 20 Treffer je Seite -- beide
   werden mit derselben Seitenzahl abgefragt (siehe commands.rs), daher
   gilt dieselbe Groesse fuer die Fortschrittsanzeige unten. */
const PER_PAGE = 20;

const TYPES: { value: ProjectType; label: string }[] = [
  { value: "mod",          label: "Mods" },
  { value: "modpack",      label: "Modpacks" },
  { value: "resourcepack", label: "Resourcepacks" },
  { value: "shader",       label: "Shader" },
  { value: "datapack",     label: "Datapacks" },
];

/* "Passend" filtert auf Version und Loader der Zielinstanz, "Alle" sucht
   ohne diese Filter -- sonst findet man Mods, die (noch) nicht fuer die
   eigene Version da sind, ueberhaupt nicht. */
type Scope = "passend" | "alle";
type Sort = "relevance" | "downloads" | "follows" | "updated" | "newest";
const SORTS: { value: Sort; label: string }[] = [
  { value: "relevance", label: "Relevanz" },
  { value: "downloads", label: "Downloads" },
  { value: "follows",   label: "Beliebt" },
  { value: "updated",   label: "Aktualisiert" },
  { value: "newest",    label: "Neu" },
];
const SCOPES: { value: Scope; label: string }[] = [
  { value: "passend", label: "Passend" },
  { value: "alle",    label: "Alle Versionen" },
];

/* Passt ein Treffer zur Instanz? Nur fuer den Hinweis im Modus "Alle" --
   ein leeres Feld vom Portal zaehlt als "unbekannt", nicht als "passt nicht". */
function unfitReason(r: SearchResult, mc: string, loader: string): string | null {
  if (r.game_versions.length && !r.game_versions.includes(mc)) return `nicht für ${mc}`;
  if (r.project_type === "shader" || r.project_type === "resourcepack" || r.project_type === "datapack") return null;
  const l = modLoader(loader);
  return !r.loaders.length || r.loaders.includes(l as SearchResult["loaders"][number])
    ? null : `nicht für ${LOADER_LABEL[l] ?? l}`;
}

export function Browse({ target: start, query: startQuery }: { target?: string; query?: string } = {}) {
  const instances = useApp((s) => s.instances);
  const notify = useApp((s) => s.notify);
  const reloadInstances = useApp((s) => s.reloadInstances);
  const go = useApp((s) => s.go);

  const [query, setQuery] = useState(startQuery ?? "");
  const [type, setType] = useState<ProjectType>("mod");
  const [scope, setScope] = useState<Scope>("passend");
  const [sort, setSort] = useState<Sort>("relevance");
  const [target, setTarget] = useState<string>(start ?? instances[0]?.id ?? "");
  const [results, setResults] = useState<SearchResult[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(0);
  const [loading, setLoading] = useState(false);
  const [installing, setInstalling] = useState<string | null>(null);
  const [selected, setSelected] = useState<SearchResult | null>(null);
  /* Startseite oder Trefferliste: die Liste zeigt sich, sobald gesucht
     wird oder eine Reihe "Alle" geoeffnet hat. */
  const [listMode, setListMode] = useState(false);
  /* Projekt-IDs der Zielinstanz -- fuer "installiert" und die Vorschlaege. */
  const [installedIds, setInstalledIds] = useState<Set<string>>(new Set());
  /* Sammelliste: vorgemerkte Treffer, die in einem Rutsch installiert werden. */
  const [queue, setQueue] = useState<SearchResult[]>([]);
  const [queueRun, setQueueRun] = useState<{ done: number; total: number } | null>(null);
  const [trialsVersion, setTrialsVersion] = useState(0);

  /* Die Assistenz hat ein eigenes Feld. Sie deutet eine Absicht und setzt
     daraus Suchbegriff und Filter -- gesucht wird danach ganz normal bei
     den Portalen. Ein gemeinsames Feld mit der Stichwortsuche wuerde
     beides verwaschen: "sodium" ist kein Wunsch, sondern ein Name. */
  const [ai, setAi] = useState<AiStatus | null>(null);
  const [wish, setWish] = useState("");
  const [thinking, setThinking] = useState(false);
  const [intent, setIntent] = useState<SearchIntent | null>(null);

  useEffect(() => { void api.ai.status().then(setAi).catch(() => setAi(null)); }, []);

  const inst = instances.find((i) => i.id === target);
  const showList = !!query.trim() || !!intent || listMode;

  function refreshInstalled() {
    if (!target) { setInstalledIds(new Set()); return; }
    void api.mods.installed(target)
      .then((m) => setInstalledIds(new Set(m.map((x) => x.project_id).filter((x): x is string => !!x))))
      .catch(() => setInstalledIds(new Set()));
  }
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(refreshInstalled, [target]);
  /* Ein Modpack wird eine eigene Instanz -- das Ziel spielt fuer die Suche keine Rolle. */
  const alle = scope === "alle" || type === "modpack";
  const mcFilter = alle ? null : inst?.mc_version ?? null;
  const loaderFilter = alle || type === "shader" ? null : inst?.loader ?? null;

  /* Ein neuer Suchbegriff, Inhaltstyp oder Ziel faengt wieder bei Seite 0
     an -- sonst stuende man nach dem Umschalten mitten in einer Trefferliste,
     die es fuer die neue Suche vielleicht gar nicht mehr gibt. */
  useEffect(() => { setPage(0); }, [query, type, mcFilter, loaderFilter, sort]);

  /* Eingabe entprellen: erst 280 ms nach dem letzten Tastendruck suchen.
     Das haelt die Trefferliste ruhig und spart Anfragen. Seite wechseln
     braucht keine Entprellung -- das ist schon ein bewusster Klick. */
  const timer = useRef<number>();
  useEffect(() => {
    window.clearTimeout(timer.current);
    if (!showList) { setLoading(false); return; }
    let cancelled = false;
    setLoading(true);
    timer.current = window.setTimeout(() => {
      void api.mods
        .search(query, mcFilter, loaderFilter, type, page, sort)
        .then((r) => { if (!cancelled) { setResults(r.results); setTotal(r.total); } })
        .catch(() => { if (!cancelled) { setResults([]); setTotal(0); } })
        .finally(() => { if (!cancelled) setLoading(false); });
    }, 280);
    return () => { cancelled = true; window.clearTimeout(timer.current); };
  }, [query, type, mcFilter, loaderFilter, page, sort, showList]);

  async function install(r: SearchResult, ziel?: Instance, fassung?: string) {
    if (r.project_type === "modpack") return installPack(r, fassung);
    const inst = ziel ?? instances.find((i) => i.id === target);
    if (!inst) {
      notify({ kind: "warn", title: "Keine Zielinstanz", detail: "Wähle oben aus, wohin installiert wird." });
      return;
    }
    setInstalling(r.project_id);
    try {
      /* Eine im Detailblatt gewaehlte Fassung gilt, auch wenn sie laut Portal
         nicht zur Instanz passt -- der Nutzer hat sie bewusst ausgesucht. */
      const versions = fassung ? [] : await api.mods.versions(r.project_id, inst.mc_version, r.project_type === "shader" ? null : inst.loader, r.provider);
      const best = fassung ? { version_id: fassung }
        : versions.find((v) => v.release_type === "release") ?? versions[0];
      if (!best) {
        notify({ kind: "warn", title: `${r.title}: keine passende Version`,
                 detail: `Für ${inst.mc_version}${r.project_type === "shader" ? "" : ` · ${LOADER_LABEL[inst.loader] ?? inst.loader}`} gibt es keine Datei. Wähle eine andere Instanz als Ziel.` });
        return;
      }

      if (r.project_type === "shader") {
        await api.mods.installShader(inst.id, best.version_id);
        notify({ kind: "ok", title: `${r.title} installiert`,
                 detail: `in ${inst.name} · Im Spiel unter Shader auswählen.` });
        return;
      }

      if (r.provider === "modrinth") {
        /* Erst planen, dann anwenden -- so sieht der Nutzer Abhaengigkeiten
           und Konflikte, bevor etwas geschrieben wird. Die Aufloesung
           kennt bislang nur Modrinth. */
        const plan = await api.mods.resolve(inst.id, best.version_id);
        if (plan?.conflicts?.length) {
          notify({ kind: "warn", title: `${r.title}: Konflikt`,
                   detail: plan.conflicts[0]!.detail });
          return;
        }
      }
      await api.mods.install(inst.id, best.version_id, r.provider);
      notify({ kind: "ok", title: `${r.title} installiert`,
               detail: `in ${inst.name}` });
      if (inst.id === target) refreshInstalled();
    } catch (e) {
      notify({ kind: "risk", title: "Installation fehlgeschlagen", detail: String(e) });
    } finally {
      setInstalling(null);
    }
  }

  /* Ein Modpack ist eine eigene Instanz, kein Zusatz fuer die gewaehlte. */
  async function installPack(r: SearchResult, fassung?: string) {
    if (r.provider !== "modrinth") {
      notify({ kind: "warn", title: `${r.title}: nur Modrinth-Modpacks`,
               detail: "Lade das Paket herunter und importiere es in der Bibliothek." });
      return;
    }
    setInstalling(r.project_id);
    try {
      const versions = fassung ? [] : await api.mods.versions(r.project_id, alle ? null : mcFilter, null, r.provider);
      const best = fassung ? { version_id: fassung }
        : versions.find((v) => v.release_type === "release") ?? versions[0];
      if (!best) {
        notify({ kind: "warn", title: `${r.title}: keine passende Version`,
                 detail: mcFilter ? `Für ${mcFilter} gibt es keine Fassung. Stelle oben auf „Alle“.` : undefined });
        return;
      }
      notify({ kind: "info", title: `${r.title} wird installiert…`, detail: "Neue Instanz mit allen Mods und Loader." });
      const neu = await api.modpacks.installModrinth(best.version_id);
      await reloadInstances();
      notify({ kind: "ok", title: `${neu.name} angelegt`, detail: `${neu.mc_version} · ${neu.loader}` });
      go({ name: "instance", id: neu.id });
    } catch (e) {
      notify({ kind: "risk", title: "Modpack-Installation fehlgeschlagen", detail: String(e) });
    } finally {
      setInstalling(null);
    }
  }

  async function askAssistant(e: React.FormEvent) {
    e.preventDefault();
    const text = wish.trim();
    if (!text) return;
    setThinking(true);
    try {
      const got = await api.ai.interpret(text);
      if (!got) {
        notify({ kind: "warn", title: "Kein Schlüssel hinterlegt",
                 detail: "Unter Einstellungen → Assistent eintragen." });
        return;
      }
      setIntent(got);
      if (got.project_type) setType(got.project_type);
      setQuery(got.queries[0] ?? text);
    } catch (err) {
      notify({ kind: "risk", title: "Assistent nicht erreichbar", detail: String(err) });
    } finally {
      setThinking(false);
    }
  }

  /** Installiert und merkt sich die neuen Dateien, damit man die Mod
      spaeter mit einem Klick wieder los wird. */
  async function tryOut(r: SearchResult, ziel?: Instance, fassung?: string) {
    const z = ziel ?? inst;
    if (!z) return;
    const trial = await installOnTrial(z.id, z.name, r.title, r.icon_url, () => install(r, z, fassung))
      .catch(() => null);
    if (trial) {
      setTrialsVersion((v) => v + 1);
      notify({ kind: "info", title: `${r.title} läuft auf Probe`,
               detail: "Unter Entdecken → Auf Probe behalten oder spurlos entfernen." });
    } else {
      notify({ kind: "info", title: `${r.title}: keine Probe angelegt`,
               detail: "Es kam keine neue Datei dazu – die Mod war schon drin oder die Installation ist gescheitert." });
    }
  }

  async function watch(r: SearchResult, ziel?: Instance) {
    const z = ziel ?? inst;
    if (!z) return;
    await api.discover.watch({
      provider: r.provider, project_id: r.project_id, title: r.title, icon_url: r.icon_url,
      instance_id: z.id, mc_version: z.mc_version,
      loader: r.project_type === "shader" ? "iris" : modLoader(z.loader),
      ready_version: null,
    });
    setTrialsVersion((v) => v + 1);
    notify({ kind: "ok", title: `Wecker für ${r.title} gestellt`,
             detail: `Der Launcher meldet sich, sobald es eine Fassung für ${z.mc_version} gibt.` });
  }

  function toggleQueue(r: SearchResult) {
    setQueue((q) => q.some((x) => x.project_id === r.project_id)
      ? q.filter((x) => x.project_id !== r.project_id) : [...q, r]);
  }

  async function runQueue() {
    const list = queue;
    setQueueRun({ done: 0, total: list.length });
    for (const [i, r] of list.entries()) {
      await install(r);
      setQueueRun({ done: i + 1, total: list.length });
    }
    setQueue([]);
    setQueueRun(null);
  }

  const empty = !loading && !results.length;

  function card(r: SearchResult, reason?: string) {
    const installed = installedIds.has(r.project_id) && type !== "modpack";
    const queued = queue.some((x) => x.project_id === r.project_id);
    const unfit = type !== "modpack" && inst ? unfitReason(r, inst.mc_version, inst.loader) : null;
    return (
      <article className={`card${installed ? " is-installed" : ""}${queued ? " is-queued" : ""}`}
               key={`${r.provider}-${r.project_id}`}>
        <div className="card__top">
          <ProjectIcon title={r.title} url={r.icon_url} size={42} />
          <div className="card__id">
            <h3 className="card__title u-truncate">{r.title}</h3>
            {r.author && <span className="card__author u-truncate">von {r.author}</span>}
          </div>
          <Badge tone={r.provider === "modrinth" ? "ok" : "warn"}>
            {r.provider === "modrinth" ? "Modrinth" : "CurseForge"}
          </Badge>
        </div>

        {reason && <p className="card__reason"><Icon name="spark" size={12} />{reason}</p>}
        <p className="card__desc u-clamp-2">{r.description}</p>

        <div className="card__meta">
          <span><Icon name="download" size={12} />{compact(r.downloads)}</span>
          <span><Icon name="clock" size={12} />{ago(r.updated_at)}</span>
          {r.server_side === "required" && <Badge>serverseitig</Badge>}
          {installed && <Badge tone="ok">installiert</Badge>}
          {alle && unfit && (
            <Badge tone="warn" title={`Laut Portal nicht für ${inst?.name}`}>{unfit}</Badge>
          )}
        </div>

        <div className="card__actions">
          {installed ? (
            <Button tone="ghost" size="sm" icon="check" disabled>Installiert</Button>
          ) : alle && unfit ? (
            <Button tone="outline" size="sm" icon="clock" onClick={() => void watch(r)}
                    title={`Melden, sobald es eine Fassung für ${inst?.mc_version} gibt`}>
              Benachrichtigen
            </Button>
          ) : (
            <Button tone="primary" size="sm" icon="download"
                    busy={installing === r.project_id}
                    onClick={() => void install(r)}>
              Installieren
            </Button>
          )}
          <Button tone="ghost" size="sm" onClick={() => setSelected(r)}>
            Details
          </Button>
          {type !== "modpack" && !installed && (
            <button className={`card__queue${queued ? " is-on" : ""}`} onClick={() => toggleQueue(r)}
                    aria-label={queued ? "Von der Sammelliste nehmen" : "Auf die Sammelliste"}
                    title={queued ? "Von der Sammelliste nehmen" : "Vormerken und später gesammelt installieren"}>
              <Icon name={queued ? "check" : "plus"} size={15} />
            </button>
          )}
        </div>
      </article>
    );
  }

  return (
    <>
      <header className="topbar">
        <div className="topbar__lead">
          <h1 className="topbar__title">Entdecken</h1>
        </div>

        <div className="topbar__search browse__search">
          <Icon name="search" size={16} />
          <input
            className="input" type="search" autoFocus
            placeholder={type === "shader" ? "Shaderpakete suchen, z. B. Complementary…" : "Modrinth und CurseForge durchsuchen…"}
            value={query} onChange={(e) => setQuery(e.target.value)}
            aria-label="Inhalte suchen"
          />
        </div>

        {type !== "modpack" && <label className="browse__target">
          <span>Ziel</span>
          <select className="input" value={target}
                  onChange={(e) => setTarget(e.target.value)}
                  aria-label="Zielinstanz">
            {instances.map((i) => (
              <option key={i.id} value={i.id}>
                {i.name} · {i.mc_version}
              </option>
            ))}
          </select>
        </label>}
      </header>

      <div className="browse__filters">
        <Segmented label="Inhaltstyp" value={type} onChange={setType} options={TYPES} />
        {type !== "modpack" && <Segmented label="Versionen" value={scope} onChange={setScope} options={SCOPES} />}
        <select className="input browse__sort" value={sort} aria-label="Sortierung"
                onChange={(e) => setSort(e.target.value as Sort)}>
          {SORTS.map((s) => <option key={s.value} value={s.value}>{s.label}</option>)}
        </select>
        {alle ? (
          <span className="browse__scope">{type === "modpack"
            ? "Modpacks werden als neue Instanz installiert"
            : <>alle Treffer, ungefiltert{inst && <> · „nicht für …“ heißt: passt nicht zu <strong>{inst.name}</strong> ({inst.mc_version})</>}</>}</span>
        ) : inst && (
          <span className="browse__scope">
            {type === "shader" ? "Shaderpakete für " : "gefiltert auf "}
            <strong>{inst.mc_version}</strong>
            {type === "shader" ? " · benötigt Iris oder OptiFine" : <> · <strong>{LOADER_LABEL[inst.loader] ?? inst.loader}</strong></>}
          </span>
        )}
      </div>

      <form className={`assist${ai?.configured ? "" : " is-off"}`} onSubmit={askAssistant}>
        <Icon name="spark" size={16} />
        <input
          className="input"
          placeholder={ai?.configured
            ? "Beschreib, was du suchst — z. B. „mehr Bildrate und Shader, muss mit Fabric laufen“"
            : "Assistenz-Suche: Schlüssel unter Einstellungen → Assistent hinterlegen"}
          value={wish}
          onChange={(e) => setWish(e.target.value)}
          disabled={!ai?.configured}
          aria-label="Wunsch beschreiben"
        />
        <Button tone="primary" size="sm" type="submit"
                busy={thinking} disabled={!ai?.configured || !wish.trim()}>
          Vorschlagen
        </Button>
      </form>

      {intent && (
        <div className="assist__read u-rise">
          <Icon name="spark" size={13} />
          <span>{intent.reading}</span>
          <div className="assist__chips">
            {intent.queries.map((q) => (
              <button key={q} className={`assist__chip${q === query ? " is-on" : ""}`}
                      onClick={() => setQuery(q)}>
                {q}
              </button>
            ))}
          </div>
          <button className="assist__x" onClick={() => { setIntent(null); setQuery(""); }}
                  aria-label="Vorschlag verwerfen">
            <Icon name="close" size={13} />
          </button>
        </div>
      )}

      <div className="browse u-scroll">
        {!showList && (
          <DiscoverHome inst={inst} type={type} installedIds={installedIds} card={card}
                        onOpen={setSelected} trialsVersion={trialsVersion}
                        onShowAll={(s) => { setSort(s); setListMode(true); }} />
        )}

        {showList && listMode && !query.trim() && !intent && (
          <button className="browse__back" onClick={() => { setListMode(false); setSort("relevance"); }}>
            <Icon name="chevron" size={14} /> Zur Startseite
          </button>
        )}

        {showList && loading && (
          <div className="browse__grid">
            {Array.from({ length: 6 }, (_, i) => <div className="skel" key={i} />)}
          </div>
        )}

        {showList && empty && (
          <Empty icon="compass" title="Keine Treffer"
                 detail={query
                   ? `Nichts gefunden für "${query}".`
                   : type === "shader" ? "Keine Shaderpakete für diese Minecraft-Version gefunden."
                   : "Tippe, um Mods, Resourcepacks, Shader und Datapacks zu durchsuchen."} />
        )}

        {showList && !loading && results.length > 0 && (
          <>
          <div className="browse__grid u-stagger">
            {results.map((r) => card(r))}
          </div>

          <nav className="browse__pager">
            <Button tone="ghost" icon="chevron" disabled={page === 0}
                    onClick={() => setPage((p) => Math.max(0, p - 1))}>
              Zurück
            </Button>
            <span className="browse__pager-info">
              Seite {page + 1} von {Math.max(1, Math.ceil(total / PER_PAGE))} · {compact(total)} Treffer
            </span>
            <Button tone="ghost" icon="chevron"
                    disabled={(page + 1) * PER_PAGE >= total}
                    onClick={() => setPage((p) => p + 1)}>
              Weiter
            </Button>
          </nav>
          </>
        )}
      </div>

      {queue.length > 0 && (
        <div className="qbar u-rise" role="region" aria-label="Sammelliste">
          <div className="qbar__icons">
            {queue.slice(0, 5).map((r) => <ProjectIcon key={r.project_id} title={r.title} url={r.icon_url} size={28} />)}
          </div>
          <div className="qbar__text">
            <strong>{queue.length} vorgemerkt</strong>
            <span className="u-truncate">{queue.map((r) => r.title).join(", ")}</span>
          </div>
          <Button tone="ghost" size="sm" disabled={!!queueRun} onClick={() => setQueue([])}>Leeren</Button>
          <Button tone="primary" size="sm" icon="download" busy={!!queueRun}
                  disabled={!inst} onClick={() => void runQueue()}>
            {queueRun ? `${queueRun.done}/${queueRun.total}` : `Alle in ${inst?.name ?? "…"} installieren`}
          </Button>
        </div>
      )}

      {selected && <Details item={selected} onClose={() => setSelected(null)}
                            instances={instances} target={target}
                            installing={installing === selected.project_id}
                            onInstall={(ziel, fassung) => void install(selected, ziel, fassung)}
                            onTry={(ziel, fassung) => void tryOut(selected, ziel, fassung)}
                            onWatch={(ziel) => void watch(selected, ziel)} />}
    </>
  );
}

/* ---- Detailblatt ----------------------------------------------------- */

function Details({ item, onClose, instances, target, installing, onInstall, onTry, onWatch }: {
  item: SearchResult; onClose: () => void;
  instances: Instance[]; target: string; installing: boolean;
  onInstall: (ziel: Instance | undefined, fassung: string | undefined) => void;
  onTry: (ziel: Instance | undefined, fassung: string | undefined) => void;
  onWatch: (ziel: Instance | undefined) => void;
}) {
  const pack = item.project_type === "modpack";
  const shader = item.project_type === "shader";
  const [ziel, setZiel] = useState(target);
  const [alleFassungen, setAlleFassungen] = useState(false);
  const [fassungen, setFassungen] = useState<ModVersion[] | null>(null);
  const [fassung, setFassung] = useState("");
  const inst = instances.find((i) => i.id === ziel);

  /* Fassungen passend zum Ziel -- oder alle, wenn der Nutzer es so will. */
  useEffect(() => {
    let weg = false;
    setFassungen(null);
    setFassung("");
    const mc = pack || alleFassungen ? null : inst?.mc_version ?? null;
    const loader = pack || shader || alleFassungen ? null : inst?.loader ?? null;
    api.mods.versions(item.project_id, mc, loader, item.provider)
      .then((v) => { if (!weg) { setFassungen(v); setFassung(v.find((x) => x.release_type === "release")?.version_id ?? v[0]?.version_id ?? ""); } })
      .catch(() => { if (!weg) setFassungen([]); });
    return () => { weg = true; };
  }, [item.project_id, item.provider, ziel, alleFassungen, pack, shader, inst?.mc_version, inst?.loader]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="sheet__scrim" onClick={onClose}>
      <aside className="sheet" onClick={(e) => e.stopPropagation()}
             role="dialog" aria-label={item.title}>
        <header className="sheet__head">
          <ProjectIcon title={item.title} url={item.icon_url} size={42} />
          <div className="card__id">
            <h2>{item.title}</h2>
            <span className="card__author">von {item.author}</span>
          </div>
          <button className="sheet__x" onClick={onClose} aria-label="Schliessen">
            <Icon name="close" size={16} />
          </button>
        </header>

        <p className="sheet__desc">{item.description}</p>

        <ProjectBody provider={item.provider} projectId={item.project_id} />

        <dl className="sheet__facts">
          <div><dt>Downloads</dt><dd>{compact(item.downloads)}</dd></div>
          <div><dt>Folgen</dt><dd>{compact(item.follows)}</dd></div>
          <div><dt>Aktualisiert</dt><dd>{ago(item.updated_at)}</dd></div>
          <div><dt>Lizenz</dt><dd>{item.license ?? "unbekannt"}</dd></div>
          <div><dt>Client</dt><dd>{item.client_side}</dd></div>
          <div><dt>Server</dt><dd>{item.server_side}</dd></div>
        </dl>

        <section className="sheet__install">
          {!pack && (
            <label>
              <span>Ziel</span>
              <select className="input" value={ziel} onChange={(e) => setZiel(e.target.value)}>
                {instances.map((i) => (
                  <option key={i.id} value={i.id}>{i.name} · {i.mc_version} · {LOADER_LABEL[i.loader] ?? i.loader}</option>
                ))}
              </select>
            </label>
          )}
          <label>
            <span>Fassung</span>
            <select className="input" value={fassung} disabled={!fassungen?.length}
                    onChange={(e) => setFassung(e.target.value)}>
              {fassungen === null && <option>wird geladen…</option>}
              {fassungen?.length === 0 && <option>keine passende Fassung</option>}
              {fassungen?.map((v) => (
                <option key={v.version_id} value={v.version_id}>
                  {v.version_number} · {v.game_versions.slice(-2).join(", ")}
                  {v.release_type !== "release" ? ` · ${v.release_type}` : ""}
                </option>
              ))}
            </select>
          </label>
          {!pack && (
            <label className="sheet__check">
              <input type="checkbox" checked={alleFassungen}
                     onChange={(e) => setAlleFassungen(e.target.checked)} />
              <span>Auch Fassungen für andere Versionen zeigen</span>
            </label>
          )}
          <Button tone="primary" icon="download" busy={installing}
                  disabled={!fassung || fassungen === null || (!pack && !inst)}
                  onClick={() => onInstall(inst, fassung)}>
            {pack ? "Als neue Instanz installieren" : `In ${inst?.name ?? "…"} installieren`}
          </Button>
          {!pack && !shader && item.project_type === "mod" && (
            <Button tone="outline" icon="spark" disabled={installing || !fassung || fassungen === null || !inst}
                    title="Installieren und später mit einem Klick samt Abhängigkeiten wieder entfernen"
                    onClick={() => onTry(inst, fassung)}>
              Auf Probe installieren
            </Button>
          )}
          {!pack && fassungen?.length === 0 && !alleFassungen && inst && (
            <Button tone="outline" icon="clock" onClick={() => onWatch(inst)}>
              Benachrichtigen, sobald es sie für {inst.mc_version} gibt
            </Button>
          )}
        </section>

        <div className="sheet__chips">
          {/* Nur die neuesten Releases -- sonst stehen hier Hunderte Snapshots. */}
          {item.game_versions.filter((v) => /^\d+(\.\d+)+$/.test(v)).slice(-12).reverse()
            .map((v) => <Badge key={v}>{v}</Badge>)}
          {item.game_versions.length > 12 && <Badge>… und ältere</Badge>}
          {item.loaders.map((l) => <Badge key={l} tone="accent">{l}</Badge>)}
        </div>
      </aside>
    </div>
  );
}
