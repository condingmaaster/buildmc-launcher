import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../lib/api";
import { watchLog } from "../lib/liveLog";
import { useApp } from "../lib/store";
import { Icon } from "../components/Icon";
import { ProjectIcon } from "../components/Avatar";
import { Badge, Button, Empty, Meter, Segmented, Stat, Switch } from "../components/ui";
import { LOADER_LABEL, ago, bytes, num, playtime } from "../lib/format";
import type { CrashDiagnosis, ModDiff, ModDiffEntry, ModProfile, ModProblem, InstServer, ConfigFile, CrashReport, DataPack, Instance, InstalledMod, Loader, LoaderVersion as LoaderVersionEntry, PackFile, Screenshot, LogFile, LogContent, WorldStats, Schematic, Snapshot, StorageEntry, Telemetry, World, WorldBackup, WorldInfo } from "../lib/types";
import "./instance.css";
import { BlockedFiles } from "./BlockedFiles";
import { GroupBar, GroupTag, UNGROUPED, groupKey } from "./ModGroups";

type Tab = "mods" | "konsole" | "diagnose" | "leistung" | "welten" | "statistik" | "vorlagen" | "pakete" | "konfig" | "server" | "speicher" | "protokolle" | "notizen" | "screenshots" | "sicherungen" | "einstellungen";

export function InstanceDetail({ id }: { id: string }) {
  const inst = useApp((s) => s.instances.find((i) => i.id === id));
  const running = useApp((s) => s.running.some((r) => r.instance_id === id));
  const go = useApp((s) => s.go);
  const notify = useApp((s) => s.notify);
  const startInstance = useApp((s) => s.startInstance);
  const stopInstance = useApp((s) => s.stopInstance);
  const [tab, setTab] = useState<Tab>("mods");

  /* .mrpack für die Modrinth App: Mods als Verweis oder mitgepackt, dazu Einstellungen und Konfiguration. */
  async function exportModrinth() {
    try {
      const path = await api.modpacks.exportModrinth(id);
      notify({ kind: "ok", title: "Für Modrinth exportiert", detail: `${path} — in der Modrinth App: Instanz hinzufügen → Aus Datei importieren.` });
    } catch (e) {
      notify({ kind: "risk", title: "Export fehlgeschlagen", detail: String(e) });
    }
  }

  if (!inst) {
    return <Empty icon="warn" title="Instanz nicht gefunden"
                  action={<Button onClick={() => go({ name: "library" })}>Zur Bibliothek</Button>} />;
  }

  return (
    <>
      <header className="topbar">
        <button className="back" onClick={() => go({ name: "library" })} aria-label="Zurück">
          <Icon name="chevron" size={17} />
        </button>
        <div className="topbar__lead">
          <h1 className="topbar__title u-truncate">{inst.name}</h1>
          <Badge tone="accent">{inst.mc_version}</Badge>
          <Badge>{LOADER_LABEL[inst.loader]}</Badge>
          {running && <Badge tone="ok"><span className="live" />Läuft</Badge>}
        </div>

        <div className="topbar__spacer" />

        <Button icon="folder" onClick={() => void api.instances.openFolder(id)}>Ordner</Button>
        <Button icon="folder" onClick={() => void exportModrinth()}>Für Modrinth exportieren</Button>
        <Button tone={running ? "outline" : "primary"} icon={running ? "stop" : "play"}
                onClick={() => void (running ? stopInstance(id) : startInstance(id))}>
          {running ? "Beenden" : "Spielen"}
        </Button>
      </header>

      <div className="inst__stats">
        <Stat label="Spielzeit" value={playtime(inst.play_seconds ?? 0)} />
        <Stat label="Starts" value={num(inst.launch_count ?? 0)} />
        <Stat label="Mods" value={num(inst.mods.length)} />
        <Stat label="Zuletzt" value={ago(inst.last_played)} />
        <Stat label="Arbeitsspeicher" value={`${(inst.max_ram / 1024).toFixed(1)} GB`}
              sub={`min. ${(inst.min_ram / 1024).toFixed(1)} GB`} />
      </div>

      <nav className="inst__tabs">
        <Segmented
          label="Bereich" value={tab} onChange={setTab}
          options={[
            { value: "mods",           label: "Mods", icon: "puzzle" },
            { value: "konsole",        label: "Konsole", icon: "list" },
            { value: "diagnose",       label: "Diagnose", icon: "warn" },
            { value: "leistung",       label: "Leistung", icon: "chip" },
            { value: "welten",         label: "Welten", icon: "folder" },
            { value: "statistik",     label: "Statistik", icon: "chip" },
            { value: "vorlagen",      label: "Bauvorlagen", icon: "grid" },
            { value: "pakete",        label: "Pakete", icon: "grid" },
            { value: "konfig",         label: "Konfig", icon: "gear" },
            { value: "server",         label: "Server", icon: "server" },
            { value: "speicher",      label: "Speicher", icon: "chip" },
            { value: "protokolle",   label: "Protokolle", icon: "list" },
            { value: "notizen",       label: "Notizen", icon: "list" },
            { value: "screenshots",   label: "Screenshots", icon: "camera" },
            { value: "sicherungen",    label: "Sicherungen", icon: "camera" },
            { value: "einstellungen",  label: "Einstellungen", icon: "gear" },
          ]}
        />
      </nav>

      <div className="inst u-scroll">
        {tab === "mods"          && <Mods id={id} notify={notify} />}
        {tab === "konsole"       && <Console id={id} running={running} />}
        {tab === "diagnose"      && <Diagnose id={id} />}
        {tab === "leistung"      && <Performance id={id} running={running} />}
        {tab === "welten"        && <Worlds id={id} running={running} notify={notify} />}
        {tab === "statistik"     && <Stats id={id} />}
        {tab === "vorlagen"      && <Schematics id={id} running={running} notify={notify} />}
        {tab === "pakete"        && <Packs id={id} running={running} notify={notify} />}
        {tab === "konfig"        && <ConfigEditor id={id} running={running} notify={notify} />}
        {tab === "server"        && <ServerList id={id} running={running} notify={notify} />}
        {tab === "speicher"      && <Storage id={id} running={running} notify={notify} />}
        {tab === "protokolle"    && <LogViewer id={id} />}
        {tab === "notizen"       && <Notes id={id} notify={notify} />}
        {tab === "screenshots"   && <Screenshots id={id} notify={notify} />}
        {tab === "sicherungen"   && <Snapshots id={id} notify={notify} />}
        {tab === "einstellungen" && <InstanceSettings id={id} />}
      </div>
    </>
  );
}

/* ---- Mods ------------------------------------------------------------ */

/* Mod-Profile: benannte Zustände (welche Mods an/aus), Wechsel per Klick. */
function ModProfiles({ id, running, notify, onChanged }: {
  id: string; running: boolean; notify: (n: { kind: "ok" | "risk" | "info"; title: string; detail?: string }) => void; onChanged: () => void;
}) {
  const [list, setList] = useState<ModProfile[]>([]);
  const [name, setName] = useState("");
  const reload = () => void api.modCheck.profiles(id).then(setList).catch((e) =>
    notify({ kind: "risk", title: "Profile ließen sich nicht lesen", detail: String(e) }));
  useEffect(reload, [id]);

  async function save() {
    try {
      await api.modCheck.saveProfile(id, name);
      notify({ kind: "ok", title: `Profil „${name.trim()}“ gespeichert` });
      setName("");
      reload();
    } catch (e) {
      notify({ kind: "risk", title: "Speichern fehlgeschlagen", detail: String(e) });
    }
  }
  async function apply(p: ModProfile) {
    try {
      const r = await api.modCheck.applyProfile(id, p.name);
      const parts = [`${r.enabled} eingeschaltet`, `${r.disabled} ausgeschaltet`];
      if (r.unknown) parts.push(`${r.unknown} unverändert (nicht im Profil)`);
      if (r.missing) parts.push(`${r.missing} Datei(en) des Profils fehlen`);
      notify({ kind: "ok", title: `Profil „${p.name}“ angewendet`, detail: parts.join(" · ") });
      onChanged();
    } catch (e) {
      notify({ kind: "risk", title: "Anwenden fehlgeschlagen", detail: String(e) });
    }
  }
  async function remove(p: ModProfile) {
    try {
      await api.modCheck.deleteProfile(id, p.name);
      reload();
    } catch (e) {
      notify({ kind: "risk", title: "Löschen fehlgeschlagen", detail: String(e) });
    }
  }

  return (
    <div className="modcmp" role="region" aria-label="Mod-Profile">
      <div className="modcmp__bar">
        <input className="input" value={name} maxLength={60} placeholder="Neues Profil aus dem aktuellen Zustand …"
               aria-label="Profilname" onChange={(e) => setName(e.target.value)} />
        <Button size="sm" tone="primary" disabled={!name.trim()} onClick={() => void save()}>Speichern</Button>
      </div>
      {list.length === 0 ? (
        <p className="mod__file">Noch keine Profile. Schalte Mods nach Wunsch an oder aus und speichere den Zustand, z. B. „Leicht“ oder „Mit Shadern“.</p>
      ) : (
        <ul className="modcmp__group">
          {list.map((p) => (
            <li key={p.name}>
              <span className="u-truncate"><strong>{p.name}</strong> <span className="mod__file">{p.on.length} an · {p.off.length} aus</span></span>
              <span>
                <Button size="sm" disabled={running} onClick={() => void apply(p)}>Anwenden</Button>{" "}
                <Button size="sm" onClick={() => void remove(p)}>Löschen</Button>
              </span>
            </li>
          ))}
        </ul>
      )}
      <p className="mod__file">Ein Profil schaltet nur um (nichts wird gelöscht oder geladen). Mods, die das Profil nicht kennt, bleiben unverändert.</p>
    </div>
  );
}

