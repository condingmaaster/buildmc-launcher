import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon, type IconName } from "../components/Icon";
import { Avatar } from "../components/Avatar";
import { Badge, Button, Empty, Field, Switch } from "../components/ui";
import type { Account, AiModel, AiStatus, Config, JavaInfo, UpdateInfo } from "../lib/types";
import { PROFILE_EXPLAINED } from "./PlayerProfile";
import "./settings.css";

/* Einstellungen als Nachschlagewerk statt als lange Liste: links die
   Bereiche mit ihrem aktuellen Stand, oben eine Suche über alles. Jede
   Einstellung steht genau einmal in ITEMS -- mit Bereich, Gruppe und
   Suchwörtern --, so findet die Suche auch, was in einem anderen Bereich
   liegt, und zeigt es so, dass man es gleich ändern kann. */

type SectionId = "konto" | "leistung" | "start" | "look" | "inhalte" | "daten" | "assistent" | "info";

const SECTIONS: { id: SectionId; label: string; icon: IconName }[] = [
  { id: "konto",     label: "Konto",                  icon: "users" },
  { id: "leistung",  label: "Spiel & Leistung",       icon: "chip" },
  { id: "start",     label: "Start & Hintergrund",    icon: "bell" },
  { id: "look",      label: "Darstellung",            icon: "palette" },
  { id: "inhalte",   label: "Mods & Downloads",       icon: "puzzle" },
  { id: "daten",     label: "Speicher & Sicherungen", icon: "disk" },
  { id: "assistent", label: "Assistent & Profil",     icon: "spark" },
  { id: "info",      label: "Über BuildMC",           icon: "info" },
];

interface Ctx {
  config: Config;
  patch: (p: Partial<Config>) => Promise<void>;
  discord: boolean;
  autostart: boolean;
}

interface Item {
  id: string;
  section: SectionId;
  group: string;
  label: string;
  hint?: string;
  keys?: string;
  /** Nur zeigen, wenn das zutrifft (etwa Discord nur, wenn eingebaut). */
  when?: (c: Ctx) => boolean;
  render: (c: Ctx) => ReactNode;
}

/** Schalter-Zeile für ein Wahrheitsfeld der Konfiguration. */
function toggle(key: keyof Config, label: string, hint?: string, fallback = false) {
  return (c: Ctx) => (
    <Row label={label} hint={hint}
         on={(c.config[key] as boolean | undefined) ?? fallback}
         set={(v) => void c.patch({ [key]: v } as Partial<Config>)} />
  );
}

const H = {
  ownLogin: "An: BuildMC startet Java-Instanzen und die Rust-Edition selbst. Aus: Anmeldung und Start übernimmt der offizielle Minecraft-Launcher.",
  zgc: "Garbage Collector mit sehr kurzen Pausen, gegen Ruckler bei viel RAM. Braucht Java 17 oder neuer.",
  prio: "Das Betriebssystem bevorzugt Minecraft vor anderen Programmen.",
  close: "Spart etwas Speicher, während du spielst.",
  discord: "Zeigt in Discord, welche Version du spielst und seit wann. Braucht ein laufendes Discord.",
  notify: "Meldet Versions-Wecker und Launcher-Updates über den Desktop, aber nur, wenn das Fenster gerade nicht im Blick ist.",
  background: "Das Kreuz versteckt den Launcher nur; Wecker und Update-Prüfung laufen weiter. Beenden über das Symbol im Infobereich.",
  autostart: "Startet unsichtbar im Infobereich, damit du Benachrichtigungen bekommst, ohne den Launcher zu öffnen.",
  shade: "Hebt den Hintergrund an, wenn der dunkle Grund zu tief wirkt.",
  perf: "Schaltet Weichzeichner und Bewegung ab. Hilft auf schwacher Grafik.",
  modUpdates: "Markiert in der Bibliothek Mods, für die es eine neuere Fassung gibt.",
  parallel: "Mehr ist auf schneller Leitung schneller; bei Abbrüchen verringern.",
  sha1: "Vergleicht jede geladene Datei mit ihrer SHA1-Summe.",
  snapshot: "Jede Mod-Änderung lässt sich so mit einem Klick rückgängig machen.",
  world: "Eigene Sicherungen bleiben unberührt. Große Welten verzögern den Start.",
  autoUpdate: "Beim Start und alle sechs Stunden; eingespielt wird erst nach deinem Klick.",
  setup: "Startet den Rundgang vom ersten Start noch einmal.",
};

