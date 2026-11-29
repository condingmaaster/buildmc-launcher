/* =========================================================================
   Sicherheitscenter.

   Pflichtpruefung vor jedem Start (Backend: launch::start ruft
   security::verify_instance auf) -- diese Ansicht ist die Verwaltung
   dazu: Lagebild, alle Instanzen pruefen, jede Datei mit Herkunft und
   Inhaltsanalyse, Fehlalarme freigeben, Verdaechtiges in Quarantaene.

   Vier Schichten: Herkunft (Modrinth) und Inhaltsanalyse laufen immer,
   ohne Schluessel. VirusTotal (eigener Schluessel) und ein lokaler
   Scanner (Windows: Microsoft Defender, sonst ClamAV) kommen dazu, wenn
   vorhanden. Bewusst keine Behauptung von Echtzeitschutz.
   ========================================================================= */

import { useCallback, useEffect, useMemo, useState } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon, type IconName } from "../components/Icon";
import { Badge, Button, Empty, Segmented, Switch } from "../components/ui";
import { ago, num } from "../lib/format";
import type { FileVerdict, InstanceReport, QuarantineEntry, SecurityMode, SecurityStatus } from "../lib/api";
import "./security.css";

type Filter = "all" | "risk" | "warn" | "unknown";

const LEVEL_ICON: Record<FileVerdict["level"], IconName> = { ok: "check", info: "spark", warn: "warn", risk: "warn" };

const INSTALL_CLAMAV = "sudo apt install clamav clamav-daemon";