/* Vergleich dieser Instanz (links) mit einer anderen (rechts); Mods lassen sich in diese Instanz übernehmen. */
function ModCompare({ id, notify, onChanged }: { id: string; notify: (t: any) => void; onChanged: () => void }) {
  const instances = useApp((s) => s.instances);
  const running = useApp((s) => s.running.some((r) => r.instance_id === id));
  const others = instances.filter((i) => i.id !== id);
  const [other, setOther] = useState(others[0]?.id ?? "");
  const [diff, setDiff] = useState<ModDiff | null>(null);
  const [busy, setBusy] = useState(false);

  async function run(target = other) {
    if (!target) return;
    setBusy(true);
    try {
      setDiff(await api.modCheck.compare(id, target));
    } catch (e) {
      setDiff(null);
      notify({ kind: "risk", title: "Vergleich fehlgeschlagen", detail: String(e) });
    } finally {
      setBusy(false);
    }
  }

  async function take(e: ModDiffEntry) {
    if (!e.filename_b) return;
    try {
      await api.modCheck.copy(other, id, e.filename_b);
      notify({ kind: "ok", title: `${e.name} übernommen` });
      onChanged();
      await run();
    } catch (err) {
      notify({ kind: "risk", title: "Übernehmen fehlgeschlagen", detail: String(err) });
    }
  }

  if (!others.length) return <div className="modcmp"><p className="mod__file">Es gibt keine weitere Instanz zum Vergleichen.</p></div>;

  const group = (title: string, list: ModDiffEntry[], canTake: boolean) => list.length > 0 && (
    <div>
      <p className="pane__lead">{title} ({list.length})</p>
      <ul className="modcmp__group">
        {list.map((e) => (
          <li key={`${e.filename_a}|${e.filename_b}`}>
            <span className="u-truncate">
              <strong>{e.name}</strong>{" "}
              <span className="mod__file">
                {e.version_a && e.version_b ? `${e.version_a}${e.enabled_a ? "" : " (aus)"} ↔ ${e.version_b}${e.enabled_b ? "" : " (aus)"}` : e.version_a ?? e.version_b}
              </span>
            </span>
            {canTake && e.filename_b && (
              <Button size="sm" disabled={running} onClick={() => void take(e)}>Übernehmen</Button>
            )}
          </li>
        ))}
      </ul>
    </div>
  );

  return (
    <div className="modcmp" role="region" aria-label="Mod-Vergleich">
      <div className="modcmp__bar">
        <span>Vergleichen mit</span>
        <select className="input" value={other} aria-label="Andere Instanz"
                onChange={(e) => { setOther(e.target.value); setDiff(null); }}>
          {others.map((i) => <option key={i.id} value={i.id}>{i.name}</option>)}
        </select>
        <Button size="sm" tone="primary" busy={busy} onClick={() => void run()}>Vergleichen</Button>
      </div>
      {diff && (
        <>
          <p className="mod__file">
            {diff.same} gleich · {diff.only_a.length} nur hier · {diff.only_b.length} nur dort · {diff.different.length} abweichend
          </p>
          {group("Nur in dieser Instanz", diff.only_a, false)}
          {group("Nur in der anderen Instanz", diff.only_b, true)}
          {group("Unterschiedliche Fassung oder Zustand (hier ↔ dort)", diff.different, false)}
          {diff.only_a.length + diff.only_b.length + diff.different.length === 0 && (
            <p className="mod__file">Beide Instanzen haben dieselben Mods.</p>
          )}
          <p className="mod__file">„Übernehmen“ kopiert eine Mod, die hier fehlt, aus der anderen Instanz. Abweichende Fassungen werden nur angezeigt. Der Loader und die Minecraft-Fassung werden nicht geprüft.</p>
        </>
      )}
    </div>
  );
}

function Mods({ id, notify }: { id: string; notify: (t: any) => void }) {
  const running = useApp((s) => s.running.some((r) => r.instance_id === id));
  const [mods, setMods] = useState<InstalledMod[] | null>(null);
  const [filter, setFilter] = useState("");
  const [problems, setProblems] = useState<ModProblem[] | null>(null);
  const [checking, setChecking] = useState(false);
  const [cmpOpen, setCmpOpen] = useState(false);
  const [profOpen, setProfOpen] = useState(false);
  const [groups, setGroups] = useState<Record<string, string>>({});
  const [group, setGroup] = useState<string | null>(null);
  const [groupBusy, setGroupBusy] = useState(false);

  useEffect(() => { void api.mods.groups(id).then(setGroups).catch(() => setGroups({})); }, [id]);

  async function setModGroup(m: InstalledMod, name: string) {
    try {
      setGroups(await api.mods.setGroup(id, groupKey(m), name));
    } catch (e) {
      notify({ kind: "risk", title: "Gruppe ließ sich nicht setzen", detail: String(e) });
    }
  }

  /** Schaltet alle Mods einer Gruppe auf denselben Stand. */
  async function toggleGroup(name: string, on: boolean) {
    if (!mods) return;
    setGroupBusy(true);
    let n = 0;
    try {
      for (const m of mods) {
        if (groups[groupKey(m)] === name && m.enabled !== on) {
          await api.mods.toggle(id, m.filename);
          n += 1;
        }
      }
      notify({ kind: "ok", title: `${name}: ${n} Mod${n === 1 ? "" : "s"} ${on ? "eingeschaltet" : "ausgeschaltet"}` });
    } catch (e) {
      notify({ kind: "risk", title: "Nicht alle Mods ließen sich umschalten", detail: String(e) });
    } finally {
      setGroupBusy(false);
      setProblems(null);
      load();
    }
  }

  async function runCheck() {
    setChecking(true);
    try {
      setProblems(await api.modCheck.run(id));
    } catch (e) {
      notify({ kind: "risk", title: "Prüfung fehlgeschlagen", detail: String(e) });
    } finally {
      setChecking(false);
    }
  }

  async function copyList() {
    try {
      const text = await api.modCheck.exportList(id, false);
      await navigator.clipboard.writeText(text);
      notify({ kind: "ok", title: "Mod-Liste kopiert", detail: "Als Markdown, z. B. für Discord oder Foren." });
    } catch (e) {
      notify({ kind: "risk", title: "Kopieren fehlgeschlagen", detail: String(e) });
    }
  }

  const go = useApp((s) => s.go);
  const load = () => void api.mods.installed(id).then(setMods).catch((e) => {
    setMods([]);
    notify({ kind: "risk", title: "Mods ließen sich nicht lesen", detail: String(e) });
  });
  useEffect(load, [id]);

  /* Direkt nach "Entdecken", mit dieser Instanz als Ziel. */
  const add = () => go({ name: "browse", target: id });

  if (!mods) return <div className="inst__load"><span className="btn__spin" /></div>;
  if (!mods.length) {
    return <>
      <BlockedFiles id={id} notify={notify} onAdded={load} />
      <Empty icon="puzzle" title="Keine Mods installiert"
             detail="Unter „Entdecken“ findest du Mods für diese Instanz."
             action={<Button tone="primary" icon="plus" onClick={add}>Mods hinzufügen</Button>} />
    </>;
  }

  const groupNames = [...new Set(Object.values(groups))].sort((a, b) => a.localeCompare(b));
  const shown = mods
    .filter((m) => !filter || m.name.toLowerCase().includes(filter.toLowerCase()))
    .filter((m) => group === null || (groups[groupKey(m)] ?? UNGROUPED) === group);
  const outdated = mods.filter((m) => m.update_available);

  return (
    <section className="pane">
      <div className="pane__bar">
        <input className="input" type="search" placeholder="Mods filtern…"
               value={filter} onChange={(e) => setFilter(e.target.value)}
               aria-label="Mods filtern" />
        <Button size="sm" icon="plus" onClick={add}>Hinzufügen</Button>
        <Button size="sm" icon="check" busy={checking} onClick={() => void runCheck()}>Prüfen</Button>
        <Button size="sm" icon="puzzle" onClick={() => setCmpOpen((v) => !v)}>Vergleichen</Button>
        <Button size="sm" icon="check" onClick={() => void copyList()}>Liste kopieren</Button>
        <Button size="sm" icon="list" onClick={() => setProfOpen((v) => !v)}>Profile</Button>
        {outdated.length > 0 && (
          <Button tone="primary" size="sm" icon="refresh"
                  onClick={() => void api.mods.updateAll(id).then(() => {
                    notify({ kind: "ok", title: `${outdated.length} Mods aktualisiert` });
                    load();
                  }).catch((e) => notify({ kind: "risk", title: "Aktualisieren fehlgeschlagen", detail: String(e) }))}>
            {outdated.length} Update{outdated.length === 1 ? "" : "s"}
          </Button>
        )}
      </div>

      <BlockedFiles id={id} notify={notify} onAdded={load} />
      <GroupBar mods={mods} groups={groups} active={group} setActive={setGroup}
                onToggleGroup={(g, on) => void toggleGroup(g, on)} busy={groupBusy || running} />
      {profOpen && <ModProfiles id={id} running={running} notify={notify} onChanged={load} />}
      {cmpOpen && <ModCompare id={id} notify={notify} onChanged={load} />}

      {problems && (
        <div className="modcheck" role="status">
          {problems.length === 0 ? (
            <p className="mod__file">Alles in Ordnung: keine fehlenden Abhängigkeiten, keine doppelten Mods, kein falscher Loader.</p>
          ) : (
            <>
              <p className="pane__lead">{problems.length} Auffälligkeit{problems.length === 1 ? "" : "en"} gefunden:</p>
              <ul className="modcheck__list">
                {problems.map((p, i) => (
                  <li key={`${p.kind}:${p.filename}:${i}`}>
                    <Badge tone={p.kind === "duplicate" ? "warn" : "risk"}>
                      {p.kind === "missing_dependency" ? "Fehlt" : p.kind === "duplicate" ? "Doppelt" : p.kind === "unreadable" ? "Defekt" : "Loader"}
                    </Badge>{" "}
                    <strong>{p.name}</strong> – {p.message}
                  </li>
                ))}
              </ul>
            </>
          )}
          <p className="mod__file">Geprüft werden nur aktivierte Mods; Versionsbereiche werden nicht verglichen.</p>
        </div>
      )}

      <ul className="modlist u-stagger">
        {shown.map((m) => (
          <li className={`mod${m.enabled ? "" : " is-off"}`} key={m.filename}>
            <ProjectIcon title={m.name} url={m.icon_url} size={34} />

            <div className="mod__id">
              <span className="mod__name u-truncate">{m.name}</span>
              <span className="mod__file u-truncate">{m.filename}</span>
            </div>

            <div className="mod__tags">
              <GroupTag value={groups[groupKey(m)]} names={groupNames} onSet={(g) => void setModGroup(m, g)} />
              {m.update_available && (
                <Badge tone="warn" title={`Neu: ${m.update_available}`}>
                  <Icon name="refresh" size={11} />{m.update_available}
                </Badge>
              )}
              {m.depends_on.length > 0 && (
                <Badge title={`Benötigt: ${m.depends_on.join(", ")}`}>
                  <Icon name="puzzle" size={11} />{m.depends_on.length}
                </Badge>
              )}
              <span className="mod__size">{bytes(m.size_bytes)}</span>
            </div>

            <Switch checked={m.enabled} label={`${m.name} aktivieren`}
                    onChange={() => void api.mods.toggle(id, m.filename).then(() => { setProblems(null); load(); })
                      .catch((e) => notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) }))} />

            <button className="mod__x" aria-label={`${m.name} entfernen`}
                    onClick={() => void api.mods.remove(id, m.filename).then(() => { setProblems(null); load(); })
                      .catch((e) => notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) }))}>
              <Icon name="trash" size={15} />
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