const ITEMS: Item[] = [
  /* ---- Konto ---- */
  { id: "accounts", section: "konto", group: "Konten", label: "Angemeldete Konten",
    keys: "konto microsoft offline anmelden spieler skin", render: () => <AccountsBlock /> },
  { id: "own_login", section: "konto", group: "Anmeldung", label: "Eigene Microsoft-Anmeldung", hint: H.ownLogin,
    keys: "login offizieller launcher", render: toggle("own_login", "Eigene Microsoft-Anmeldung", H.ownLogin) },
  { id: "offline", section: "konto", group: "Anmeldung", label: "Offline-Konto anlegen",
    hint: "Ohne Anmeldung, für Einzelspieler und LAN.", keys: "offline cracked lan name",
    render: () => <OfflineBlock /> },

  /* ---- Leistung ---- */
  { id: "ram", section: "leistung", group: "Arbeitsspeicher", label: "Arbeitsspeicher für Minecraft",
    keys: "ram speicher memory xmx xms gb mb", render: (c) => <RamBlock {...c} /> },
  { id: "java", section: "leistung", group: "Java", label: "Java-Laufzeit",
    keys: "java jdk jre pfad temurin version", render: (c) => <JavaBlock {...c} /> },
  { id: "zgc", section: "leistung", group: "Java", label: "ZGC verwenden", hint: H.zgc,
    keys: "garbage collector gc ruckler lag", render: toggle("use_zgc", "ZGC verwenden", H.zgc) },
  { id: "priority", section: "leistung", group: "System", label: "Hohe Prozesspriorität", hint: H.prio,
    keys: "priorität fps cpu", render: toggle("high_process_priority", "Hohe Prozesspriorität", H.prio) },

  /* ---- Start & Hintergrund ---- */
  { id: "close", section: "start", group: "Beim Spielstart", label: "Launcher beim Start schließen", hint: H.close,
    keys: "schließen minimieren", render: toggle("close_on_launch", "Launcher beim Start schließen", H.close) },
  { id: "discord", section: "start", group: "Beim Spielstart", label: "Discord-Anwesenheit anzeigen", hint: H.discord,
    keys: "discord rich presence status", when: (c) => c.discord,
    render: toggle("discord_rpc", "Discord-Anwesenheit anzeigen", H.discord) },
  { id: "notify", section: "start", group: "Benachrichtigungen", label: "Systembenachrichtigungen", hint: H.notify,
    keys: "benachrichtigung hinweis wecker", render: toggle("desktop_notifications", "Systembenachrichtigungen", H.notify) },
  { id: "background", section: "start", group: "Hintergrund", label: "Beim Schließen im Infobereich weiterlaufen",
    hint: H.background, keys: "tray infobereich hintergrund",
    render: (c) => <Row on={c.config.background_mode} label="Beim Schließen im Infobereich weiterlaufen" hint={H.background}
      set={(v) => void c.patch({ background_mode: v, ...(v ? {} : { start_with_system: false }) })} /> },
  { id: "autostart", section: "start", group: "Hintergrund", label: "Mit dem System starten", hint: H.autostart,
    keys: "autostart hochfahren", when: (c) => c.autostart && c.config.background_mode,
    render: toggle("start_with_system", "Mit dem System starten", H.autostart) },

  /* ---- Darstellung ---- */
  { id: "theme", section: "look", group: "Erscheinungsbild", label: "Hell oder dunkel",
    keys: "theme dark light hell dunkel modus", render: (c) => <ThemeBlock {...c} /> },
  { id: "accent", section: "look", group: "Erscheinungsbild", label: "Akzentfarbe",
    hint: "Färbt Knöpfe, Flächen und Schein.", keys: "farbe color akzent lila blau",
    render: (c) => <AccentBlock {...c} /> },
  { id: "shade", section: "look", group: "Erscheinungsbild", label: "Grundhelligkeit", hint: H.shade,
    keys: "hintergrund helligkeit",
    render: (c) => (
      <Field label={`Grundhelligkeit: ${c.config.background_shade}`} hint={H.shade}>
        <input type="range" min={0} max={100} value={c.config.background_shade}
               onChange={(e) => void c.patch({ background_shade: +e.target.value })} />
      </Field>
    ) },
  { id: "perf", section: "look", group: "Leistung der Oberfläche", label: "Sparsame Darstellung", hint: H.perf,
    keys: "animation blur langsam", render: toggle("performance_mode", "Sparsame Darstellung", H.perf) },

  /* ---- Mods & Downloads ---- */
  { id: "curseforge", section: "inhalte", group: "Quellen", label: "CurseForge einbeziehen",
    hint: "Zusätzliche Treffer neben Modrinth. Braucht einen kostenlosen Schlüssel.", keys: "curseforge api schlüssel key quelle",
    render: (c) => <CurseforgeBlock {...c} /> },
  { id: "modupdates", section: "inhalte", group: "Quellen", label: "Auf Mod-Updates prüfen", hint: H.modUpdates,
    keys: "update aktualisieren", render: toggle("mod_update_check", "Auf Mod-Updates prüfen", H.modUpdates, true) },
  { id: "parallel", section: "inhalte", group: "Downloads", label: "Gleichzeitige Downloads", hint: H.parallel,
    keys: "download parallel geschwindigkeit",
    render: (c) => (
      <Field label={`Gleichzeitige Downloads: ${c.config.concurrent_downloads}`} hint={H.parallel}>
        <input type="range" min={1} max={32} value={c.config.concurrent_downloads}
               onChange={(e) => void c.patch({ concurrent_downloads: +e.target.value })} />
      </Field>
    ) },
  { id: "sha1", section: "inhalte", group: "Downloads", label: "Prüfsummen verifizieren", hint: H.sha1,
    keys: "sha1 prüfsumme hash integrität", render: toggle("verify_sha1", "Prüfsummen verifizieren", H.sha1) },

  /* ---- Speicher & Sicherungen ---- */
  { id: "usage", section: "daten", group: "Speicherplatz", label: "Speicherbelegung",
    keys: "speicher platz festplatte cache aufräumen ordner datenordner", render: () => <UsageBlock /> },
  { id: "snapshot", section: "daten", group: "Sicherungen", label: "Vor Mod-Änderungen automatisch sichern", hint: H.snapshot,
    keys: "backup snapshot sicherung",
    render: (c) => (
      <>
        {toggle("auto_snapshot", "Vor Mod-Änderungen automatisch sichern", H.snapshot, true)(c)}
        {(c.config.auto_snapshot ?? true) && (
          <Stepper label="Aufbewahren" unit="Sicherungen je Instanz" value={c.config.snapshot_keep ?? 5} min={1} max={30}
                   set={(v) => void c.patch({ snapshot_keep: v })} />
        )}
      </>
    ) },
  { id: "worldbackup", section: "daten", group: "Sicherungen", label: "Vor dem Start die zuletzt gespielte Welt sichern",
    hint: H.world, keys: "welt backup world",
    render: (c) => (
      <>
        {toggle("auto_world_backup", "Vor dem Start die zuletzt gespielte Welt sichern", H.world)(c)}
        {(c.config.auto_world_backup ?? false) && (
          <Stepper label="Aufbewahren" unit="automatische Sicherungen je Welt" value={c.config.world_backup_keep ?? 3} min={1} max={20}
                   set={(v) => void c.patch({ world_backup_keep: v })} />
        )}
      </>
    ) },

  /* ---- Assistent ---- */
  { id: "profile", section: "assistent", group: "Spielerprofil", label: "Lernen, wie ich spiele",
    hint: PROFILE_EXPLAINED, keys: "profil lernen privat datenschutz",
    render: toggle("player_profile", "Lernen, wie ich spiele", PROFILE_EXPLAINED) },
  { id: "forget", section: "assistent", group: "Spielerprofil", label: "Gelerntes löschen",
    keys: "zurücksetzen vergessen löschen", render: () => <ForgetRow /> },
  { id: "mistral", section: "assistent", group: "KI-Zugang", label: "Mistral-Schlüssel und Modell",
    keys: "ki ai mistral schlüssel key modell assistent", render: (c) => <AssistantBlock {...c} /> },

  /* ---- Über ---- */
  { id: "about", section: "info", group: "Launcher", label: "Version und Updates",
    keys: "version update aktualisieren neu", render: () => <AboutBlock /> },
  { id: "autoupdate", section: "info", group: "Launcher", label: "Automatisch nach Updates sehen", hint: H.autoUpdate,
    keys: "update automatisch", render: toggle("auto_update", "Automatisch nach Updates sehen", H.autoUpdate) },
  { id: "setup", section: "info", group: "Hilfe", label: "Einrichtung erneut zeigen", hint: H.setup,
    keys: "rundgang tour einführung willkommen",
    render: (c) => (
      <ActionRow label="Einrichtung erneut zeigen" hint={H.setup}>
        <Button size="sm" tone="outline" onClick={() => void c.patch({ setup_done: false })}>Anzeigen</Button>
      </ActionRow>
    ) },
  { id: "diag", section: "info", group: "Hilfe", label: "Diagnose kopieren",
    hint: "Version, System und Einstellungen als Text für eine Fehlermeldung, ohne Schlüssel oder Konten.",
    keys: "fehler bug bericht support", render: (c) => <DiagRow {...c} /> },
  { id: "transfer", section: "info", group: "Übertragen", label: "Einstellungen übertragen",
    hint: "Als Text kopieren und auf einem anderen Rechner einfügen.", keys: "export import kopieren sichern",
    render: (c) => <TransferBlock {...c} /> },
];

function norm(s: string) {
  return s.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");
}

