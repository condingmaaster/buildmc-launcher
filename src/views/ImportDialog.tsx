import { useEffect, useState } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon } from "../components/Icon";
import { Badge, Button } from "../components/ui";
import { LOADER_LABEL } from "../lib/format";
import type { ForeignInstance, ForeignLauncher, VersionEntry } from "../lib/types";
import "./create.css";
import "./import.css";

/* Importieren: eine Modpack-Datei oder eine Instanz aus einem anderen
   Launcher. Gefunden wird, was auf dem Rechner liegt; alles andere -- etwa
   Dawn, dessen Ablage nirgends beschrieben ist -- über „Ordner wählen“.
   Dann verraten die Mods Version und Loader, und der Nutzer bestätigt. */

const LOADERS = ["fabric", "quilt", "neoforge", "forge", "vanilla"];

export function ImportDialog({ onClose, onPackFile }: { onClose: () => void; onPackFile: () => void }) {
  const notify = useApp((s) => s.notify);
  const reload = useApp((s) => s.reloadInstances);
  const go = useApp((s) => s.go);

  const [found, setFound] = useState<ForeignLauncher[] | null>(null);
  const [picked, setPicked] = useState<ForeignInstance[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [versions, setVersions] = useState<VersionEntry[]>([]);

  useEffect(() => {
    api.instances.detectForeign().then(setFound).catch(() => setFound([]));
    api.manifest.versions().then(setVersions).catch(() => setVersions([]));
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape" && !busy) onClose(); };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose, busy]);

  async function pickFolder() {
    try {
      const path = await api.instances.pickForeignFolder();
      if (!path) return;
      const inst = await api.instances.inspectForeign(path);
      if (!inst.launcher) inst.launcher = "Eigener Ordner";
      setPicked((p) => [inst, ...p.filter((x) => x.path !== inst.path)]);
      // Ohne bekanntes Format gleich zum Prüfen öffnen.
      if (inst.guessed || !inst.mc_version) setEditing(inst.path);
    } catch (e) {
      notify({ kind: "risk", title: "Ordner nicht lesbar", detail: String(e) });
    }
  }

  async function take(inst: ForeignInstance, hints?: { mc: string; loader: string }) {
    if (busy) return;
    setBusy(inst.path);
    notify({ kind: "info", title: `${inst.name} wird übernommen…`, detail: "Dateien werden kopiert, der Loader wird eingerichtet." });
    try {
      const r = await api.instances.importForeign(inst.path, hints && {
        mc_version: hints.mc,
        loader: hints.loader,
      });
      await reload();
      if (r.warning) notify({ kind: "warn", title: `${r.instance.name} übernommen`, detail: r.warning });
      else notify({ kind: "ok", title: `${r.instance.name} übernommen`, detail: `aus ${inst.launcher}` });
      onClose();
      go({ name: "instance", id: r.instance.id });
    } catch (e) {
      notify({ kind: "risk", title: "Übernehmen fehlgeschlagen", detail: String(e) });
    } finally {
      setBusy(null);
    }
  }

  const groups: ForeignLauncher[] = [
    ...(picked.length ? [{ launcher: "Gewählter Ordner", path: "", count: picked.length, instances: picked }] : []),
    ...(found ?? []),
  ];

  return (
    <div className="sheet__scrim" onClick={() => !busy && onClose()}>
      <div className="create imp" role="dialog" aria-label="Importieren" onClick={(e) => e.stopPropagation()}>
        <header className="create__head">
          <h2>Importieren</h2>
          <Button icon="close" onClick={onClose} disabled={!!busy} aria-label="Schließen" />
        </header>

        <div className="imp__body">
          <div className="imp__ways">
            <button className="imp__way" onClick={() => { onClose(); onPackFile(); }} disabled={!!busy}>
              <Icon name="download" size={18} />
              <span><strong>Modpack-Datei</strong><small>.mrpack von Modrinth oder .zip von CurseForge</small></span>
            </button>
            <button className="imp__way" onClick={pickFolder} disabled={!!busy}>
              <Icon name="folder" size={18} />
              <span><strong>Ordner wählen</strong><small>Instanz aus Dawn, Feather oder jedem anderen Launcher</small></span>
            </button>
          </div>

          <h3 className="imp__title">Aus anderen Launchern</h3>
          {found === null && <p className="imp__note">Suche nach Launchern auf diesem PC…</p>}
          {found !== null && groups.length === 0 && (
            <p className="imp__note">
              Kein anderer Launcher gefunden. Gesucht wurde nach Prism, PolyMC, MultiMC, Modrinth App,
              CurseForge, ATLauncher, GDLauncher, Technic, Dawn, Feather und dem offiziellen Launcher.
              Liegt eine Instanz woanders, hilft „Ordner wählen“.
            </p>
          )}

          {groups.map((g) => (
            <section key={g.launcher + g.path} className="imp__group">
              <div className="imp__ghead">
                <strong>{g.launcher}</strong>
                <span className="imp__path u-truncate" title={g.path}>{g.path}</span>
                <Badge>{g.count}</Badge>
              </div>
              <ul className="imp__list">
                {g.instances.map((i) => (
                  <Row key={i.path} inst={i} versions={versions}
                       busy={busy === i.path} locked={!!busy && busy !== i.path}
                       editing={editing === i.path}
                       onEdit={(on) => setEditing(on ? i.path : null)}
                       onTake={(h) => void take(i, h)} />
                ))}
              </ul>
            </section>
          ))}
        </div>

        <footer className="imp__foot">
          Kopiert, nicht verschoben: der andere Launcher bleibt unverändert. Konten und Launcher-Dateien werden nie mitgenommen.
        </footer>
      </div>
    </div>
  );
}

function Row({ inst, versions, busy, locked, editing, onEdit, onTake }: {
  inst: ForeignInstance; versions: VersionEntry[]; busy: boolean; locked: boolean;
  editing: boolean; onEdit: (on: boolean) => void;
  onTake: (hints?: { mc: string; loader: string }) => void;
}) {
  const [mc, setMc] = useState(inst.mc_version);
  const [loader, setLoader] = useState(inst.loader);
  const unsure = inst.guessed || !inst.mc_version;
  const releases = versions.filter((v) => v.channel === "release").map((v) => v.id);
  const options = mc && !releases.includes(mc) ? [mc, ...releases] : releases;

  return (
    <li className={`imp__row${editing ? " is-open" : ""}`}>
      <div className="imp__main">
        <div className="imp__info">
          <span className="imp__name u-truncate">{inst.name}</span>
          <span className="imp__meta">
            {inst.mc_version || "Version unbekannt"} · {LOADER_LABEL[inst.loader] ?? inst.loader}
            {inst.loader_version ? ` ${inst.loader_version}` : ""} · {inst.mod_count} Mods
          </span>
        </div>
        {unsure && <Badge tone="warn" title="Version und Loader wurden aus den Mods geschlossen">geschätzt</Badge>}
        {!editing && (
          <>
            <Button size="sm" onClick={() => onEdit(true)} disabled={locked || busy} title="Version oder Loader ändern">Anpassen</Button>
            <Button size="sm" tone="primary" disabled={locked || busy}
                    onClick={() => (unsure ? onEdit(true) : onTake())}>
              {busy ? "Übernimmt…" : "Übernehmen"}
            </Button>
          </>
        )}
      </div>
      {editing && (
        <div className="imp__edit">
          <label>
            <span>Minecraft</span>
            {releases.length ? (
              <select value={mc} onChange={(e) => setMc(e.target.value)} disabled={busy}>
                {!mc && <option value="">wählen…</option>}
                {options.map((v) => <option key={v} value={v}>{v}</option>)}
              </select>
            ) : (
              /* Ohne Versionsliste (offline) von Hand eintragen. */
              <input value={mc} onChange={(e) => setMc(e.target.value.trim())} placeholder="z. B. 1.21.4" disabled={busy} />
            )}
          </label>
          <label>
            <span>Loader</span>
            <select value={loader} onChange={(e) => setLoader(e.target.value)} disabled={busy}>
              {LOADERS.map((l) => <option key={l} value={l}>{LOADER_LABEL[l] ?? l}</option>)}
            </select>
          </label>
          <div className="imp__editbtns">
            <Button size="sm" onClick={() => onEdit(false)} disabled={busy}>Abbrechen</Button>
            <Button size="sm" tone="primary" disabled={!mc || locked || busy} onClick={() => onTake({ mc, loader })}>
              {busy ? "Übernimmt…" : "Übernehmen"}
            </Button>
          </div>
        </div>
      )}
    </li>
  );
}