/* ---- Leistung -------------------------------------------------------- */

function Performance({ id, running }: { id: string; running: boolean }) {
  const live = useApp((s) => s.telemetry);
  const [flags, setFlags] = useState<string[]>([]);
  const [local, setLocal] = useState<Telemetry | null>(null);

  useEffect(() => {
    void api.launch.suggestFlags(id).then(setFlags).catch(() => setFlags([]));
    if (!running) return;
    void api.launch.telemetry(id).then(setLocal).catch(() => {});
  }, [id, running]);

  const t = live?.instance_id === id ? live : local;

  if (!running) {
    return (
      <section className="pane">
        <Empty icon="chip" title="Instanz läuft nicht"
               detail="Live-Werte zu Speicher, CPU und Garbage Collection erscheinen, sobald das Spiel läuft." />
        <FlagBox flags={flags} />
      </section>
    );
  }

  return (
    <section className="pane">
      {t && (
        <>
          <div className="gauges">
            <Gauge label="Arbeitsspeicher" value={t.rss_bytes} max={t.max_bytes}
                   text={`${bytes(t.rss_bytes)} / ${bytes(t.max_bytes)}`} />
            <Gauge label="Prozessorlast" value={t.cpu_percent} max={100}
                   text={`${t.cpu_percent.toFixed(0)} %`} />
          </div>
          <div className="inst__stats inst__stats--inset">
            <Stat label="Laufzeit" value={playtime(t.uptime_seconds)} />
            <Stat label="Zugewiesen" value={bytes(t.max_bytes)} />
          </div>
          <p className="perf__note">
            Gemessen wird der Prozess von außen. Die Java-Halde und die Pausen
            des Garbage Collectors stehen hier nicht — dafür bräuchte es eine
            Anbindung im Spiel selbst.
          </p>
        </>
      )}
      <FlagBox flags={flags} />
    </section>
  );
}

function Gauge({ label, value, max, text }: {
  label: string; value: number; max: number; text: string;
}) {
  const pct = max ? (value / max) * 100 : 0;
  const tone = pct > 88 ? "risk" : pct > 70 ? "warn" : "accent";
  return (
    <div className="gauge">
      <div className="gauge__head">
        <span>{label}</span>
        <strong>{text}</strong>
      </div>
      <Meter value={value} max={max} tone={tone} label={label} />
    </div>
  );
}

function FlagBox({ flags }: { flags: string[] }) {
  if (!flags.length) return null;
  return (
    <div className="flags">
      <h3 className="flags__title">Empfohlene JVM-Schalter</h3>
      <p className="flags__note">
        Abgeleitet aus Arbeitsspeicher, Minecraft-Version und Anzahl der Mods.
      </p>
      <code className="flags__code">{flags.join(" ")}</code>
    </div>
  );
}

/* ---- Sicherungen ----------------------------------------------------- */