export function Settings() {
  const config = useApp((s) => s.config);
  const patch = useApp((s) => s.patchConfig);
  const accounts = useApp((s) => s.accounts);
  const [section, setSection] = useState<SectionId>("konto");
  const [query, setQuery] = useState("");
  const [discord, setDiscord] = useState(false);
  const [autostart, setAutostart] = useState(false);
  const [ram, setRam] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const mainRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    void api.system.discordAvailable().then(setDiscord).catch(() => setDiscord(false));
    void api.system.autostartAvailable().then(setAutostart).catch(() => setAutostart(false));
    void api.java.systemRam().then(setRam).catch(() => setRam(0));
  }, []);

  // Strg+F springt in die Suche, Escape leert sie.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => { mainRef.current?.scrollTo({ top: 0 }); }, [section]);

  const ctx: Ctx | null = useMemo(
    () => (config ? { config, patch, discord, autostart } : null),
    [config, patch, discord, autostart],
  );
  const visible = useMemo(() => (ctx ? ITEMS.filter((i) => !i.when || i.when(ctx)) : []), [ctx]);

  const q = norm(query.trim());
  const hits = useMemo(() => {
    if (!q) return [];
    const words = q.split(/\s+/);
    return visible.filter((i) => {
      const sec = SECTIONS.find((s) => s.id === i.section)!.label;
      const hay = norm(`${i.label} ${i.hint ?? ""} ${i.keys ?? ""} ${i.group} ${sec}`);
      return words.every((w) => hay.includes(w));
    });
  }, [q, visible]);

  if (!ctx || !config) return null;

  const active = accounts.find((a) => a.active);
  const subtitle: Record<SectionId, string> = {
    konto: active ? active.username : "kein Konto",
    leistung: `${fmtGb(config.max_ram)} RAM${config.java_path ? " · eigenes Java" : ""}`,
    start: [config.close_on_launch && "schließt", config.background_mode && "Hintergrund"].filter(Boolean).join(" · ") || "Standard",
    look: config.theme === "dark" ? "Dunkel" : "Hell",
    inhalte: (config.curseforge_enabled ?? true) ? "Modrinth + CurseForge" : "Modrinth",
    daten: (config.auto_snapshot ?? true) ? "Sicherung an" : "Sicherung aus",
    assistent: config.player_profile ? "Profil an" : "Profil aus",
    info: "",
  };

  const shown = q ? hits : visible.filter((i) => i.section === section);
  const groups: { key: string; title: string; items: Item[] }[] = [];
  for (const it of shown) {
    const key = q ? it.section : it.group;
    let g = groups.find((x) => x.key === key);
    if (!g) {
      g = { key, title: q ? SECTIONS.find((s) => s.id === it.section)!.label : it.group, items: [] };
      groups.push(g);
    }
    g.items.push(it);
  }
  const cur = SECTIONS.find((s) => s.id === section)!;

  return (
    <>
      <header className="topbar">
        <div className="topbar__lead"><h1 className="topbar__title">Einstellungen</h1></div>
        <div className="topbar__spacer" />
        <label className="cfg__search">
          <Icon name="search" size={15} />
          <input ref={searchRef} value={query} placeholder="Einstellung suchen …  Strg+F"
                 aria-label="Einstellungen durchsuchen"
                 onChange={(e) => setQuery(e.target.value)}
                 onKeyDown={(e) => { if (e.key === "Escape") setQuery(""); }} />
          {query && (
            <button className="cfg__search-x" aria-label="Suche leeren" onClick={() => setQuery("")}>
              <Icon name="close" size={13} />
            </button>
          )}
        </label>
      </header>

      <div className="cfg">
        <nav className="cfg__nav" aria-label="Bereiche">
          {SECTIONS.map((s) => {
            const n = q ? hits.filter((h) => h.section === s.id).length : 0;
            return (
              <button key={s.id}
                      className={`cfg__nav-item${!q && section === s.id ? " is-on" : ""}${q && !n ? " is-dim" : ""}`}
                      aria-current={!q && section === s.id ? "page" : undefined}
                      onClick={() => { setSection(s.id); setQuery(""); }}>
                <Icon name={s.icon} size={17} />
                <span className="cfg__nav-text">
                  <span className="cfg__nav-label">{s.label}</span>
                  {subtitle[s.id] && <span className="cfg__nav-sub u-truncate">{subtitle[s.id]}</span>}
                </span>
                {n > 0 && <span className="cfg__nav-count">{n}</span>}
              </button>
            );
          })}
          {ram > 0 && <p className="cfg__nav-foot">Dieser Rechner: {fmtGb(ram)} Arbeitsspeicher</p>}
        </nav>

        <div className="cfg__main u-scroll" ref={mainRef}>
          {q ? (
            <div className="cfg__head">
              <h2>{hits.length ? `${hits.length} Treffer für „${query.trim()}“` : `Nichts gefunden für „${query.trim()}“`}</h2>
              {!hits.length && <p>Versuch es mit einem anderen Wort, etwa „RAM“, „Farbe“ oder „Backup“.</p>}
            </div>
          ) : (
            <div className="cfg__head">
              <span className="cfg__head-icon"><Icon name={cur.icon} size={20} /></span>
              <h2>{cur.label}</h2>
            </div>
          )}

          {groups.map((g) => (
            <section className="cfg__group" key={g.key}>
              <h3 className="cfg__group-title">
                <span>{g.title}</span>
                {q && (
                  <button className="cfg__jump" onClick={() => { setSection(g.key as SectionId); setQuery(""); }}>
                    Bereich öffnen <Icon name="chevron" size={12} />
                  </button>
                )}
              </h3>
              <div className="cfg__card">
                {g.items.map((it) => <div className="cfg__item" key={it.id}>{it.render(ctx)}</div>)}
              </div>
            </section>
          ))}
        </div>
      </div>
    </>
  );
}

/* ---- Bausteine ------------------------------------------------------- */

function fmtGb(mb: number) {
  const gb = mb / 1024;
  return `${gb >= 10 || Number.isInteger(gb) ? Math.round(gb) : gb.toFixed(1).replace(".", ",")} GB`;
}

function fmtBytes(b: number) {
  if (b < 1024 * 1024) return `${Math.max(b ? 1 : 0, Math.round(b / 1024))} KB`;
  if (b < 1024 ** 3) return `${Math.round(b / 1024 / 1024)} MB`;
  return `${(b / 1024 ** 3).toFixed(1).replace(".", ",")} GB`;
}

function Row({ label, hint, on, set }: {
  label: string; hint?: string; on: boolean; set: (v: boolean) => void;
}) {
  return (
    <div className="setrow">
      <div className="setrow__text">
        <span className="setrow__label">{label}</span>
        {hint && <span className="field__hint">{hint}</span>}
      </div>
      <Switch checked={on} onChange={set} label={label} />
    </div>
  );
}

function ActionRow({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="setrow">
      <div className="setrow__text">
        <span className="setrow__label">{label}</span>
        {hint && <span className="field__hint">{hint}</span>}
      </div>
      {children}
    </div>
  );
}

function Stepper({ label, unit, value, min, max, set }: {
  label: string; unit: string; value: number; min: number; max: number; set: (v: number) => void;
}) {
  return (
    <div className="setrow setrow--sub">
      <span className="setrow__label">{label}</span>
      <div className="stepper" role="group" aria-label={label}>
        <button aria-label="Weniger" disabled={value <= min} onClick={() => set(value - 1)}>−</button>
        <span>{value}</span>
        <button aria-label="Mehr" disabled={value >= max} onClick={() => set(value + 1)}>+</button>
      </div>
      <span className="stepper__unit">{unit}</span>
    </div>
  );
}

/* ---- Konto ----------------------------------------------------------- */