export function Security() {
  const notify = useApp((s) => s.notify);
  const instances = useApp((s) => s.instances);
  const running = useApp((s) => s.running);

  const [status, setStatus] = useState<SecurityStatus | null>(null);
  const [reports, setReports] = useState<Record<string, InstanceReport>>({});
  const [open, setOpen] = useState<string | null>(null);
  const [scanning, setScanning] = useState<string | null>(null);
  const [quarantine, setQuarantine] = useState<QuarantineEntry[]>([]);
  const [filter, setFilter] = useState<Filter>("all");

  const [statusError, setStatusError] = useState<string | null>(null);
  const loadStatus = useCallback(() => void api.security.status()
    .then((st) => { setStatus(st); setStatusError(null); })
    .catch((e) => setStatusError(String(e))), []);
  const loadQuarantine = useCallback(() => void api.security.quarantine.list().then(setQuarantine).catch(() => setQuarantine([])), []);
  useEffect(() => { loadStatus(); loadQuarantine(); }, [loadStatus, loadQuarantine]);

  async function scan(id: string) {
    setScanning(id);
    try {
      const r = await api.security.report(id);
      setReports((p) => ({ ...p, [id]: r }));
      setOpen(id);
      const risk = r.files.filter((f) => f.flagged && !f.allowed).length;
      notify(risk
        ? { kind: "warn", title: `${r.name}: ${risk} auffällige Datei${risk === 1 ? "" : "en"}` }
        : { kind: "ok", title: `${r.name}: nichts Auffälliges`, detail: `${r.files.length} Dateien geprüft` });
    } catch (e) {
      notify({ kind: "risk", title: "Prüfung fehlgeschlagen", detail: String(e) });
    } finally {
      setScanning(null);
      loadStatus();
    }
  }

  async function scanAll() {
    setScanning("*");
    try {
      const all = await api.security.reportAll();
      setReports(Object.fromEntries(all.map((r) => [r.instance_id, r])));
      const risk = all.reduce((n, r) => n + r.files.filter((f) => f.flagged && !f.allowed).length, 0);
      const files = all.reduce((n, r) => n + r.files.length, 0);
      notify(risk
        ? { kind: "warn", title: `${risk} auffällige Datei${risk === 1 ? "" : "en"} gefunden`, detail: `${num(files)} Dateien in ${all.length} Instanzen` }
        : { kind: "ok", title: "Alles unauffällig", detail: `${num(files)} Dateien in ${all.length} Instanzen geprüft` });
      const first = all.find((r) => r.files.some((f) => f.flagged && !f.allowed));
      if (first) { setOpen(first.instance_id); setFilter("risk"); }
    } catch (e) {
      notify({ kind: "risk", title: "Prüfung fehlgeschlagen", detail: String(e) });
    } finally {
      setScanning(null);
      loadStatus();
    }
  }

  function patchFile(sha1: string, patch: Partial<FileVerdict>) {
    setReports((p) => Object.fromEntries(Object.entries(p).map(([k, r]) =>
      [k, { ...r, files: r.files.map((f) => f.sha1 === sha1 ? { ...f, ...patch } : f) }])));
  }

  async function allow(f: FileVerdict, allowed: boolean) {
    try {
      await api.security.allowHash(f.sha1, allowed);
      patchFile(f.sha1, { allowed });
      notify({ kind: "info", title: allowed ? `${f.filename} freigegeben` : "Freigabe zurückgenommen" });
      loadStatus();
    } catch (e) {
      notify({ kind: "risk", title: "Ändern fehlgeschlagen", detail: String(e) });
    }
  }

  async function toQuarantine(instanceId: string, f: FileVerdict) {
    if (running.some((r) => r.instance_id === instanceId)) {
      notify({ kind: "warn", title: "Spiel läuft noch", detail: "Erst beenden, dann in die Quarantäne verschieben." });
      return;
    }
    const reason = f.findings[0]?.title ?? f.reason;
    try {
      await api.security.quarantine.add(instanceId, f.filename, reason);
      setReports((p) => {
        const r = p[instanceId];
        return r ? { ...p, [instanceId]: { ...r, files: r.files.filter((x) => x.filename !== f.filename) } } : p;
      });
      notify({ kind: "ok", title: `${f.filename} in Quarantäne`, detail: "Das Spiel lädt sie nicht mehr. Zurücklegen geht jederzeit." });
      loadQuarantine();
      loadStatus();
    } catch (e) {
      notify({ kind: "risk", title: "Verschieben fehlgeschlagen", detail: String(e) });
    }
  }

  async function restore(q: QuarantineEntry) {
    try {
      await api.security.quarantine.restore(q.id);
      notify({ kind: "ok", title: `${q.filename} zurückgelegt` });
      setReports((p) => { const n = { ...p }; delete n[q.instance_id]; return n; });
      loadQuarantine(); loadStatus();
    } catch (e) {
      notify({ kind: "risk", title: "Zurücklegen fehlgeschlagen", detail: String(e) });
    }
  }

  async function destroy(q: QuarantineEntry) {
    if (!window.confirm(`„${q.filename}“ endgültig löschen? Das lässt sich nicht rückgängig machen.`)) return;
    try {
      await api.security.quarantine.remove(q.id);
      notify({ kind: "info", title: `${q.filename} gelöscht` });
      loadQuarantine(); loadStatus();
    } catch (e) {
      notify({ kind: "risk", title: "Löschen fehlgeschlagen", detail: String(e) });
    }
  }

  async function upload(instanceId: string, f: FileVerdict) {
    if (!window.confirm(`„${f.filename}“ zu VirusTotal hochladen? Die Datei ist danach dort öffentlich einsehbar.`)) return;
    try {
      await api.security.uploadUnknown(instanceId, f.filename);
      notify({ kind: "ok", title: "Zur Analyse hochgeladen", detail: "Das Ergebnis erscheint bei der nächsten Prüfung." });
    } catch (e) {
      notify({ kind: "risk", title: "Hochladen fehlgeschlagen", detail: String(e) });
    }
  }

  // Lagebild aus den letzten Prüfungen (Backend) und frischen Berichten.
  const summary = useMemo(() => {
    const byInst = new Map((status?.scans ?? []).map((s) => [s.instance_id, s]));
    for (const r of Object.values(reports)) {
      byInst.set(r.instance_id, {
        instance_id: r.instance_id, checked_at: r.checked_at, files: r.files.length,
        risk: r.files.filter((f) => f.flagged && !f.allowed).length,
        warn: r.files.filter((f) => f.level === "warn").length,
        verified: r.files.filter((f) => f.origin).length,
      });
    }
    const known = instances.map((i) => byInst.get(i.id)).filter((x): x is NonNullable<typeof x> => !!x);
    const files = known.reduce((n, s) => n + s.files, 0);
    return {
      byInst, checked: known.length, files,
      risk: known.reduce((n, s) => n + s.risk, 0),
      warn: known.reduce((n, s) => n + s.warn, 0),
      verified: files ? Math.round(known.reduce((n, s) => n + s.verified, 0) / files * 100) : 0,
    };
  }, [status, reports, instances]);

  if (!status) {
    return statusError ? (
      <div className="sec u-scroll">
        <Empty icon="shield" title="Sicherheitsstatus nicht lesbar" detail={statusError}
               action={<Button size="sm" icon="refresh" onClick={loadStatus}>Erneut versuchen</Button>} />
      </div>
    ) : null;
  }
  const failed = (e: unknown) => notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });

  const windows = status.platform === "windows";
  const localOk = windows ? status.defender_available : status.clamav_available;
  const state = summary.risk > 0 ? "risk" : summary.checked === 0 ? "none" : summary.checked < instances.length ? "part" : "ok";

  return (
    <>
      <header className="topbar">
        <div className="topbar__lead">
          <h1 className="topbar__title">Sicherheit</h1>
          <Badge tone={status.mode === "block" ? "risk" : "accent"}>
            {status.mode === "block" ? "Blockieren" : "Warnen"}
          </Badge>
        </div>
        <div className="topbar__spacer" />
        <Button tone="primary" icon="shield" busy={scanning === "*"} disabled={!!scanning || !instances.length}
                onClick={() => void scanAll()}>
          Alle Instanzen prüfen
        </Button>
      </header>

      <div className="sec u-scroll">
        <section className={`sec__hero is-${state}`}>
          <div className="sec__shield"><Icon name={state === "risk" ? "warn" : "shield"} size={34} /></div>
          <div className="sec__hero-text">
            <h2>
              {state === "risk" && `${summary.risk} auffällige Datei${summary.risk === 1 ? "" : "en"}`}
              {state === "ok" && "Alles unauffällig"}
              {state === "part" && "Teilweise geprüft"}
              {state === "none" && "Noch nicht geprüft"}
            </h2>
            <p>
              {state === "risk" && "Sieh dir die markierten Dateien an: freigeben, wenn du sie kennst, sonst in die Quarantäne."}
              {state === "ok" && `Alle ${instances.length} Instanzen geprüft. ${summary.verified} % der Dateien stammen nachweislich von Modrinth.`}
              {state === "part" && `${summary.checked} von ${instances.length} Instanzen geprüft. Prüf die übrigen mit einem Klick.`}
              {state === "none" && "Ein Klick prüft alle Mods aller Instanzen — Herkunft und Inhalt, ohne Schlüssel und ohne Upload."}
            </p>
          </div>
          <dl className="sec__stats">
            <div><dt>Dateien</dt><dd>{num(summary.files)}</dd></div>
            <div><dt>Bestätigt</dt><dd>{summary.files ? `${summary.verified} %` : "—"}</dd></div>
            <div><dt>Hinweise</dt><dd>{num(summary.warn)}</dd></div>
            <div><dt>Quarantäne</dt><dd>{num(status.quarantined)}</dd></div>
          </dl>
        </section>

        <section className="sec__layers">
          <Layer icon="compass" title="Herkunft" on
                 text="Ist genau diese Datei bei Modrinth veröffentlicht? Eine Abfrage per Hash, ohne Schlüssel." />
          <Layer icon="puzzle" title="Inhaltsanalyse" on
                 text="Eigene Prüfung jeder Klasse auf bekannte Schädlinge (z. B. Fractureiser), Konto-Diebe und Code-Nachlader. Offline." />
          <VirusTotalLayer status={status} onChange={setStatus} />
          <Layer icon="chip" title={windows ? "Microsoft Defender" : "ClamAV"} on={localOk}
                 text={windows
                   ? (localOk
                     ? "Der eingebaute Windows-Scanner prüft jede neue Datei zusätzlich — ohne selbst etwas zu löschen."
                     : "Nicht verfügbar — vermutlich ist ein anderer Virenscanner aktiv. Der prüft Downloads ohnehin selbst.")
                   : (localOk
                     ? "Lokaler Scanner, läuft ohne Internet."
                     : "Optional, nicht installiert. Herkunft und Inhaltsanalyse laufen trotzdem.")}>
            {!windows && !localOk && <CopyCommand cmd={INSTALL_CLAMAV} onCheck={loadStatus} />}
          </Layer>
        </section>

        <section className="sec__card">
          <div className="sec__card-head">
            <h2 className="sec__h">Instanzen</h2>
            {open && reports[open] && (
              <Segmented value={filter} onChange={setFilter} label="Filter"
                         options={[
                           { value: "all", label: "Alle" },
                           { value: "risk", label: "Funde" },
                           { value: "warn", label: "Hinweise" },
                           { value: "unknown", label: "Unbekannt" },
                         ]} />
            )}
          </div>
          {!instances.length && <Empty icon="library" title="Keine Instanzen" detail="Leg in der Bibliothek eine Instanz an." />}
          <ul className="sec__insts">
            {instances.map((i) => {
              const s = summary.byInst.get(i.id);
              const r = reports[i.id];
              const isOpen = open === i.id && !!r;
              return (
                <li key={i.id} className={`sec__inst${isOpen ? " is-open" : ""}`}>
                  <div className="sec__inst-row">
                    <button className="sec__inst-main" onClick={() => r ? setOpen(isOpen ? null : i.id) : void scan(i.id)}
                            aria-expanded={isOpen} disabled={!r && !!scanning}>
                      <span className={`sec__dot is-${!s ? "none" : s.risk ? "risk" : s.warn ? "warn" : "ok"}`} />
                      <span className="sec__inst-name u-truncate">{i.name}</span>
                      <span className="sec__inst-meta u-truncate">
                        {!s ? "noch nicht geprüft"
                          : `${num(s.files)} Dateien · ${s.files ? Math.round(s.verified / s.files * 100) : 0} % bestätigt · ${ago(s.checked_at)}`}
                      </span>
                      {s && s.risk > 0 && <Badge tone="risk">{s.risk} Fund{s.risk === 1 ? "" : "e"}</Badge>}
                      {s && !s.risk && s.warn > 0 && <Badge tone="warn">{s.warn} Hinweis{s.warn === 1 ? "" : "e"}</Badge>}
                      {r && <Icon name="chevron" size={14} className={`sec__chev${isOpen ? " is-open" : ""}`} />}
                    </button>
                    <Button size="sm" icon="refresh" busy={scanning === i.id} disabled={!!scanning}
                            onClick={() => void scan(i.id)}>
                      Prüfen
                    </Button>
                  </div>
                  {isOpen && (
                    <FileList files={r.files} filter={filter} vt={status.virustotal_configured}
                              onAllow={allow} onQuarantine={(f) => void toQuarantine(i.id, f)}
                              onUpload={(f) => void upload(i.id, f)} />
                  )}
                </li>
              );
            })}
          </ul>
        </section>

        {quarantine.length > 0 && (
          <section className="sec__card">
            <h2 className="sec__h">Quarantäne</h2>
            <p className="sec__note">Diese Dateien lädt kein Spiel mehr. Zurücklegen stellt sie unverändert wieder her.</p>
            <ul className="sec__qlist">
              {quarantine.map((q) => (
                <li key={q.id}>
                  <Icon name="shield" size={15} />
                  <div className="mod__id">
                    <span className="mod__name u-truncate">{q.filename}</span>
                    <span className="mod__file u-truncate">{q.instance_name} · {q.reason} · {ago(q.moved_at)}</span>
                  </div>
                  <Button size="sm" onClick={() => void restore(q)}>Zurücklegen</Button>
                  <Button size="sm" tone="danger" icon="trash" onClick={() => void destroy(q)}>Löschen</Button>
                </li>
              ))}
            </ul>
          </section>
        )}

        <section className="sec__card">
          <h2 className="sec__h">Verhalten</h2>
          <div className="setrow">
            <div className="setrow__text">
              <span className="setrow__label">Pflichtprüfung vor jedem Start</span>
              <span className="field__hint">
                Prüft jede .jar im Mods-Ordner, nicht nur frische Downloads. Bekannte Dateien kosten keine Zeit.
              </span>
            </div>
            <Switch checked={status.auto_scan}
                    onChange={(v) => void api.security.setAutoScan(v).then(loadStatus).catch(failed)}
                    label="Pflichtprüfung vor jedem Start" />
          </div>
          <div className="setrow">
            <div className="setrow__text">
              <span className="setrow__label">Bei einem Fund</span>
              <span className="field__hint">
                Warnen lässt das Spiel trotzdem starten. Blockieren verweigert den Start, bis du freigibst.
              </span>
            </div>
            <Segmented value={status.mode} label="Bei einem Fund"
                       onChange={(m: SecurityMode) => void api.security.setMode(m).then(loadStatus).catch(failed)}
                       options={[{ value: "warn", label: "Warnen" }, { value: "block", label: "Blockieren" }]} />
          </div>
          <div className="setrow">
            <div className="setrow__text">
              <span className="setrow__label">Alles neu prüfen</span>
              <span className="field__hint">
                {num(status.known_files)} Dateien sind bekannt, {num(status.allowed)} freigegeben. Freigaben bleiben erhalten.
              </span>
            </div>
            <Button size="sm" icon="refresh" onClick={() => void api.security.resetCache().then(() => {
              setReports({});
              loadStatus();
              notify({ kind: "info", title: "Zwischenspeicher geleert", detail: "Die nächste Prüfung sieht sich alles neu an." });
            }).catch(failed)}>Zurücksetzen</Button>
          </div>
        </section>

        <p className="sec__fine">
          {windows
            ? "Windows prüft Downloads zusätzlich selbst (Defender, SmartScreen). BuildMC ergänzt das um Minecraft-spezifische Prüfungen, die ein allgemeiner Virenscanner nicht kennt."
            : "Kein Ersatz für einen Virenscanner: BuildMC prüft gezielt, was Minecraft-Schadsoftware bisher ausgemacht hat."}
          {" "}Nichts wird ohne deine ausdrückliche Bitte hochgeladen.
        </p>
      </div>
    </>
  );
}

