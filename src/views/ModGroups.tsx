import { useState } from "react";
import { Icon } from "../components/Icon";
import type { InstalledMod } from "../lib/types";

/** Schluessel einer Mod fuer ihre Gruppe -- wie im Backend (mods/tags.rs):
 *  Projektkennung, sonst der Dateiname ohne ".disabled". */
export function groupKey(m: InstalledMod): string {
  return m.project_id || m.filename.replace(/\.disabled$/, "");
}

export const UNGROUPED = "\u0000ohne";

/** Leiste zum Filtern nach Gruppe, mit "ganze Gruppe ein/aus". */
export function GroupBar({ mods, groups, active, setActive, onToggleGroup, busy }: {
  mods: InstalledMod[]; groups: Record<string, string>; active: string | null;
  setActive: (g: string | null) => void; onToggleGroup: (g: string, on: boolean) => void; busy: boolean;
}) {
  const counts = new Map<string, { all: number; on: number }>();
  for (const m of mods) {
    const g = groups[groupKey(m)] ?? UNGROUPED;
    const c = counts.get(g) ?? { all: 0, on: 0 };
    c.all += 1; if (m.enabled) c.on += 1;
    counts.set(g, c);
  }
  const names = [...counts.keys()].filter((g) => g !== UNGROUPED).sort((a, b) => a.localeCompare(b));
  if (!names.length) return null;

  const cur = active ? counts.get(active) : undefined;
  return (
    <div className="mgroups">
      <button className={`mgroups__chip${active === null ? " is-on" : ""}`} onClick={() => setActive(null)}>
        Alle <span>{mods.length}</span>
      </button>
      {names.map((g) => (
        <button key={g} className={`mgroups__chip${active === g ? " is-on" : ""}`} onClick={() => setActive(g)}>
          {g} <span>{counts.get(g)!.all}</span>
        </button>
      ))}
      {counts.has(UNGROUPED) && (
        <button className={`mgroups__chip${active === UNGROUPED ? " is-on" : ""}`} onClick={() => setActive(UNGROUPED)}>
          Ohne Gruppe <span>{counts.get(UNGROUPED)!.all}</span>
        </button>
      )}
      {active && active !== UNGROUPED && cur && (
        <button className="mgroups__toggle" disabled={busy} title={busy ? "Geht nicht, solange das Spiel läuft" : undefined}
                onClick={() => onToggleGroup(active, cur.on === 0)}>
          {cur.on === 0 ? `Ganze Gruppe einschalten` : `Ganze Gruppe ausschalten`}
        </button>
      )}
    </div>
  );
}

/** Gruppe einer einzelnen Mod: Abzeichen, per Klick aenderbar. */
export function GroupTag({ value, names, onSet }: {
  value: string | undefined; names: string[]; onSet: (g: string) => void;
}) {
  const [edit, setEdit] = useState(false);
  const [text, setText] = useState(value ?? "");
  const listId = "mod-group-names";

  if (edit) {
    const done = () => { setEdit(false); if (text.trim() !== (value ?? "")) onSet(text.trim()); };
    return (
      <>
        <input className="mgroup__input" autoFocus list={listId} value={text} maxLength={32}
               placeholder="Gruppe (leer = keine)" aria-label="Gruppe"
               onChange={(e) => setText(e.target.value)} onBlur={done}
               onKeyDown={(e) => { if (e.key === "Enter") done(); if (e.key === "Escape") setEdit(false); }} />
        <datalist id={listId}>{names.map((n) => <option key={n} value={n} />)}</datalist>
      </>
    );
  }
  return (
    <button className={`mgroup${value ? " is-set" : ""}`} title={value ? "Gruppe ändern" : "In eine Gruppe einordnen"}
            onClick={() => { setText(value ?? ""); setEdit(true); }}>
      {value ?? <><Icon name="plus" size={11} />Gruppe</>}
    </button>
  );
}