function AccountsBlock() {
  const accounts = useApp((s) => s.accounts);
  const notify = useApp((s) => s.notify);
  const reload = useApp((s) => s.reloadAccounts);
  const config = useApp((s) => s.config);
  const [busy, setBusy] = useState(false);
  const [device, setDevice] = useState<DeviceLogin | null>(null);
  const eigene = !!config?.own_login;

  async function startMicrosoft() {
    setBusy(true);
    try {
      setDevice(await api.auth.startDevice());
    } catch (e) {
      notify({ kind: "risk", title: "Anmeldung nicht möglich", detail: String(e) });
    } finally { setBusy(false); }
  }

  /* Jede Aenderung muss die Liste neu laden. Ohne das aendert sich an der
     Oberflaeche nichts und die Knoepfe wirken wirkungslos. */
  async function run(label: string, fn: () => Promise<unknown>) {
    setBusy(true);
    try {
      await fn();
      await reload();
    } catch (e) {
      notify({ kind: "risk", title: label, detail: String(e) });
    } finally { setBusy(false); }
  }

  return (
    <div className="cfg__stack">
      {!accounts.length && (
        <Empty icon="spark" title="Kein Konto"
               detail={eigene
                 ? "Melde dich mit Microsoft an, um auf öffentlichen Servern zu spielen."
                 : "Die Microsoft-Anmeldung passiert im offiziellen Minecraft-Launcher. Hier gibt es nur Offline-Konten."} />
      )}

      <ul className="acc__list">
        {accounts.map((a) => (
          <li className={`acc${a.active ? " is-active" : ""}`} key={a.id}>
            <Avatar name={a.username} uuid={a.uuid} skinUrl={a.skin_url} size={38} />
            <div className="mod__id">
              <span className="mod__name">{a.username}</span>
              <span className="mod__file">{a.uuid}</span>
            </div>
            <Badge tone={a.account_type === "offline" ? "warn" : "ok"}>
              {a.account_type === "offline" ? "Offline" : "Microsoft"}
            </Badge>
            {a.active && <Badge tone="accent">aktiv</Badge>}
            {!a.active && (
              <Button size="sm" disabled={busy}
                      onClick={() => void run("Konto konnte nicht aktiviert werden",
                                              () => api.auth.activate(a.id))}>
                Verwenden
              </Button>
            )}
            <button className="mod__x" aria-label={`${a.username} entfernen`}
                    disabled={busy}
                    onClick={() => void run("Konto konnte nicht entfernt werden",
                                            () => api.auth.remove(a.id))}>
              <Icon name="trash" size={15} />
            </button>
          </li>
        ))}
      </ul>

      {eigene ? (
        <div className="acc__add">
          <Button tone="primary" icon="plus" busy={busy} onClick={() => void startMicrosoft()}>
            Microsoft-Konto hinzufügen
          </Button>
        </div>
      ) : (
        <p className="set__note">
          Die Microsoft-Anmeldung übernimmt der offizielle Minecraft-Launcher: „Spielen“ legt die Instanz
          dort als Profil an und öffnet ihn. Melde dich dort einmal an, hier ist nichts einzutragen.
        </p>
      )}

      {device && (
        <DeviceCode
          start={device}
          onDone={async (konto) => {
            setDevice(null);
            await reload();
            notify({ kind: "ok", title: `Angemeldet als ${konto.username}` });
          }}
          onCancel={() => setDevice(null)}
        />
      )}
    </div>
  );
}

function OfflineBlock() {
  const notify = useApp((s) => s.notify);
  const reload = useApp((s) => s.reloadAccounts);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);

  async function add(e: React.FormEvent) {
    e.preventDefault();
    const n = name.trim();
    if (!n) return;
    setBusy(true);
    try {
      await api.auth.addOffline(n);
      await reload();
      setName("");
      notify({ kind: "ok", title: `Offline-Konto „${n}“ angelegt` });
    } catch (err) {
      notify({ kind: "risk", title: "Konto konnte nicht angelegt werden", detail: String(err) });
    } finally { setBusy(false); }
  }

  return (
    <div className="cfg__stack">
      <div className="setrow__text">
        <span className="setrow__label">Offline-Konto anlegen</span>
        <span className="field__hint">
          Ohne Anmeldung. Die UUID folgt fest aus dem Namen, damit Welten und Inventare bleiben.
          Öffentliche Server mit Echtheitsprüfung lehnen solche Konten ab.
        </span>
      </div>
      <form className="acc__offline" onSubmit={add}>
        <input className="input" placeholder="Spielername"
               value={name} maxLength={16}
               onChange={(e) => setName(e.target.value.replace(/[^\w]/g, ""))}
               aria-label="Spielername für Offline-Konto" />
        <Button tone="outline" icon="plus" type="submit" busy={busy} disabled={!name.trim()}>
          Anlegen
        </Button>
      </form>
    </div>
  );
}

/* ---- Microsoft-Anmeldung --------------------------------------------- */

export interface DeviceLogin {
  user_code: string; verification_uri: string; device_code: string; interval: number;
}

/** Zeigt den Code und fragt so lange nach, bis die Anmeldung steht.
 *
 *  Der Knopf allein half nicht: er holte den Code und warf ihn weg. Ohne
 *  Anzeige und ohne Nachfragen kam nie ein Konto zustande.
 *
 *  Der Abstand zwischen zwei Abfragen kommt von Microsoft (`interval`,
 *  meist 5s) und wird bei einem `slow_down` vergroessert -- ein fester,
 *  zu kurzer Abstand kann dazu fuehren, dass Microsoft die Anmeldung
 *  zwischendurch drosselt oder ganz ablehnt. */
export function DeviceCode({ start, onDone, onCancel }: {
  start: DeviceLogin;
  onDone: (a: Account) => void | Promise<void>;
  onCancel: () => void;
}) {
  const [fehler, setFehler] = useState("");
  const [kopiert, setKopiert] = useState(false);
  /* onDone kommt meist als neuer Inline-Pfeil -- über eine Ref, damit ein
     Neurendern der Eltern die Abfrage nicht neu startet. */
  const fertig = useRef(onDone);
  fertig.current = onDone;

  useEffect(() => {
    let laeuft = true;
    let abstandMs = Math.max(start.interval, 1) * 1000;
    const tick = async () => {
      while (laeuft) {
        await new Promise((r) => setTimeout(r, abstandMs));
        if (!laeuft) return;
        try {
          const ergebnis = await api.auth.poll(start.device_code);
          if (!laeuft) return; // inzwischen abgebrochen
          if (ergebnis.status === "ready") { laeuft = false; void fertig.current(ergebnis.account); return; }
          if (ergebnis.status === "slow_down") { abstandMs += 5000; }
        } catch (e) {
          if (!laeuft) return;
          laeuft = false;
          setFehler(String(e));
          return;
        }
      }
    };
    void tick();
    return () => { laeuft = false; };
  }, [start.device_code, start.interval]);

  return (
    <div className="sheet__scrim" onClick={onCancel}>
      <div className="dev" role="dialog" aria-label="Microsoft-Anmeldung"
           onClick={(e) => e.stopPropagation()}>
        <h2 className="set__h">Bei Microsoft anmelden</h2>
        <p className="set__note">
          Öffne die Seite und gib den Code ein. Sobald das erledigt ist,
          erscheint das Konto hier von selbst.
        </p>

        <button className="dev__code" title="Code kopieren"
                onClick={() => {
                  void navigator.clipboard.writeText(start.user_code);
                  setKopiert(true);
                }}>
          {start.user_code}
          <Icon name={kopiert ? "check" : "clone"} size={16} />
        </button>

        <Button tone="primary" icon="compass"
                onClick={() => void api.system.openExternal(start.verification_uri)}>
          {start.verification_uri}
        </Button>

        {fehler
          ? <p className="dev__err">{fehler}</p>
          : <p className="dev__wait"><span className="btn__spin" /> Warte auf die Anmeldung…</p>}

        <Button tone="ghost" onClick={onCancel}>Abbrechen</Button>
      </div>
    </div>
  );
}