function Layer({ icon, title, text, on, children }: {
  icon: IconName; title: string; text: string; on: boolean; children?: React.ReactNode;
}) {
  return (
    <div className={`sec__layer${on ? " is-on" : ""}`}>
      <div className="sec__layer-head">
        <Icon name={icon} size={17} />
        <strong>{title}</strong>
        <span className="sec__layer-state">{on ? "aktiv" : "aus"}</span>
      </div>
      <p>{text}</p>
      {children}
    </div>
  );
}

function VirusTotalLayer({ status, onChange }: { status: SecurityStatus; onChange: (s: SecurityStatus) => void }) {
  const notify = useApp((s) => s.notify);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [edit, setEdit] = useState(false);

  async function save(key: string | null) {
    setBusy(true);
    try {
      const next = await api.security.setKey(key);
      onChange(next);
      setDraft(""); setEdit(false);
      notify(next.virustotal_configured
        ? { kind: "ok", title: "VirusTotal-Schlüssel hinterlegt" }
        : { kind: "info", title: "Schlüssel entfernt" });
    } catch (e) {
      notify({ kind: "risk", title: "Schlüssel abgelehnt", detail: String(e) });
    } finally { setBusy(false); }
  }

  return (
    <Layer icon="search" title="VirusTotal" on={status.virustotal_configured}
           text={status.virustotal_configured
             ? `Zweitmeinung von rund 70 Engines für Dateien ohne bestätigte Herkunft. Schlüssel ${status.virustotal_key_hint ?? ""}`
             : "Optional: Zweitmeinung von rund 70 Engines. Braucht einen kostenlosen, persönlichen Schlüssel von virustotal.com."}>
      {(edit || !status.virustotal_configured) ? (
        <div className="sec__key-row">
          <input className="input" type="password" autoComplete="off" placeholder="Schlüssel einfügen"
                 value={draft} onChange={(e) => setDraft(e.target.value)} aria-label="VirusTotal-Schlüssel" />
          <Button size="sm" tone="primary" busy={busy} disabled={!draft.trim()} onClick={() => void save(draft.trim())}>
            Speichern
          </Button>
        </div>
      ) : (
        <div className="sec__key-row">
          <Button size="sm" onClick={() => setEdit(true)}>Ändern</Button>
          <Button size="sm" tone="danger" icon="trash" busy={busy} onClick={() => void save(null)}>Entfernen</Button>
        </div>
      )}
    </Layer>
  );
}