function Snapshots({ id, notify }: { id: string; notify: (t: any) => void }) {
  const [list, setList] = useState<Snapshot[] | null>(null);
  const [busy, setBusy] = useState(false);

  const load = () => void api.snapshots.list(id).then(setList).catch(() => setList([]));
  useEffect(load, [id]);

  async function create() {
    setBusy(true);
    try {
      await api.snapshots.create(id, `Manuell ${new Date().toLocaleString("de-DE")}`, true);
      notify({ kind: "ok", title: "Sicherung angelegt" });
      load();
    } finally { setBusy(false); }
  }

  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">
          Eine Sicherung friert Mods, Konfigurationen und wahlweise die Welten ein.
        </p>
        <Button tone="primary" size="sm" icon="camera" busy={busy} onClick={() => void create()}>
          Jetzt sichern
        </Button>
      </div>

      {list && !list.length && (
        <Empty icon="camera" title="Noch keine Sicherung"
               detail="Lege eine an, bevor du größere Änderungen an den Mods vornimmst." />
      )}

      <ul className="snaps u-stagger">
        {list?.map((s) => (
          <li className="snap" key={s.id}>
            <Icon name="camera" size={16} />
            <div className="mod__id">
              <span className="mod__name u-truncate">{s.label}</span>
              <span className="mod__file">
                {ago(s.created_at)} · {bytes(s.size_bytes)}
                {s.includes_worlds ? " · mit Welten" : ""}
                {s.automatic ? " · automatisch" : ""}
              </span>
            </div>
            <Button size="sm" icon="refresh"
                    onClick={() => void api.snapshots.restore(s.id)}>
              Zurücksetzen
            </Button>
            <button className="mod__x" aria-label="Sicherung löschen"
                    onClick={() => void api.snapshots.remove(s.id).then(load)}>
              <Icon name="trash" size={15} />
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

/* ---- Welten ------------------------------------------------------------ */

const GAME_MODES: Record<string, string> = { survival: "Überleben", creative: "Kreativ", adventure: "Abenteuer", spectator: "Zuschauer" };
const DIFFICULTIES: Record<string, string> = { peaceful: "Friedlich", easy: "Leicht", normal: "Normal", hard: "Schwer" };

function worldInfoLine(i: WorldInfo): string {
  return [
    i.level_name && `„${i.level_name}“`,
    GAME_MODES[i.game_mode] ?? "Modus unbekannt",
    DIFFICULTIES[i.difficulty],
    i.hardcore && "Hardcore",
    i.cheats && "Cheats an",
    i.version && `Version ${i.version}`,
    i.seed !== null && `Seed ${i.seed}`,
  ].filter(Boolean).join(" · ");
}

function Worlds({ id, running, notify }: { id: string; running: boolean; notify: (t: any) => void }) {
  const startInstance = useApp((s) => s.startInstance);
  const [list, setList] = useState<World[] | null>(null);
  const [backups, setBackups] = useState<WorldBackup[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirmDel, setConfirmDel] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<{ folder: string; value: string } | null>(null);
  const [infos, setInfos] = useState<Record<string, WorldInfo | string>>({});
  const [icons, setIcons] = useState<Record<string, string>>({});

  async function toggleInfo(folder: string) {
    if (infos[folder]) {
      setInfos(({ [folder]: _gone, ...rest }) => rest);
      return;
    }
    try {
      const i = await api.worlds.info(id, folder);
      setInfos((m) => ({ ...m, [folder]: i }));
    } catch (e) {
      setInfos((m) => ({ ...m, [folder]: String(e) }));
    }
  }

  const load = () => {
    void api.worlds.list(id).then((l) => {
      setList(l);
      for (const w of l) {
        if (!w.valid) continue;
        void api.worlds.icon(id, w.folder).then((u) => {
          if (u) setIcons((m) => ({ ...m, [w.folder]: u }));
        }).catch(() => {});
      }
    }).catch(() => setList([]));
    void api.worlds.backups(id).then(setBackups).catch(() => setBackups([]));
  };
  useEffect(load, [id]);

  async function act(key: string, fn: () => Promise<unknown>, ok: string) {
    setBusy(key);
    try {
      await fn();
      notify({ kind: "ok", title: ok });
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      setBusy(null);
      setConfirmDel(null);
      load();
    }
  }

  const when = (s: number) => (s ? ago(new Date(s * 1000).toISOString()) : "unbekannt");

  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">
          Jede Welt lässt sich einzeln sichern, duplizieren und löschen. Vor dem Löschen und Wiederherstellen
          wird automatisch gesichert.
        </p>
        <Button icon="folder" disabled={running || !list?.some((w) => w.valid)} busy={busy === "all"}
                onClick={() => void act("all", async () => {
                  const r = await api.worlds.backupAll(id);
                  if (r.failed.length) throw new Error(`${r.done.length} gesichert, nicht gesichert: ${r.failed.join(", ")}`);
                }, "Alle Welten gesichert")}>Alle sichern</Button>
        <Button icon="folder" disabled={running} busy={busy === "import"} onClick={() => void act("import", async () => {
          const path = await api.packFiles.pick();
          if (!path) return;
          await api.worlds.import(id, path);
        }, "Welt importiert")}>Welt importieren</Button>
      </div>
      {running && (
        <p className="pane__lead">Die Instanz läuft – Duplizieren, Löschen und Wiederherstellen sind gesperrt.</p>
      )}

      {list && !list.length && (
        <Empty icon="folder" title="Noch keine Welt" detail="Sobald du in dieser Instanz spielst, erscheinen die Welten hier." />
      )}

      <ul className="snaps u-stagger">
        {list?.map((w) => (
          <li className="snap" key={w.folder}>
            {icons[w.folder]
              ? <img src={icons[w.folder]} alt="" width={32} height={32} style={{ imageRendering: "pixelated", borderRadius: 4, flex: "none" }} />
              : <Icon name="folder" size={16} />}
            <div className="mod__id">
              <span className="mod__name u-truncate">{w.folder}</span>
              <span className="mod__file">
                {bytes(w.size_bytes)} · zuletzt {when(w.modified)}{w.valid ? "" : " · keine level.dat"}
              </span>
              {infos[w.folder] && (
                <span className="mod__file">
                  {typeof infos[w.folder] === "string" ? String(infos[w.folder]) : worldInfoLine(infos[w.folder] as WorldInfo)}
                </span>
              )}
            </div>
            {w.valid && (
              <Button size="sm" icon="play" disabled={running}
                      onClick={() => void startInstance(id, { kind: "world", folder: w.folder })}>
                Spielen
              </Button>
            )}
            {w.valid && (
              <Button size="sm" icon="list" onClick={() => void toggleInfo(w.folder)}>
                {infos[w.folder] ? "Weniger" : "Info"}
              </Button>
            )}
            <Button size="sm" icon="camera" disabled={running} busy={busy === `b:${w.folder}`}
                    onClick={() => void act(`b:${w.folder}`, () => api.worlds.backup(id, w.folder), "Welt gesichert")}>
              Sichern
            </Button>
            <Button size="sm" icon="clone" disabled={running} busy={busy === `d:${w.folder}`}
                    onClick={() => void act(`d:${w.folder}`, () => api.worlds.duplicate(id, w.folder), "Welt dupliziert")}>
              Duplizieren
            </Button>
            {renaming?.folder === w.folder ? (
              <>
                <input className="input" aria-label="Neuer Weltname" autoFocus maxLength={64} value={renaming.value}
                       onChange={(e) => setRenaming({ folder: w.folder, value: e.target.value })}
                       onKeyDown={(e) => { if (e.key === "Escape") setRenaming(null); }} />
                <Button size="sm" icon="check" disabled={running} busy={busy === `n:${w.folder}`}
                        onClick={() => void act(`n:${w.folder}`, async () => {
                          await api.worlds.rename(id, w.folder, renaming.value);
                          setRenaming(null);
                        }, "Welt umbenannt")}>
                  Speichern
                </Button>
              </>
            ) : (
              <Button size="sm" icon="list" disabled={running}
                      onClick={() => setRenaming({ folder: w.folder, value: w.folder })}>
                Umbenennen
              </Button>
            )}
            {confirmDel === w.folder ? (
              <Button size="sm" tone="danger" icon="trash" disabled={running} busy={busy === `x:${w.folder}`}
                      onClick={() => void act(`x:${w.folder}`, () => api.worlds.remove(id, w.folder), "Welt gelöscht (Sicherung liegt bereit)")}>
                Wirklich löschen
              </Button>
            ) : (
              <button className="mod__x" aria-label={`Welt ${w.folder} löschen`} disabled={running}
                      onClick={() => setConfirmDel(w.folder)}>
                <Icon name="trash" size={15} />
              </button>
            )}
          </li>
        ))}
      </ul>

      {backups.length > 0 && (
        <>
          <p className="pane__lead">Weltsicherungen</p>
          <ul className="snaps">
            {backups.map((b) => (
              <li className="snap" key={b.file}>
                <Icon name="camera" size={16} />
                <div className="mod__id">
                  <span className="mod__name u-truncate">{b.world}</span>
                  <span className="mod__file">{when(b.created)} · {bytes(b.size_bytes)}</span>
                </div>
                <Button size="sm" icon="refresh" disabled={running} busy={busy === `r:${b.file}`}
                        onClick={() => void act(`r:${b.file}`, () => api.worlds.restore(id, b.file), "Welt wiederhergestellt")}>
                  Wiederherstellen
                </Button>
                <Button size="sm" icon="check" busy={busy === `v:${b.file}`}
                        onClick={() => void act(`v:${b.file}`, () => api.worlds.verifyBackup(id, b.file), "Sicherung ist in Ordnung")}>
                  Prüfen
                </Button>
                <Button size="sm" icon="folder" busy={busy === `e:${b.file}`}
                        onClick={() => void act(`e:${b.file}`, async () => {
                          const dir = await api.worlds.pickExportFolder();
                          if (!dir) return;
                          await api.worlds.exportBackup(id, b.file, dir);
                        }, "Sicherung exportiert")}>
                  Exportieren
                </Button>
                <button className="mod__x" aria-label="Weltsicherung löschen"
                        onClick={() => void act(`rx:${b.file}`, () => api.worlds.removeBackup(id, b.file), "Sicherung gelöscht")}>
                  <Icon name="trash" size={15} />
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

/* ---- Spielstatistik ---------------------------------------------------- */

function duration(sec: number): string {
  if (sec < 60) return `${sec} s`;
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  return h ? `${h} h ${m} min` : `${m} min`;
}

function Stats({ id }: { id: string }) {
  const [list, setList] = useState<WorldStats[] | null>(null);
  useEffect(() => {
    setList(null);
    void api.worldStats.list(id).then(setList).catch(() => setList([]));
  }, [id]);
  const nf = (n: number) => n.toLocaleString("de-DE");
  const names = (e: { id: string; count: number }[]) =>
    e.map((x) => `${x.id.replace(/_/g, " ")} (${nf(x.count)})`).join(", ");

  return (
    <section className="pane">
      <p className="pane__lead">Was in deinen Welten passiert ist – gelesen aus den Statistikdateien von Minecraft (ab 1.13). Es wird nichts verändert.</p>
      {list === null && <p className="mod__file">Lade …</p>}
      {list?.length === 0 && <p className="mod__file">Noch keine Welten.</p>}
      <ul className="snaps">
        {list?.map((w) => (
          <li className="snap" key={w.world} style={{ alignItems: "flex-start" }}>
            <Icon name="folder" size={16} />
            <div className="mod__id">
              <span className="mod__name u-truncate">{w.world}</span>
              {w.players === 0 ? (
                <span className="mod__file">Noch keine Statistik (Welt wurde nicht gespielt oder ist älter als 1.13)</span>
              ) : (
                <>
                  <span className="mod__file">
                    {duration(w.play_seconds)} gespielt · {nf(w.distance_m)} m unterwegs · {nf(w.deaths)} Tode · {nf(w.jumps)} Sprünge
                  </span>
                  <span className="mod__file">
                    {nf(w.blocks_mined)} Blöcke abgebaut · {nf(w.items_crafted)} Dinge hergestellt · {nf(w.mob_kills)} Kreaturen besiegt
                  </span>
                  {w.top_mined.length > 0 && <span className="mod__file">Meist abgebaut: {names(w.top_mined)}</span>}
                  {w.top_killed.length > 0 && <span className="mod__file">Meist besiegt: {names(w.top_killed)}</span>}
                  {w.players > 1 && <span className="mod__file">Summe von {w.players} Spielern</span>}
                </>
              )}
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}

/* ---- Bauvorlagen (Litematica / WorldEdit) ------------------------------ */

function Schematics({ id, running, notify }: { id: string; running: boolean; notify: (t: any) => void }) {
  const [list, setList] = useState<Schematic[] | null>(null);
  const [confirmDel, setConfirmDel] = useState<string | null>(null);
  const load = () => {
    void api.schematics.list(id).then(setList).catch(() => setList([]));
  };
  useEffect(load, [id]);

  async function remove(s: Schematic) {
    try {
      await api.schematics.remove(id, s.source, s.file);
      notify({ kind: "ok", title: "Bauvorlage gelöscht" });
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      setConfirmDel(null);
      load();
    }
  }

  return (
    <section className="pane">
      <p className="pane__lead">
        Bauvorlagen von Litematica und WorldEdit (.litematic, .schem, .schematic, .nbt). Zum Bauen brauchst du die passende Mod.
      </p>
      {list === null && <p className="mod__file">Lade …</p>}
      {list?.length === 0 && <p className="mod__file">Noch keine Bauvorlagen gefunden.</p>}
      <ul className="snaps">
        {list?.map((s) => {
          const key = `${s.source}:${s.file}`;
          return (
            <li className="snap" key={key}>
              <Icon name="grid" size={16} />
              <div className="mod__id">
                <span className="mod__name u-truncate">{s.file}</span>
                <span className="mod__file">
                  {s.source === "litematica" ? "Litematica" : "WorldEdit"} · {bytes(s.size_bytes)} · {ago(new Date(s.modified * 1000).toISOString())}
                </span>
              </div>
              {confirmDel === key ? (
                <Button size="sm" tone="danger" icon="trash" disabled={running} onClick={() => void remove(s)}>
                  Wirklich löschen
                </Button>
              ) : (
                <button className="mod__x" aria-label={`${s.file} löschen`} disabled={running}
                        onClick={() => setConfirmDel(key)}>
                  <Icon name="trash" size={15} />
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/* ---- Ressourcen- und Shaderpakete ------------------------------------- */

function Packs({ id, running, notify }: { id: string; running: boolean; notify: (t: any) => void }) {
  const reloadInstances = useApp((s) => s.reloadInstances);
  const [lists, setLists] = useState<{ resource: PackFile[]; shader: PackFile[] } | null>(null);
  const [datapacks, setDatapacks] = useState<DataPack[]>([]);
  const [confirmDel, setConfirmDel] = useState<string | null>(null);

  const load = () => {
    void Promise.all([api.packFiles.list(id, "resource"), api.packFiles.list(id, "shader")])
      .then(([resource, shader]) => setLists({ resource, shader }))
      .catch(() => setLists({ resource: [], shader: [] }));
    void api.dataPacks.list(id).then(setDatapacks).catch(() => setDatapacks([]));
  };

  async function removeData(d: DataPack) {
    try {
      await api.dataPacks.remove(id, d.world, d.file);
      notify({ kind: "ok", title: "Datenpaket gelöscht" });
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      setConfirmDel(null);
      load();
    }
  }
  useEffect(load, [id]);

  async function addPack(kind: "resource" | "shader") {
    try {
      const path = await api.packFiles.pick();
      if (!path) return;
      const name = await api.packFiles.add(id, kind, path);
      notify({ kind: "ok", title: "Paket hinzugefügt", detail: name });
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      load();
    }
  }

  async function remove(p: PackFile) {
    try {
      await api.packFiles.remove(id, p.kind, p.file);
      notify({ kind: "ok", title: "Paket gelöscht" });
      void reloadInstances();
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      setConfirmDel(null);
      load();
    }
  }

  const section = (title: string, items: PackFile[], empty: string, kind: "resource" | "shader") => (
    <>
      <div className="pane__bar">
        <p className="pane__lead">{title}</p>
        <Button size="sm" icon="plus" disabled={running} onClick={() => void addPack(kind)}>Hinzufügen</Button>
      </div>
      {!items.length && <p className="mod__file">{empty}</p>}
      <ul className="snaps">
        {items.map((p) => {
          const key = `${p.kind}:${p.file}`;
          return (
            <li className="snap" key={key}>
              <Icon name="grid" size={16} />
              <div className="mod__id">
                <span className="mod__name u-truncate">{p.file}</span>
                <span className="mod__file">{bytes(p.size_bytes)}{p.active ? " · aktiv" : ""}</span>
              </div>
              {confirmDel === key ? (
                <Button size="sm" tone="danger" icon="trash" disabled={running} onClick={() => void remove(p)}>
                  Wirklich löschen
                </Button>
              ) : (
                <button className="mod__x" aria-label={`${p.file} löschen`} disabled={running}
                        onClick={() => setConfirmDel(key)}>
                  <Icon name="trash" size={15} />
                </button>
              )}
            </li>
          );
        })}
      </ul>
    </>
  );

  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">
          Ressourcenpakete, Shader und Datenpakete dieser Instanz. Neue findest du unter „Entdecken“; aktiviert werden sie im Spiel.
        </p>
        <Button size="sm" icon="folder" onClick={() => void api.instances.openFolder(id)}>Ordner öffnen</Button>
      </div>
      {running && <p className="pane__lead">Die Instanz läuft – Löschen ist gesperrt.</p>}
      {lists && section("Ressourcenpakete", lists.resource, "Keine Ressourcenpakete installiert.", "resource")}
      {lists && section("Shader", lists.shader, "Keine Shaderpakete installiert.", "shader")}
      {lists && (
        <>
          <p className="pane__lead">Datenpakete (je Welt)</p>
          {!datapacks.length && <p className="mod__file">Keine Datenpakete in den Welten.</p>}
          <ul className="snaps">
            {datapacks.map((d) => {
              const key = `data:${d.world}/${d.file}`;
              return (
                <li className="snap" key={key}>
                  <Icon name="grid" size={16} />
                  <div className="mod__id">
                    <span className="mod__name u-truncate">{d.file}</span>
                    <span className="mod__file">Welt „{d.world}“ · {bytes(d.size_bytes)}</span>
                  </div>
                  {confirmDel === key ? (
                    <Button size="sm" tone="danger" icon="trash" disabled={running} onClick={() => void removeData(d)}>
                      Wirklich löschen
                    </Button>
                  ) : (
                    <button className="mod__x" aria-label={`${d.file} löschen`} disabled={running}
                            onClick={() => setConfirmDel(key)}>
                      <Icon name="trash" size={15} />
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </section>
  );
}

/* ---- Speicher ---------------------------------------------------------- */

const FOLDER_LABEL: Record<string, string> = {
  mods: "Mods", saves: "Welten", resourcepacks: "Ressourcenpakete", shaderpacks: "Shader",
  logs: "Protokolle", "crash-reports": "Absturzberichte", screenshots: "Screenshots",
  config: "Konfiguration", "": "Lose Dateien",
};

function ServerList({ id, running, notify }: { id: string; running: boolean; notify: (t: any) => void }) {
  const startInstance = useApp((s) => s.startInstance);
  const [rows, setRows] = useState<InstServer[] | null>(null);
  const [name, setName] = useState("");
  const [ip, setIp] = useState("");
  const [editing, setEditing] = useState<number | null>(null);
  const [status, setStatus] = useState<Record<string, string>>({});

  const load = () => { void api.instServers.list(id).then(setRows).catch(() => setRows([])); };
  useEffect(load, [id]);

  async function run(fn: () => Promise<void>, ok?: string) {
    try {
      await fn();
      if (ok) notify({ kind: "ok", title: ok });
    } catch (err) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(err) });
    } finally {
      load();
    }
  }

  async function save() {
    if (editing === null) await run(() => api.instServers.add(id, name, ip), "Server hinzugefügt");
    else await run(() => api.instServers.update(id, editing, name, ip), "Gespeichert");
    setName(""); setIp(""); setEditing(null);
  }

  async function ping(s: InstServer) {
    setStatus((m) => ({ ...m, [s.ip]: "…" }));
    try {
      const r = await api.servers.ping(s.ip);
      setStatus((m) => ({ ...m, [s.ip]: r.online ? `online · ${r.players_online}/${r.players_max} · ${r.latency_ms} ms` : "nicht erreichbar" }));
    } catch {
      setStatus((m) => ({ ...m, [s.ip]: "nicht erreichbar" }));
    }
  }

  return (
    <section className="pane">
      <p className="pane__lead">
        Die Serverliste dieser Instanz (servers.dat) – so erscheinen die Server beim Start im Spiel.
      </p>
      {running && <p className="pane__lead">Die Instanz läuft – Änderungen sind gesperrt, das Spiel würde sie überschreiben.</p>}
      <div className="pane__bar">
        <input className="input" placeholder="Name (optional)" value={name} onChange={(e) => setName(e.target.value)} />
        <input className="input" placeholder="Adresse, z. B. mc.beispiel.de:25565" value={ip} onChange={(e) => setIp(e.target.value)} />
        <Button size="sm" icon="plus" disabled={running || !ip.trim()} onClick={() => void save()}>
          {editing === null ? "Hinzufügen" : "Speichern"}
        </Button>
        {editing !== null && <Button size="sm" onClick={() => { setEditing(null); setName(""); setIp(""); }}>Abbrechen</Button>}
      </div>
      {rows && !rows.length && <p className="mod__file">Noch keine Server in der Liste.</p>}
      <ul className="snaps">
        {(rows ?? []).map((s, i) => (
          <li className="snap" key={`${i}-${s.ip}`}>
            <Icon name="server" size={16} />
            <div className="mod__id">
              <span className="mod__name u-truncate">{s.name}{s.hidden ? " (ausgeblendet)" : ""}</span>
              <span className="mod__file">{s.ip}{status[s.ip] ? ` · ${status[s.ip]}` : ""}</span>
            </div>
            <Button size="sm" icon="play" disabled={running}
                    onClick={() => void startInstance(id, { kind: "server", address: s.ip })}>Beitreten</Button>
            <Button size="sm" onClick={() => void ping(s)}>Prüfen</Button>
            <Button size="sm" disabled={running || i === 0} onClick={() => void run(() => api.instServers.shift(id, i, true))}>↑</Button>
            <Button size="sm" disabled={running || i === (rows?.length ?? 0) - 1} onClick={() => void run(() => api.instServers.shift(id, i, false))}>↓</Button>
            <Button size="sm" disabled={running} onClick={() => { setEditing(i); setName(s.name); setIp(s.ip); }}>Ändern</Button>
            <Button size="sm" icon="trash" disabled={running} onClick={() => {
              if (window.confirm(`„${s.name}“ aus der Liste entfernen?`)) void run(() => api.instServers.remove(id, i), "Entfernt");
            }}>Entfernen</Button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function LogViewer({ id }: { id: string }) {
  const [files, setFiles] = useState<LogFile[] | null>(null);
  const [sel, setSel] = useState<LogFile | null>(null);
  const [content, setContent] = useState<LogContent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [only, setOnly] = useState<"all" | "warn" | "error">("all");

  const load = () => { void api.logview.list(id).then(setFiles).catch(() => setFiles([])); };
  useEffect(() => { setSel(null); setContent(null); load(); }, [id]);

  useEffect(() => {
    if (!sel) return;
    let alive = true;
    setContent(null); setError(null);
    api.logview.read(id, sel.folder, sel.file)
      .then((c) => { if (alive) setContent(c); })
      .catch((e) => { if (alive) setError(String(e)); });
    return () => { alive = false; };
  }, [id, sel]);

  const lines = (content?.text ?? "").split("\n");
  const q = query.trim().toLowerCase();
  const shownLines = lines.filter((l) => {
    if (q && !l.toLowerCase().includes(q)) return false;
    if (only === "error") return /\/(ERROR|FATAL)\]|Exception|^\tat /.test(l);
    if (only === "warn") return /\/(WARN|ERROR|FATAL)\]/.test(l);
    return true;
  });
  const shown = shownLines.slice(-5000);

  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">Protokolle und Absturzberichte dieser Instanz – nur zum Lesen. Bei sehr großen Dateien wird das Ende gezeigt.</p>
        <Button size="sm" icon="folder" onClick={() => void api.instances.openFolder(id)}>Ordner öffnen</Button>
      </div>

      {files && !files.length && <Empty icon="list" title="Noch keine Protokolle" detail="Sie entstehen, sobald du die Instanz gestartet hast." />}

      {!!files?.length && (
        <div className="field">
          <span className="field__label">Datei</span>
          <select className="input" aria-label="Protokolldatei" value={sel ? `${sel.folder}/${sel.file}` : ""}
                  onChange={(e) => setSel(files.find((f) => `${f.folder}/${f.file}` === e.target.value) ?? null)}>
            <option value="">Datei wählen …</option>
            {files.map((f) => (
              <option key={`${f.folder}/${f.file}`} value={`${f.folder}/${f.file}`}>
                {f.folder === "crash-reports" ? "Absturz: " : ""}{f.file} ({bytes(f.size_bytes)}{f.modified ? `, ${ago(new Date(f.modified * 1000).toISOString())}` : ""})
              </option>
            ))}
          </select>
        </div>
      )}

      {sel && (
        <div className="pane__bar">
          <input className="input" placeholder="Suchen …" aria-label="Im Protokoll suchen" value={query}
                 onChange={(e) => setQuery(e.target.value)} />
          <Segmented label="Filter" value={only} onChange={setOnly}
                     options={[{ value: "all", label: "Alles" }, { value: "warn", label: "Warnungen+" }, { value: "error", label: "Fehler" }]} />
          <Button size="sm" icon="check" disabled={!content}
                  onClick={() => void navigator.clipboard?.writeText(shownLines.join("\n"))}>Kopieren</Button>
        </div>
      )}

      {error && <p className="mod__file">{error}</p>}
      {sel && content && (
        <>
          {content.truncated && <p className="mod__file">Nur das Ende der Datei wird gezeigt.</p>}
          <pre className="input" style={{ whiteSpace: "pre-wrap", wordBreak: "break-all", maxHeight: 420, overflow: "auto", fontSize: 12 }}
               aria-label="Protokollinhalt">{shown.join("\n") || "Keine passenden Zeilen."}</pre>
          {shownLines.length > shown.length && <p className="mod__file">Es werden die letzten 5000 von {shownLines.length} Zeilen gezeigt.</p>}
        </>
      )}
    </section>
  );
}

function Notes({ id, notify }: { id: string; notify: (t: any) => void }) {
  const [text, setText] = useState<string | null>(null);
  const [saved, setSaved] = useState("");

  useEffect(() => {
    setText(null);
    void api.notes.get(id).then((t) => { setText(t); setSaved(t); }).catch(() => { setText(""); setSaved(""); });
  }, [id]);

  async function save() {
    if (text === null) return;
    try {
      await api.notes.save(id, text);
      setSaved(text);
      notify({ kind: "ok", title: "Notizen gespeichert" });
    } catch (e) {
      notify({ kind: "risk", title: "Speichern fehlgeschlagen", detail: String(e) });
    }
  }

  const dirty = text !== null && text !== saved;
  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">Eigene Notizen zu dieser Instanz – Koordinaten, Rezepte, Ideen. Sie bleiben im Instanzordner.</p>
        <Button size="sm" icon="check" disabled={!dirty} onClick={() => void save()}>Speichern</Button>
      </div>
      <textarea
        className="input" style={{ width: "100%", minHeight: 280, fontFamily: "inherit", resize: "vertical" }}
        aria-label="Notizen" placeholder="Hier steht noch nichts …" disabled={text === null}
        value={text ?? ""} onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && e.key === "s") { e.preventDefault(); if (dirty) void save(); } }}
      />
      {dirty && <p className="mod__file">Ungespeicherte Änderungen</p>}
    </section>
  );
}

function Storage({ id, running, notify }: { id: string; running: boolean; notify: (t: any) => void }) {
  const [rows, setRows] = useState<StorageEntry[] | null>(null);

  const load = () => {
    void api.storage.usage(id).then(setRows).catch(() => setRows([]));
  };
  useEffect(load, [id]);

  async function clean(e: StorageEntry) {
    try {
      const freed = await api.storage.clean(id, e.folder);
      notify({ kind: "ok", title: "Aufgeräumt", detail: `${bytes(freed)} freigegeben` });
    } catch (err) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(err) });
    } finally {
      load();
    }
  }

  const total = (rows ?? []).reduce((a, r) => a + r.size_bytes, 0);
  const cleanable = (rows ?? []).filter((r) => r.cleanable).reduce((a, r) => a + r.size_bytes, 0);

  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">
          Belegter Platz dieser Instanz: {bytes(total)}
          {cleanable > 0 ? `, davon ${bytes(cleanable)} gefahrlos aufräumbar.` : "."}
        </p>
        <Button size="sm" icon="folder" onClick={() => void api.instances.openFolder(id)}>Ordner öffnen</Button>
      </div>
      {running && <p className="pane__lead">Die Instanz läuft – Aufräumen ist gesperrt.</p>}
      {rows && !rows.length && <p className="mod__file">Noch nichts gespeichert.</p>}
      <ul className="snaps">
        {(rows ?? []).map((r) => (
          <li className="snap" key={r.folder || "_lose"}>
            <Icon name="folder" size={16} />
            <div className="mod__id">
              <span className="mod__name u-truncate">{FOLDER_LABEL[r.folder] ?? r.folder}</span>
              <span className="mod__file">
                {bytes(r.size_bytes)} · {num(r.files)} Dateien{total > 0 ? ` · ${Math.round((r.size_bytes / total) * 100)} %` : ""}
              </span>
            </div>
            {r.cleanable && (
              <Button size="sm" icon="trash" disabled={running || r.size_bytes === 0} onClick={() => void clean(r)}>
                Aufräumen
              </Button>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

/* ---- Konfigurationsdateien ------------------------------------------------ */

function ConfigEditor({ id, running, notify }: { id: string; running: boolean; notify: (t: any) => void }) {
  const [files, setFiles] = useState<ConfigFile[] | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [saved, setSaved] = useState("");
  const [filter, setFilter] = useState("");

  const load = () => {
    void api.configFiles.list(id).then(setFiles).catch(() => setFiles([]));
  };
  useEffect(load, [id]);

  async function openFile(path: string) {
    if (open && text !== saved && !window.confirm("Ungespeicherte Änderungen verwerfen?")) return;
    try {
      const t = await api.configFiles.read(id, path);
      setOpen(path);
      setText(t);
      setSaved(t);
    } catch (e) {
      notify({ kind: "risk", title: "Datei nicht lesbar", detail: String(e) });
    }
  }

  async function save() {
    if (!open) return;
    try {
      await api.configFiles.write(id, open, text);
      setSaved(text);
      notify({ kind: "ok", title: "Gespeichert", detail: "Die alte Fassung bleibt als Sicherung erhalten." });
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      load();
    }
  }

  async function restore() {
    if (!open) return;
    try {
      await api.configFiles.restore(id, open);
      const t = await api.configFiles.read(id, open);
      setText(t);
      setSaved(t);
      notify({ kind: "ok", title: "Frühere Fassung wiederhergestellt" });
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      load();
    }
  }

  const current = files?.find((f) => f.path === open);
  const shown = (files ?? []).filter((f) => f.path.toLowerCase().includes(filter.trim().toLowerCase()));
  const dirty = open !== null && text !== saved;

  return (
    <section className="pane">
      <p className="pane__lead">
        Einstellungsdateien der Mods und die options.txt. Beim Speichern bleibt die vorherige Fassung als Sicherung erhalten.
      </p>
      {running && <p className="pane__lead">Die Instanz läuft – Speichern ist gesperrt.</p>}
      {open ? (
        <>
          <div className="pane__bar">
            <span className="mod__name u-truncate">{open}{dirty ? " •" : ""}</span>
            <Button size="sm" onClick={() => { if (!dirty || window.confirm("Ungespeicherte Änderungen verwerfen?")) setOpen(null); }}>
              Zur Liste
            </Button>
            {current?.has_backup && (
              <Button size="sm" disabled={running} onClick={() => void restore()}>Vorherige Fassung</Button>
            )}
            <Button size="sm" icon="check" disabled={running || !dirty} onClick={() => void save()}>Speichern</Button>
          </div>
          <textarea className="input" rows={22} spellCheck={false} value={text}
                    style={{ fontFamily: "monospace", width: "100%", whiteSpace: "pre" }}
                    onChange={(e) => setText(e.target.value)} aria-label={`Inhalt von ${open}`} />
        </>
      ) : (
        <>
          <input className="input" placeholder="Datei suchen …" value={filter}
                 onChange={(e) => setFilter(e.target.value)} aria-label="Konfigurationsdatei suchen" />
          {files && !files.length && (
            <p className="mod__file">Noch keine Konfigurationsdateien – sie entstehen, wenn die Instanz einmal gestartet wurde.</p>
          )}
          <ul className="snaps">
            {shown.map((f) => (
              <li className="snap" key={f.path}>
                <Icon name="gear" size={16} />
                <div className="mod__id">
                  <span className="mod__name u-truncate">{f.path}</span>
                  <span className="mod__file">{bytes(f.size_bytes)}{f.has_backup ? " · mit Sicherung" : ""}</span>
                </div>
                <Button size="sm" onClick={() => void openFile(f.path)}>Öffnen</Button>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

/* ---- Screenshots ------------------------------------------------------- */

const SHOT_PAGE = 24;

function Shot({ id, shot, onOpen }: { id: string; shot: Screenshot; onOpen: (s: Screenshot) => void }) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    setSrc(null);
    setFailed(false);
    api.screenshots.preview(id, shot.file)
      .then((d) => { if (alive) setSrc(d); })
      .catch(() => { if (alive) setFailed(true); });
    return () => { alive = false; };
  }, [id, shot.file]);
  return (
    <button className="shot" onClick={() => onOpen(shot)} aria-label={`Screenshot ${shot.file} ansehen`}>
      {src ? <img src={src} alt={shot.file} loading="lazy" /> : <span className="shot__ph">{failed ? "Keine Vorschau" : "…"}</span>}
      <span className="shot__name u-truncate">{shot.file}</span>
    </button>
  );
}

function Screenshots({ id, notify }: { id: string; notify: (t: any) => void }) {
  const [list, setList] = useState<Screenshot[] | null>(null);
  const [shown, setShown] = useState(SHOT_PAGE);
  const [open, setOpen] = useState<Screenshot | null>(null);
  const [openSrc, setOpenSrc] = useState<string | null>(null);
  const [confirmDel, setConfirmDel] = useState(false);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    api.screenshots.preview(id, open.file).then((d) => { if (alive) setOpenSrc(d); }).catch(() => { if (alive) setOpenSrc(null); });
    return () => { alive = false; };
  }, [id, open]);

  const load = () => { void api.screenshots.list(id).then(setList).catch(() => setList([])); };
  useEffect(load, [id]);

  async function remove(file: string) {
    try {
      await api.screenshots.remove(id, file);
      notify({ kind: "ok", title: "Screenshot gelöscht" });
      setOpen(null);
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    } finally {
      setConfirmDel(false);
      load();
    }
  }

  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">Die Bilder, die du im Spiel mit F2 aufnimmst – neueste zuerst.</p>
        <Button size="sm" icon="folder" onClick={() => void api.instances.openFolder(id)}>Ordner öffnen</Button>
      </div>

      {list && !list.length && (
        <Empty icon="camera" title="Noch keine Screenshots" detail="Drück im Spiel F2, dann erscheint das Bild hier." />
      )}

      <div className="shots u-stagger">
        {list?.slice(0, shown).map((s) => (
          <Shot key={s.file} id={id} shot={s} onOpen={(shot) => { setConfirmDel(false); setOpenSrc(null); setOpen(shot); }} />
        ))}
      </div>
      {list && list.length > shown && (
        <Button onClick={() => setShown((n) => n + SHOT_PAGE)}>Mehr laden ({list.length - shown} weitere)</Button>
      )}

      {open && createPortal(
        <div className="shotview" role="dialog" aria-label="Screenshot" onClick={() => setOpen(null)}>
          <div className="shotview__box" onClick={(e) => e.stopPropagation()}>
            {openSrc ? <img src={openSrc} alt={open.file} /> : <p className="mod__file">Lädt …</p>}
            <div className="shotview__bar">
              <span className="mod__file u-truncate">{open.file} · {bytes(open.size_bytes)}</span>
              {confirmDel ? (
                <Button size="sm" tone="danger" icon="trash" onClick={() => void remove(open.file)}>Wirklich löschen</Button>
              ) : (
                <Button size="sm" icon="trash" onClick={() => setConfirmDel(true)}>Löschen</Button>
              )}
              <Button size="sm" onClick={() => setOpen(null)}>Schließen</Button>
            </div>
          </div>
        </div>,
        document.body,
      )}
    </section>
  );
}

/* ---- Instanz-Einstellungen ------------------------------------------- */

function InstanceSettings({ id }: { id: string }) {
  const inst = useApp((s) => s.instances.find((i) => i.id === id))!;
  const reload = useApp((s) => s.reloadInstances);
  const notify = useApp((s) => s.notify);
  const [draft, setDraft] = useState(inst);

  /* Nur die hier bearbeitbaren Felder vergleichen und speichern -- der Rest
     (Spielzeit, Starts, Loader) kann sich waehrenddessen im Hintergrund
     aendern und darf nicht mit dem alten Stand ueberschrieben werden. */
  const edited = (i: Instance) => ({
    name: i.name, group: i.group, min_ram: i.min_ram, max_ram: i.max_ram,
    jvm_args: i.jvm_args, notes: i.notes,
  });
  const dirty = JSON.stringify(edited(draft)) !== JSON.stringify(edited(inst));

  return (
    <section className="pane pane--form">
      <label className="field">
        <span className="field__label">Name</span>
        <input className="input" value={draft.name}
               onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
      </label>

      <label className="field">
        <span className="field__label">Gruppe</span>
        <input className="input" value={draft.group ?? ""}
               placeholder="z. B. Survival"
               onChange={(e) => setDraft({ ...draft, group: e.target.value || null })} />
      </label>

      <div className="field__row">
        <label className="field">
          <span className="field__label">Arbeitsspeicher min. (MB)</span>
          <input className="input" type="number" step={512} value={draft.min_ram}
                 onChange={(e) => setDraft({ ...draft, min_ram: +e.target.value })} />
        </label>
        <label className="field">
          <span className="field__label">Arbeitsspeicher max. (MB)</span>
          <input className="input" type="number" step={512} value={draft.max_ram}
                 onChange={(e) => setDraft({ ...draft, max_ram: +e.target.value })} />
        </label>
      </div>

      <label className="field">
        <span className="field__label">Zusätzliche JVM-Schalter</span>
        <input className="input" value={draft.jvm_args.join(" ")}
               placeholder="-XX:+UseZGC …"
               onChange={(e) => setDraft({
                 ...draft, jvm_args: e.target.value.split(/\s+/).filter(Boolean),
               })} />
        <span className="field__hint">Leer lassen, um die globalen Schalter zu nutzen.</span>
      </label>

      {LOADER_MIT_FASSUNG.includes(inst.loader) && (
        <LoaderVersion inst={inst} />
      )}

      <label className="field">
        <span className="field__label">Notizen</span>
        <textarea className="input" rows={3} value={draft.notes ?? ""}
                  onChange={(e) => setDraft({ ...draft, notes: e.target.value })} />
      </label>

      <div className="pane__foot">
        <Button tone="ghost" disabled={!dirty} onClick={() => setDraft({ ...inst })}>
          Verwerfen
        </Button>
        <Button tone="primary" icon="check" disabled={!dirty}
                onClick={() => void api.instances.update({ ...inst, ...edited(draft) }).then(reload)
                  .catch((e) => notify({ kind: "risk", title: "Speichern fehlgeschlagen", detail: String(e) }))}>
          Speichern
        </Button>
      </div>
    </section>
  );
}

/* ---- Loader-Fassung ---------------------------------------------------- */

const LOADER_MIT_FASSUNG: string[] = ["fabric", "quilt", "forge", "neoforge"];

/** Loader-Fassung einer bestehenden Instanz wechseln (z. B. Forge-Update). */
function LoaderVersion({ inst }: { inst: Instance }) {
  const notify = useApp((s) => s.notify);
  const reload = useApp((s) => s.reloadInstances);
  const [list, setList] = useState<LoaderVersionEntry[] | null>(null);
  const [wahl, setWahl] = useState(inst.fabric_version ?? "");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let weg = false;
    api.manifest.loaderVersions(inst.loader as Loader, inst.mc_version)
      .then((l) => { if (!weg) setList(l); })
      .catch(() => { if (!weg) setList([]); });
    return () => { weg = true; };
  }, [inst.loader, inst.mc_version]);

  async function wechseln() {
    setBusy(true);
    try {
      await api.manifest.installLoader(inst.id, inst.loader as Loader, wahl);
      await reload();
      notify({ kind: "ok", title: `${LOADER_LABEL[inst.loader] ?? inst.loader} ${wahl} installiert` });
    } catch (e) {
      notify({ kind: "risk", title: "Loader-Wechsel fehlgeschlagen", detail: String(e) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <label className="field">
      <span className="field__label">{LOADER_LABEL[inst.loader] ?? inst.loader}-Fassung</span>
      <div className="field__row">
        <select className="input" value={wahl} disabled={!list?.length}
                onChange={(e) => setWahl(e.target.value)}>
          {list === null && <option>wird geladen…</option>}
          {list?.length === 0 && <option>{inst.fabric_version ?? "keine Liste"}</option>}
          {list?.map((v) => (
            <option key={v.version} value={v.version}>
              {v.version}{v.stable ? "" : " (Vorabfassung)"}{v.version === inst.fabric_version ? " · aktuell" : ""}
            </option>
          ))}
        </select>
        <Button busy={busy} disabled={!wahl || wahl === inst.fabric_version}
                onClick={() => void wechseln()}>
          Wechseln
        </Button>
      </div>
      <span className="field__hint">Mods bleiben erhalten. Vorher am besten eine Sicherung anlegen.</span>
    </label>
  );
}

/* ---- Konsole ---------------------------------------------------------- */

type Level = "alle" | "warn" | "error";

/** Liest die Dringlichkeit aus `[..][Thread/LEVEL]:`. */
function levelOf(line: string): "error" | "warn" | "info" {
  if (/\/(ERROR|FATAL)\]/.test(line)) return "error";
  if (/\/WARN\]/.test(line)) return "warn";
  return "info";
}

function Console({ id, running }: { id: string; running: boolean }) {
  const [lines, setLines] = useState<string[]>([]);
  const [level, setLevel] = useState<Level>("alle");
  const [follow, setFollow] = useState(true);
  const box = useRef<HTMLDivElement>(null);

  const watcher = useRef<ReturnType<typeof watchLog> | null>(null);
  const lastScrollTop = useRef(0);
  const notify = useApp((s) => s.notify);

  useEffect(() => {
    setLines([]);
    setFollow(true);
    lastScrollTop.current = 0;
    const live = watchLog(() => api.launch.log(id), setLines);
    watcher.current = live;
    return () => {
      live.dispose();
      if (watcher.current === live) watcher.current = null;
    };
  }, [id]);

  // Nach dem DOM-Update scrollen, auch beim Wechsel des Logfilters.
  useLayoutEffect(() => {
    const el = box.current;
    if (follow && el) {
      el.scrollTop = el.scrollHeight;
      lastScrollTop.current = el.scrollTop;
    }
  }, [lines, follow, level]);

  async function clearLog() {
    try {
      await watcher.current?.clear(() => api.launch.clearLog(id));
    } catch (e) {
      notify({ kind: "risk", title: "Protokoll konnte nicht geleert werden", detail: String(e) });
    }
  }

  const shown = level === "alle"
    ? lines
    : lines.filter((l) => level === "error"
        ? levelOf(l) === "error"
        : levelOf(l) !== "info");

  const errors = lines.filter((l) => levelOf(l) === "error").length;
  const warns = lines.filter((l) => levelOf(l) === "warn").length;

  return (
    <section className="pane">
      <div className="pane__bar">
        <Segmented
          label="Dringlichkeit" value={level} onChange={setLevel}
          options={[
            { value: "alle",  label: `Alle (${num(lines.length)})` },
            { value: "warn",  label: `Warnungen (${num(warns)})` },
            { value: "error", label: `Fehler (${num(errors)})` },
          ]}
        />
        <div className="topbar__spacer" />
        <label className="con__follow">
          <Switch checked={follow} onChange={setFollow} label="Mitlaufen" />
          <span>Mitlaufen</span>
        </label>
        <Button size="sm" icon="clone"
                onClick={() => void navigator.clipboard?.writeText(lines.join("\n"))}>
          Kopieren
        </Button>
        <Button size="sm" icon="trash"
                onClick={() => void clearLog()}>
          Leeren
        </Button>
      </div>

      {!lines.length ? (
        <Empty icon="list" title="Kein Protokoll"
               detail={running
                 ? "Das Spiel läuft, hat aber noch nichts geschrieben."
                 : "Starte die Instanz, um die Ausgabe hier mitzulesen."} />
      ) : (
        <div className="con" ref={box}
             onScroll={(e) => {
               const el = e.currentTarget;
               const atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
               if (atEnd) setFollow(true);
               else if (el.scrollTop < lastScrollTop.current - 1) setFollow(false);
               lastScrollTop.current = el.scrollTop;
             }}>
          {shown.map((line, i) => (
            <div className={`con__line con__line--${levelOf(line)}`} key={i}>
              {line}
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

/* ---- Diagnose --------------------------------------------------------- */

function Diagnose({ id }: { id: string }) {
  const [reports, setReports] = useState<CrashReport[] | null>(null);
  const [live, setLive] = useState<CrashDiagnosis | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void api.launch.crashes(id).then(setReports).catch(() => setReports([]));
  }, [id]);

  async function analyze() {
    setBusy(true);
    try { setLive(await api.launch.analyze(id)); }
    finally { setBusy(false); }
  }

  const none = reports && !reports.length && !live;

  return (
    <section className="pane">
      <div className="pane__bar">
        <p className="pane__lead">
          Sucht im Protokoll die auslösende Zeile, benennt die Ursache und
          schlägt vor, was zu tun ist.
        </p>
        <Button tone="primary" size="sm" icon="spark" busy={busy}
                onClick={() => void analyze()}>
          Protokoll auswerten
        </Button>
      </div>

      {none && (
        <Empty icon="check" title="Kein Absturz gefunden"
               detail="Im aufgezeichneten Protokoll steht nichts, was auf einen Fehlschlag hindeutet." />
      )}

      {live && <DiagnosisCard d={live} when="Aus dem aktuellen Protokoll" />}

      {reports?.map((r) => (
        <article className="crash" key={r.occurred_at}>
          <header className="crash__head">
            <Badge tone="risk"><Icon name="warn" size={11} />Code {r.exit_code}</Badge>
            <span className="crash__when">{ago(r.occurred_at)}</span>
          </header>

          {r.diagnosis
            ? <DiagnosisCard d={r.diagnosis} />
            : <p className="crash__unknown">
                Die Ursache ließ sich nicht eindeutig bestimmen.
              </p>}

          <details className="crash__raw">
            <summary>Protokollauszug</summary>
            <pre>{r.log_excerpt}</pre>
          </details>
        </article>
      ))}
    </section>
  );
}

function DiagnosisCard({ d, when }: { d: CrashDiagnosis; when?: string }) {
  return (
    <div className="diag u-rise">
      {when && <span className="diag__when">{when}</span>}

      <h3 className="diag__cause">
        <Icon name="warn" size={17} />
        {d.cause}
      </h3>

      {d.culprit_mod && (
        <Badge tone="warn" title="Vermutlich verantwortlich">
          <Icon name="puzzle" size={11} />{d.culprit_mod}
        </Badge>
      )}

      <p className="diag__text">{d.explanation}</p>

      {d.suggestions.length > 0 && (
        <>
          <h4 className="diag__h">Was du versuchen kannst</h4>
          <ol className="diag__steps">
            {d.suggestions.map((s, i) => <li key={i}>{s}</li>)}
          </ol>
        </>
      )}
    </div>
  );
}