/* ---- Arbeitsspeicher ------------------------------------------------- */

/** Was Minecraft sinnvoll bekommt: Vanilla kommt mit 4 GB aus, große
 *  Modpacks wollen 6-8 GB. Mehr als die Hälfte des Systems nimmt dem
 *  Rest die Luft, und über 12 GB werden die GC-Pausen eher länger. */
function ramAdvice(sys: number) {
  if (!sys) return 4096;
  if (sys <= 6144) return 2048;
  if (sys <= 8192) return 3072;
  if (sys <= 12288) return 4096;
  if (sys <= 16384) return 6144;
  return 8192;
}

function RamBlock({ config, patch }: Ctx) {
  const [sys, setSys] = useState(0);
  useEffect(() => { void api.java.systemRam().then(setSys).catch(() => setSys(0)); }, []);
  const cap = Math.max(4096, Math.min(sys ? sys - 1024 : 16384, 32768));
  const advice = ramAdvice(sys);
  const max = Math.min(config.max_ram, cap);
  const share = sys ? config.max_ram / sys : 0;
  const tone = config.max_ram < 2048 ? "warn" : share > 0.75 ? "risk" : share > 0.5 ? "warn" : "ok";
  const verdict = config.max_ram < 2048
    ? "Knapp – schon Vanilla ruckelt damit."
    : share > 0.75 ? "Zu viel – dem System bleibt kaum etwas, es fängt an auszulagern."
    : share > 0.5 ? "Viel – lohnt sich nur für große Modpacks."
    : config.max_ram > 12288 ? "Über 12 GB bringt selten etwas, die Speicherbereinigung pausiert dann länger."
    : config.max_ram >= advice ? "Passt, auch für größere Modpacks."
    : "Passt für Vanilla und leichte Mods.";
  const presets = [2048, 4096, 6144, 8192, 12288].filter((p) => p <= cap);
  const pos = (v: number) => `${((v - 1024) / (cap - 1024)) * 100}%`;

  function setMax(v: number) {
    void patch({ max_ram: v, ...(config.min_ram > v ? { min_ram: v } : {}) });
  }

  return (
    <div className="ram">
      <div className="ram__top">
        <div>
          <span className="ram__value">{fmtGb(config.max_ram)}</span>
          <span className="ram__of">{sys ? ` von ${fmtGb(sys)}` : ""}</span>
        </div>
        <span className={`ram__verdict is-${tone}`}>{verdict}</span>
      </div>
      <div className="ram__track">
        <input type="range" min={1024} max={cap} step={512} value={max}
               aria-label="Maximaler Arbeitsspeicher"
               onChange={(e) => setMax(+e.target.value)}
               style={{ ["--fill" as string]: pos(max) }}
               className={`ram__range is-${tone}`} />
        <span className="ram__mark" style={{ left: pos(advice) }} title={`Empfohlen: ${fmtGb(advice)}`} />
      </div>
      <div className="ram__presets">
        {presets.map((p) => (
          <button key={p} className={`chip${config.max_ram === p ? " is-on" : ""}`} onClick={() => setMax(p)}>
            {fmtGb(p)}{p === advice ? " · empfohlen" : ""}
          </button>
        ))}
      </div>
      <details className="ram__more">
        <summary>Startwert (Minimum): {fmtGb(config.min_ram)}</summary>
        <p className="field__hint">
          Wie viel Java sofort reserviert. Gleich dem Maximum vermeidet Nachfordern während des Spielens,
          kleiner lässt dem System mehr Luft, solange Minecraft wenig braucht.
        </p>
        <div className="ram__presets">
          {[512, 1024, 2048, config.max_ram].filter((v, i, a) => v <= config.max_ram && a.indexOf(v) === i).map((v) => (
            <button key={v} className={`chip${config.min_ram === v ? " is-on" : ""}`}
                    onClick={() => void patch({ min_ram: v })}>
              {v === config.max_ram ? "wie Maximum" : v < 1024 ? `${v} MB` : fmtGb(v)}
            </button>
          ))}
        </div>
      </details>
    </div>
  );
}

/* ---- Java ------------------------------------------------------------ */

function JavaBlock({ config, patch }: Ctx) {
  const notify = useApp((s) => s.notify);
  const [list, setList] = useState<JavaInfo[]>([]);
  const [custom, setCustom] = useState("");
  const [checked, setChecked] = useState<JavaInfo | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void api.java.listInstalled().then(setList).catch(() => setList([]));
  }, []);

  const inList = list.some((j) => j.path === config.java_path);

  async function check(path: string) {
    setBusy(true);
    try {
      const info = await api.java.check(path);
      setChecked(info);
      await patch({ java_path: info.path });
      setCustom("");
      notify({ kind: "ok", title: `Java ${info.version} übernommen`, detail: info.vendor });
    } catch (e) {
      notify({ kind: "risk", title: "Kein brauchbares Java", detail: String(e) });
    } finally { setBusy(false); }
  }

  return (
    <div className="cfg__stack">
      <div className="java__list" role="radiogroup" aria-label="Java-Laufzeit">
        <button role="radio" aria-checked={!config.java_path}
                className={`java__opt${!config.java_path ? " is-on" : ""}`}
                onClick={() => void patch({ java_path: "" })}>
          <span className="java__radio" />
          <span className="java__text">
            <strong>Automatisch <small>empfohlen</small></strong>
            <span>Passend zur Minecraft-Version; fehlendes Java lädt der Launcher selbst.</span>
          </span>
        </button>
        {list.map((j) => (
          <button key={j.path} role="radio" aria-checked={config.java_path === j.path}
                  className={`java__opt${config.java_path === j.path ? " is-on" : ""}`}
                  onClick={() => void patch({ java_path: j.path })}>
            <span className="java__radio" />
            <span className="java__text">
              <strong>Java {j.major} <small>{j.version} · {j.vendor}</small></strong>
              <span className="u-truncate">{j.path}</span>
            </span>
            {j.is_bundled && <Badge>vom Launcher</Badge>}
          </button>
        ))}
        {config.java_path && !inList && (
          <div className="java__opt is-on" role="radio" aria-checked>
            <span className="java__radio" />
            <span className="java__text">
              <strong>Eigener Pfad {checked?.path === config.java_path && <small>Java {checked.version}</small>}</strong>
              <span className="u-truncate">{config.java_path}</span>
            </span>
          </div>
        )}
      </div>
      <p className="field__hint">
        Ein festes Java gilt für alle Instanzen ohne eigene Wahl – alte Versionen (bis 1.16) brauchen Java 8,
        neue Java 21. Im Zweifel auf „Automatisch“ lassen.
      </p>
      <form className="cf__key-row" onSubmit={(e) => { e.preventDefault(); if (custom.trim()) void check(custom.trim()); }}>
        <input className="input" value={custom} placeholder="Anderen Pfad prüfen, z. B. /usr/lib/jvm/java-21/bin/java"
               aria-label="Eigener Java-Pfad" onChange={(e) => setCustom(e.target.value)} />
        <Button tone="outline" type="submit" busy={busy} disabled={!custom.trim()}>Prüfen</Button>
      </form>
    </div>
  );
}

/* ---- Darstellung ----------------------------------------------------- */

const ACCENTS = ["#7c5cff", "#3b82f6", "#10b981", "#f59e0b", "#ef4444", "#ec4899", "#14b8a6"];