function CopyCommand({ cmd, onCheck }: { cmd: string; onCheck: () => void }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="sec__install">
      <button className="sec__cmd" title="Befehl kopieren" onClick={() => {
        void navigator.clipboard.writeText(cmd);
        setCopied(true);
        setTimeout(() => setCopied(false), 2000);
      }}>
        <code>{cmd}</code>
        <Icon name={copied ? "check" : "clone"} size={14} />
      </button>
      <Button size="sm" tone="ghost" onClick={onCheck}>Erneut prüfen</Button>
    </div>
  );
}

function FileList({ files, filter, vt, onAllow, onQuarantine, onUpload }: {
  files: FileVerdict[]; filter: Filter; vt: boolean;
  onAllow: (f: FileVerdict, allowed: boolean) => void;
  onQuarantine: (f: FileVerdict) => void;
  onUpload: (f: FileVerdict) => void;
}) {
  const [expanded, setExpanded] = useState<string | null>(null);
  const rank = (f: FileVerdict) => (f.flagged && !f.allowed ? 0 : f.level === "warn" ? 1 : !f.origin ? 2 : f.level === "info" ? 3 : 4);
  const shown = files
    .filter((f) => filter === "all"
      || (filter === "risk" && f.flagged)
      || (filter === "warn" && (f.level === "warn" || f.level === "info"))
      || (filter === "unknown" && !f.origin))
    .sort((a, b) => rank(a) - rank(b) || a.filename.localeCompare(b.filename));

  if (!files.length) return <p className="sec__empty">Keine Mods in dieser Instanz.</p>;
  if (!shown.length) return <p className="sec__empty">Nichts in diesem Filter.</p>;

  return (
    <ul className="sec__files">
      {shown.map((f) => {
        const key = f.sha1 + f.filename;
        const isOpen = expanded === key;
        const lvl = f.allowed ? "info" : f.flagged ? "risk" : f.level;
        const disabled = f.filename.endsWith(".disabled");
        return (
          <li key={key} className={`sec__file is-${lvl}${f.allowed ? " is-allowed" : ""}`}>
            <button className="sec__file-row" onClick={() => setExpanded(isOpen ? null : key)} aria-expanded={isOpen}>
              <Icon name={LEVEL_ICON[lvl]} size={15} className="sec__file-icon" />
              <span className="sec__file-name u-truncate">{f.filename.replace(/\.disabled$/, "")}</span>
              {disabled && <Badge>aus</Badge>}
              {f.origin
                ? <Badge tone="ok" title="Diese exakte Datei ist bei Modrinth veröffentlicht">Modrinth · {f.origin.title}</Badge>
                : f.origin_checked ? <Badge title="Nicht bei Modrinth veröffentlicht – etwa von CurseForge oder von Hand">Herkunft unbekannt</Badge> : null}
              {f.allowed && <Badge>freigegeben</Badge>}
              {f.findings.length > 0 && <span className="sec__file-count">{f.findings.length}</span>}
            </button>
            {isOpen && (
              <div className="sec__file-detail">
                {f.findings.length === 0
                  ? <p className="sec__ok"><Icon name="check" size={14} />Die Inhaltsanalyse fand nichts.</p>
                  : (
                    <ul className="sec__findings">
                      {f.findings.map((x, k) => (
                        <li key={k} className={`is-${x.level}`}>
                          <strong>{x.title}</strong>
                          <span>{x.detail}</span>
                          {x.at && <code>{x.at}</code>}
                        </li>
                      ))}
                    </ul>
                  )}
                <p className="sec__ext">{f.reason || "Kein externes Urteil"} · SHA-1 <code>{f.sha1.slice(0, 12)}…</code></p>
                <div className="sec__file-actions">
                  {f.flagged && !f.allowed && <Button size="sm" onClick={() => onAllow(f, true)}>Kenne ich, freigeben</Button>}
                  {f.allowed && <Button size="sm" tone="ghost" onClick={() => onAllow(f, false)}>Freigabe zurücknehmen</Button>}
                  {(f.level !== "ok" || !f.origin) && (
                    <Button size="sm" icon="shield" onClick={() => onQuarantine(f)}>In Quarantäne</Button>
                  )}
                  {vt && !f.origin && (
                    <Button size="sm" tone="ghost" onClick={() => onUpload(f)}>Bei VirusTotal analysieren</Button>
                  )}
                </div>
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}