function ThemeBlock({ config, patch }: Ctx) {
  return (
    <div className="theme__pick" role="radiogroup" aria-label="Helligkeit">
      {(["dark", "light"] as const).map((t) => (
        <button key={t} role="radio" aria-checked={config.theme === t}
                className={`theme__card is-${t}${config.theme === t ? " is-on" : ""}`}
                onClick={() => void patch({ theme: t })}>
          <span className="theme__mini" aria-hidden>
            <span className="theme__mini-nav" />
            <span className="theme__mini-body">
              <span className="theme__mini-line" />
              <span className="theme__mini-line is-short" />
              <span className="theme__mini-btn" />
            </span>
          </span>
          <span className="theme__label">{t === "dark" ? "Dunkel" : "Hell"}</span>
        </button>
      ))}
    </div>
  );
}

function AccentBlock({ config, patch }: Ctx) {
  return (
    <div className="cfg__stack">
      <div className="setrow__text">
        <span className="setrow__label">Akzentfarbe</span>
        <span className="field__hint">Bestimmt nicht nur Knöpfe – auch Grundflächen, Schein und Kachelfarben leiten sich daraus ab.</span>
      </div>
      <div className="swatches">
        {ACCENTS.map((hex) => (
          <button key={hex}
                  className={`swatch${config.accent_color === hex ? " is-on" : ""}`}
                  style={{ background: hex }}
                  aria-label={`Akzentfarbe ${hex}`}
                  onClick={() => void patch({ accent_color: hex })} />
        ))}
        <input type="color" className="swatch swatch--pick" value={config.accent_color}
               onChange={(e) => void patch({ accent_color: e.target.value })}
               aria-label="Eigene Akzentfarbe" />
      </div>
      <div className="look__preview" aria-label="Vorschau">
        <span className="look__preview-label">Vorschau</span>
        <Button tone="primary" size="sm" icon="play">Spielen</Button>
        <Button tone="outline" size="sm">Abbrechen</Button>
        <Badge tone="accent">neu</Badge>
        <Badge tone="ok">läuft</Badge>
        <Switch checked onChange={() => {}} label="Vorschau-Schalter" />
      </div>
    </div>
  );
}

/* ---- CurseForge ------------------------------------------------------ */

function CurseforgeBlock({ config, patch }: Ctx) {
  const notify = useApp((s) => s.notify);
  const [status, setStatus] = useState<api.CurseforgeStatus | null>(null);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const on = config.curseforge_enabled ?? true;

  useEffect(() => {
    void api.curseforge.status().then(setStatus).catch(() => setStatus(null));
  }, []);

  async function save(value: string | null) {
    setBusy(true);
    try {
      const next = await api.curseforge.setKey(value);
      setStatus(next);
      setDraft("");
      notify(next.configured
        ? { kind: "ok", title: "CurseForge-Schlüssel hinterlegt" }
        : { kind: "info", title: "CurseForge-Schlüssel entfernt" });
    } catch (e) {
      notify({ kind: "risk", title: "Schlüssel abgelehnt", detail: String(e) });
    } finally { setBusy(false); }
  }

  return (
    <>
      <Row label="CurseForge einbeziehen" hint="Zusätzliche Treffer neben Modrinth."
           on={on} set={(v) => void patch({ curseforge_enabled: v })} />
      {on && (
        <div className="cf__key">
          {status?.configured ? (
            <div className="acc is-active">
              <Icon name="check" size={17} />
              <div className="mod__id">
                <span className="mod__name">CurseForge-Schlüssel hinterlegt</span>
                <span className="mod__file">{status.key_hint}</span>
              </div>
              {status.from_env && <Badge tone="warn">aus Umgebung</Badge>}
              <Button size="sm" tone="danger" icon="trash" busy={busy} onClick={() => void save(null)}>
                Entfernen
              </Button>
            </div>
          ) : (
            <p className="set__note">
              Ohne Schlüssel läuft die Suche allein über Modrinth – CurseForge liefert dann einfach keine
              zusätzlichen Treffer. Einen kostenlosen Schlüssel gibt es unter{" "}
              <a href="#" onClick={(e) => {
                e.preventDefault();
                void api.system.openExternal("https://console.curseforge.com/");
              }}>console.curseforge.com</a>.
            </p>
          )}
          <div className="cf__key-row">
            <input className="input" type="password" autoComplete="off" aria-label="CurseForge-API-Schlüssel"
                   placeholder={status?.configured ? "Neuen Schlüssel eintragen…" : "Schlüssel einfügen"}
                   value={draft} onChange={(e) => setDraft(e.target.value)} />
            <Button tone="primary" icon="check" busy={busy}
                    disabled={!draft.trim()} onClick={() => void save(draft.trim())}>
              Speichern
            </Button>
          </div>
        </div>
      )}
    </>
  );
}

/* ---- Speicher -------------------------------------------------------- */

const PART_HUE: Record<string, number> = {
  instances: 262, bedrock: 200, game: 150, java: 30, snapshots: 330, trash: 0, rust: 15,
  cache: 50, logs: 90, downloads: 180,
};

function UsageBlock() {
  const notify = useApp((s) => s.notify);
  const [data, setData] = useState<api.DataOverview | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = () => void api.data.overview().then(setData).catch(() => setData(null));
  useEffect(load, []);

  async function clean(key: string, label: string) {
    setBusy(key);
    try {
      const freed = await api.data.clean(key);
      notify({ kind: "ok", title: `${label} geleert`, detail: `${fmtBytes(freed)} frei` });
      load();
    } catch (e) {
      notify({ kind: "risk", title: "Leeren fehlgeschlagen", detail: String(e) });
    } finally { setBusy(null); }
  }

  if (!data) return <p className="set__note">Speicherbelegung wird ermittelt …</p>;

  const parts = data.parts.filter((p) => p.bytes > 0);
  const sum = parts.reduce((n, p) => n + p.bytes, 0) || 1;
  const cleanable = data.parts.filter((p) => p.cleanable).reduce((n, p) => n + p.bytes, 0);
  const hue = (k: string) => `hsl(${PART_HUE[k] ?? 0} 65% 58%)`;

  return (
    <div className="usage">
      <div className="usage__top">
        <div>
          <span className="ram__value">{fmtBytes(data.total)}</span>
          <span className="ram__of"> belegt der Launcher</span>
        </div>
        <Button size="sm" tone="outline" icon="folder" onClick={() => {
          void api.data.openFolder().catch((e) => notify({ kind: "risk", title: "Ordner ließ sich nicht öffnen", detail: String(e) }));
        }}>Ordner öffnen</Button>
      </div>
      <div className="usage__bar" role="img" aria-label="Aufteilung des Speichers">
        {parts.map((p) => (
          <span key={p.key} style={{ width: `${(p.bytes / sum) * 100}%`, background: hue(p.key) }}
                title={`${p.label}: ${fmtBytes(p.bytes)}`} />
        ))}
      </div>
      <ul className="usage__list">
        {data.parts.map((p) => (
          <li key={p.key}>
            <span className="usage__dot" style={{ background: hue(p.key) }} />
            <span className="usage__text">
              <strong>{p.label}</strong>
              <span>{p.detail}</span>
            </span>
            <span className="usage__size">{fmtBytes(p.bytes)}</span>
            {p.cleanable && (
              <Button size="sm" tone="ghost" busy={busy === p.key} disabled={p.bytes === 0 || !!busy}
                      onClick={() => void clean(p.key, p.label)}>
                Leeren
              </Button>
            )}
          </li>
        ))}
      </ul>
      <p className="field__hint">
        Leeren lässt sich nur, was der Launcher bei Bedarf neu erzeugt{cleanable ? ` – zusammen ${fmtBytes(cleanable)}` : ""}.
        Alles liegt in <code>{data.root}</code>.
      </p>
    </div>
  );
}

/* ---- Assistent ------------------------------------------------------- */

function ForgetRow() {
  const notify = useApp((s) => s.notify);
  const [sure, setSure] = useState(false);
  return (
    <ActionRow label="Gelerntes löschen"
               hint="Setzt Spielerprofil und Gedächtnis des Assistenten zurück. Die Statistiken deiner Welten bleiben.">
      {sure ? (
        <div className="cfg__confirm">
          <Button size="sm" tone="ghost" onClick={() => setSure(false)}>Nein</Button>
          <Button size="sm" tone="danger" icon="trash" onClick={() => {
            setSure(false);
            void api.profile.forget().then(() => notify({ kind: "ok", title: "Gelerntes gelöscht" }))
              .catch((e) => notify({ kind: "risk", title: "Löschen fehlgeschlagen", detail: String(e) }));
          }}>Wirklich löschen</Button>
        </div>
      ) : (
        <Button size="sm" tone="outline" icon="trash" onClick={() => setSure(true)}>Löschen</Button>
      )}
    </ActionRow>
  );
}

/* Optional. Ohne Schlüssel bleibt der Launcher vollständig bedienbar:
   die Absturzanalyse läuft dann über die Regeltafel, die Suche über
   Stichwörter. */
function AssistantBlock({ config, patch }: Ctx) {
  const notify = useApp((s) => s.notify);
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [models, setModels] = useState<AiModel[]>([]);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => { void api.ai.status().then(setStatus).catch(() => setStatus(null)); }, []);

  /* Die Modellliste kommt vom Dienst, nicht aus einer fest verdrahteten
     Aufzählung -- so steht dort genau das, was der Schlüssel freischaltet. */
  useEffect(() => {
    if (!status?.configured) { setModels([]); return; }
    void api.ai.models().then(setModels).catch(() => setModels([]));
  }, [status?.configured]);

  /* Steht in der Konfiguration ein Modell, das es nicht mehr gibt, würde
     der Launcher es stur weiterbenutzen und scheitern. */
  const verschwunden = models.length > 0 && !!status && !models.some((m) => m.id === status.model);

  async function save(value: string | null) {
    setBusy(true);
    try {
      const next = await api.ai.setKey(value);
      setStatus(next);
      setDraft("");
      notify(next.configured
        ? { kind: "ok", title: "Schlüssel hinterlegt" }
        : { kind: "info", title: "Schlüssel entfernt" });
    } catch (e) {
      notify({ kind: "risk", title: "Schlüssel abgelehnt", detail: String(e) });
    } finally { setBusy(false); }
  }

  return (
    <div className="cfg__stack">
      <p className="set__note">
        Freiwillig. Ohne Schlüssel arbeitet der Launcher vollständig: Absturzanalyse über die eingebaute
        Regeltafel, Suche über Stichwörter. Mit Schlüssel kommen freie Suchwünsche, Konflikterklärungen im
        Klartext und eine zweite Meinung zur Absturzursache dazu.
      </p>

      {status?.configured && (
        <div className="acc is-active">
          <Icon name="check" size={17} />
          <div className="mod__id">
            <span className="mod__name">Mistral-Schlüssel hinterlegt</span>
            <span className="mod__file">{status.key_hint}</span>
          </div>
          {status.from_env && <Badge tone="warn">aus Umgebung</Badge>}
          <Button size="sm" tone="danger" icon="trash" busy={busy} onClick={() => void save(null)}>Entfernen</Button>
        </div>
      )}

      <Field label={status?.configured ? "Neuer Schlüssel" : "Mistral-API-Schlüssel"}
             hint="Liegt in secrets.json im Datenordner, nur für dich lesbar. Eine gesetzte Umgebungsvariable MISTRAL_API_KEY hat Vorrang. Erstellen im Mistral-Konto unter „API Keys“.">
        <div className="cf__key-row">
          <input className="input" type="password" autoComplete="off"
                 placeholder={status?.configured ? "Neuen Schlüssel eintragen…" : "Schlüssel einfügen"}
                 value={draft} onChange={(e) => setDraft(e.target.value)} />
          <Button tone="primary" icon="check" busy={busy} disabled={!draft.trim()} onClick={() => void save(draft.trim())}>
            Speichern
          </Button>
        </div>
      </Field>

      {status?.configured && (
        <>
          {verschwunden && (
            <p className="set__warn">
              <Icon name="warn" size={14} />
              <span>
                <strong>{status.model}</strong> steht in deinem Zugang nicht mehr zur Verfügung – vermutlich
                zurückgezogen. Wähle ein anderes, sonst schlagen die Assistenzfunktionen fehl.
              </span>
            </p>
          )}
          {status.rejected.length > 0 && (
            <p className="set__note">
              Dieses Modell nimmt {status.rejected.join(" und ")} nicht an – der Launcher lässt es deshalb weg.
            </p>
          )}
          <Field label="Modell" hint="Kleinere Modelle antworten schneller und haben beim kostenlosen Zugang die großzügigere Ratengrenze.">
            <select className="input" value={status.model}
                    onChange={(e) => {
                      const model = e.target.value;
                      setStatus({ ...status, model });
                      void api.ai.setModel(model);
                    }}>
              {models.length === 0 && <option value={status.model}>{status.model}</option>}
              {models.map((m) => (
                <option key={m.id} value={m.id}>{m.id}{m.description ? ` — ${m.description}` : ""}</option>
              ))}
            </select>
          </Field>
          <Row label="Denkaufwand anfordern"
               hint="Gründlicher, dafür langsamer. Nimmt ein Modell den Parameter nicht an, lässt der Launcher ihn weg."
               on={config.ai_reasoning ?? true} set={(v) => void patch({ ai_reasoning: v })} />
          <Row label="Werkzeuge bei der Absturzanalyse"
               hint="Websuche und Codeausführung – nur bei Abstürzen, die keine eingebaute Regel erkennt."
               on={config.ai_tools ?? true} set={(v) => void patch({ ai_tools: v })} />
        </>
      )}
    </div>
  );
}

/* ---- Über ------------------------------------------------------------ */

function AboutBlock() {
  const notify = useApp((s) => s.notify);
  const playing = useApp((s) => s.running.length > 0);
  const [version, setVersion] = useState("");
  const [state, setState] = useState<"idle" | "checking" | "current" | "found" | "error">("idle");
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => { void api.updater.version().then(setVersion).catch(() => setVersion("")); }, []);

  async function look() {
    setState("checking");
    try {
      const found = await api.updater.check();
      setInfo(found);
      setState(found ? "found" : "current");
    } catch {
      setState("error");
    }
  }

  async function install() {
    if (!info) return;
    setBusy(true);
    try {
      if (info.install === "manual") {
        const path = await api.updater.install(info.url, info.filename);
        notify({ kind: "ok", title: "Update heruntergeladen", detail: path });
      } else {
        // Der Launcher beendet sich gleich und startet neu.
        await api.updater.apply();
      }
    } catch (e) {
      notify({ kind: "risk", title: "Update fehlgeschlagen", detail: String(e) });
    } finally { setBusy(false); }
  }

  return (
    <div className="about">
      <div className="about__head">
        <span className="about__logo"><Icon name="grass" size={24} /></span>
        <div className="about__text">
          <strong>BuildMC Launcher</strong>
          <span>Version {version || "…"}</span>
        </div>
        <Button size="sm" tone="outline" icon="refresh" busy={state === "checking"} onClick={() => void look()}>
          Nach Updates sehen
        </Button>
      </div>
      {state === "current" && <p className="about__ok"><Icon name="check" size={14} /> Du hast die neueste Version.</p>}
      {state === "error" && <p className="set__note">Update-Server nicht erreichbar. Später noch einmal versuchen.</p>}
      {state === "found" && info && (
        <div className="about__update">
          <div>
            <strong>Version {info.version.replace(/^v/, "")} ist da</strong>
            <ul>{(info.summary.length ? info.summary : ["Fehlerbehebungen und Verbesserungen"]).map((l) => <li key={l}>{l}</li>)}</ul>
            {playing && <p className="field__hint">Beende erst das Spiel, dann kann der Launcher neu starten.</p>}
          </div>
          <Button tone="primary" size="sm" icon="download" busy={busy} disabled={playing} onClick={() => void install()}>
            {info.install === "manual" ? "Herunterladen" : "Jetzt aktualisieren"}
          </Button>
        </div>
      )}
    </div>
  );
}

function DiagRow({ config }: Ctx) {
  const notify = useApp((s) => s.notify);
  const instances = useApp((s) => s.instances);
  async function copy() {
    const [version, ram] = await Promise.all([
      api.updater.version().catch(() => "?"), api.java.systemRam().catch(() => 0),
    ]);
    const lines = [
      `BuildMC Launcher ${version}`,
      `System: ${navigator.userAgent}`,
      `Arbeitsspeicher: ${fmtGb(ram)} · Minecraft max ${fmtGb(config.max_ram)}, min ${fmtGb(config.min_ram)}`,
      `Java: ${config.java_path ? "eigener Pfad" : "automatisch"} · ZGC ${config.use_zgc ? "an" : "aus"}`,
      `Instanzen: ${instances.length} (${[...new Set(instances.map((i) => i.loader))].join(", ")})`,
      `Downloads: ${config.concurrent_downloads} parallel · SHA1 ${config.verify_sha1 ? "an" : "aus"}`,
      `Eigene Anmeldung: ${config.own_login ? "an" : "aus"} · Hintergrund ${config.background_mode ? "an" : "aus"}`,
    ];
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      notify({ kind: "ok", title: "Diagnose kopiert", detail: "Ohne Schlüssel, Konten oder Pfade." });
    } catch (e) {
      notify({ kind: "risk", title: "Kopieren fehlgeschlagen", detail: String(e) });
    }
  }
  return (
    <ActionRow label="Diagnose kopieren" hint="Version, System und Einstellungen als Text für eine Fehlermeldung, ohne Schlüssel oder Konten.">
      <Button size="sm" tone="outline" icon="clone" onClick={() => void copy()}>Kopieren</Button>
    </ActionRow>
  );
}

/** Felder, die sich zwischen Rechnern übertragen lassen. Pfade (Java),
 *  Einrichtungsstand und Hinweis-Zeitpunkte gehören zum einzelnen Rechner. */
/* Grenzen für Zahlen beim Einfügen -- ein „max_ram: -1“ aus einer
   bearbeiteten Datei darf nicht durchrutschen. */
const RANGE: Partial<Record<keyof Config, [number, number]>> = {
  min_ram: [256, 262144], max_ram: [512, 262144], concurrent_downloads: [1, 64],
  snapshot_keep: [1, 30], world_backup_keep: [1, 20],
};

/** Passt der eingefügte Wert zum bisherigen? Nur einfache Werte; bei leerem
    bisherigem Wert (null/fehlt) zählt jeder einfache Wert. */
function fits(v: unknown, have: unknown, range?: [number, number]) {
  const simple = (x: unknown) => typeof x === "string" || typeof x === "number" || typeof x === "boolean";
  if (v === null) return have === null || have === undefined;
  if (!simple(v)) return false;
  if (have !== null && have !== undefined && typeof v !== typeof have) return false;
  if (typeof v === "number") {
    if (!Number.isFinite(v)) return false;
    if (range && (v < range[0] || v > range[1])) return false;
  }
  return true;
}

const TRANSFER_KEYS: (keyof Config)[] = [
  "theme", "accent_color", "background_shade", "min_ram", "max_ram", "use_zgc", "concurrent_downloads",
  "verify_sha1", "close_on_launch", "auto_update", "discord_rpc", "desktop_notifications", "performance_mode",
  "high_process_priority", "ai_reasoning", "ai_tools", "auto_snapshot", "snapshot_keep", "mod_update_check",
  "curseforge_enabled", "auto_world_backup", "world_backup_keep",
];

function TransferBlock({ config, patch }: Ctx) {
  const notify = useApp((s) => s.notify);
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");

  async function exportIt() {
    const out: Record<string, unknown> = { buildmc_settings: 1 };
    for (const k of TRANSFER_KEYS) if (config[k] !== undefined) out[k] = config[k];
    try {
      await navigator.clipboard.writeText(JSON.stringify(out, null, 2));
      notify({ kind: "ok", title: "Einstellungen kopiert", detail: "Auf dem anderen Rechner hier einfügen." });
    } catch (e) {
      notify({ kind: "risk", title: "Kopieren fehlgeschlagen", detail: String(e) });
    }
  }

  async function importIt() {
    try {
      const raw = JSON.parse(text) as Record<string, unknown>;
      if (raw.buildmc_settings !== 1) throw new Error("Das sind keine BuildMC-Einstellungen.");
      const next: Record<string, unknown> = {};
      for (const k of TRANSFER_KEYS) {
        if (k in raw && fits(raw[k], config[k], RANGE[k])) next[k] = raw[k];
      }
      const n = Object.keys(next).length;
      if (!n) throw new Error("Nichts Übernehmbares gefunden.");
      await patch(next as Partial<Config>);
      setText("");
      setOpen(false);
      notify({ kind: "ok", title: `${n} Einstellungen übernommen` });
    } catch (e) {
      notify({ kind: "risk", title: "Einfügen fehlgeschlagen", detail: e instanceof Error ? e.message : String(e) });
    }
  }

  return (
    <div className="cfg__stack">
      <ActionRow label="Einstellungen übertragen"
                 hint="Darstellung, Speicher, Downloads und Sicherungen als Text – ohne Konten, Schlüssel und Java-Pfad.">
        <div className="cfg__confirm">
          <Button size="sm" tone="outline" icon="clone" onClick={() => void exportIt()}>Kopieren</Button>
          <Button size="sm" tone="ghost" onClick={() => setOpen(!open)}>Einfügen</Button>
        </div>
      </ActionRow>
      {open && (
        <div className="cfg__stack">
          <textarea className="input cfg__paste" rows={5} value={text} placeholder="Kopierte Einstellungen hier einfügen"
                    aria-label="Einstellungen einfügen" onChange={(e) => setText(e.target.value)} />
          <div className="acc__add">
            <Button size="sm" tone="primary" icon="check" disabled={!text.trim()} onClick={() => void importIt()}>Übernehmen</Button>
          </div>
        </div>
      )}
    </div>
  );
}
