import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useApp, type Edition } from "../lib/store";
import { Icon, type IconName } from "../components/Icon";
import { LOADER_LABEL } from "../lib/format";
import { JAVA_NAV } from "./Rail";
import "./palette.css";

/* Befehlsleiste (Strg+K): Reiter, Instanzen und Editionen per Tastatur.
   Was nicht passt, wird zur Suche in Entdecken. Alt+1…8 springt direkt in
   die Reiter der Java-Edition. */

type Item = { key: string; icon: IconName; label: string; hint: string; group: string; run: () => void; words: string };

const norm = (s: string) => s.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");

export function Palette() {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const instances = useApp((s) => s.instances);
  const running = useApp((s) => s.running);
  const edition = useApp((s) => s.edition);
  const go = useApp((s) => s.go);
  const setEdition = useApp((s) => s.setEdition);
  const start = useApp((s) => s.startInstance);
  const stop = useApp((s) => s.stopInstance);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((o) => !o);
        setQ("");
        setSel(0);
        return;
      }
      if (e.altKey && !e.ctrlKey && !e.metaKey && /^[1-8]$/.test(e.key) && edition === "java") {
        const nav = JAVA_NAV[Number(e.key) - 1];
        if (nav) { e.preventDefault(); go({ name: nav.name } as never); }
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [edition, go]);

  useEffect(() => { if (open) input.current?.focus(); }, [open]);

  const items = useMemo<Item[]>(() => {
    const out: Item[] = [];
    const toJava = () => { if (edition !== "java") setEdition("java"); };
    JAVA_NAV.forEach((n, i) => out.push({
      key: "nav-" + n.name, icon: n.icon, label: n.label, hint: `Alt+${i + 1}`, group: "Reiter",
      words: n.label, run: () => { toJava(); go({ name: n.name } as never); },
    }));
    const recent = [...instances].sort((a, b) => (b.last_played || "").localeCompare(a.last_played || ""));
    for (const i of recent) {
      const on = running.some((r) => r.instance_id === i.id);
      const meta = `${i.mc_version} · ${LOADER_LABEL[i.loader] ?? i.loader}`;
      out.push({
        key: "open-" + i.id, icon: "library", label: i.name, hint: meta, group: "Instanzen",
        words: `${i.name} ${meta} ${i.group ?? ""} öffnen`, run: () => { toJava(); go({ name: "instance", id: i.id }); },
      });
      out.push({
        key: "play-" + i.id, icon: on ? "stop" : "play", label: `${on ? "Beenden" : "Spielen"}: ${i.name}`, hint: meta,
        group: "Instanzen", words: `${on ? "beenden stoppen" : "spielen starten"} ${i.name}`,
        run: () => void (on ? stop(i.id) : start(i.id)).catch(() => {}),
      });
    }
    const editions: [Edition, string, IconName][] = [["java", "Java Edition", "grass"], ["bedrock", "Bedrock Edition", "bedrock"], ["rust", "Horizon", "rust"]];
    for (const [e, label, icon] of editions) {
      if (e === edition) continue;
      out.push({ key: "ed-" + e, icon, label: `Zu ${label} wechseln`, hint: "Edition", group: "Editionen", words: `${label} edition wechseln`, run: () => setEdition(e) });
    }
    return out;
  }, [instances, running, edition, go, setEdition, start, stop]);

  const shown = useMemo(() => {
    const words = norm(q).split(/\s+/).filter(Boolean);
    // Ohne Eingabe: Reiter und die fünf zuletzt gespielten Instanzen.
    if (!words.length) {
      const opens = items.filter((i) => i.key.startsWith("open-")).slice(0, 5);
      return [...items.filter((i) => i.group === "Reiter"), ...opens];
    }
    const hits = items.filter((i) => { const w = norm(i.words); return words.every((x) => w.includes(x)); }).slice(0, 12);
    hits.push({
      key: "search", icon: "compass", label: `„${q.trim()}“ in Entdecken suchen`, hint: "Modrinth · CurseForge",
      group: "Suche", words: "", run: () => { if (edition !== "java") setEdition("java"); go({ name: "browse", query: q.trim() }); },
    });
    return hits;
  }, [items, q, edition, go, setEdition]);

  useEffect(() => { setSel(0); }, [q]);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-i="${sel}"]`)?.scrollIntoView({ block: "nearest" });
  }, [sel]);

  if (!open) return null;

  function pick(i: Item | undefined) {
    if (!i) return;
    setOpen(false);
    i.run();
  }

  let lastGroup = "";
  return createPortal(
    <div className="pal" onClick={() => setOpen(false)}>
      <div className="pal__box" role="dialog" aria-label="Befehlsleiste" onClick={(e) => e.stopPropagation()}>
        <div className="pal__search">
          <Icon name="search" size={16} />
          <input ref={input} value={q} placeholder="Reiter, Instanz oder Mod suchen …" aria-label="Befehl suchen"
                 onChange={(e) => setQ(e.target.value)}
                 onKeyDown={(e) => {
                   if (e.key === "Escape") setOpen(false);
                   else if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, shown.length - 1)); }
                   else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
                   else if (e.key === "Enter") { e.preventDefault(); pick(shown[sel]); }
                 }} />
          <kbd>Esc</kbd>
        </div>
        <ul className="pal__list" ref={list} role="listbox">
          {shown.map((it, n) => {
            const head = it.group !== lastGroup ? it.group : null;
            lastGroup = it.group;
            return (
              <li key={it.key}>
                {head && <span className="pal__group">{head}</span>}
                <button data-i={n} role="option" aria-selected={n === sel}
                        className={`pal__item${n === sel ? " is-sel" : ""}`}
                        onMouseMove={() => setSel(n)} onClick={() => pick(it)}>
                  <Icon name={it.icon} size={16} />
                  <span className="pal__label u-truncate">{it.label}</span>
                  <span className="pal__hint">{it.hint}</span>
                </button>
              </li>
            );
          })}
        </ul>
        <div className="pal__foot"><kbd>↑</kbd><kbd>↓</kbd> wählen · <kbd>Enter</kbd> ausführen · <kbd>Strg</kbd>+<kbd>K</kbd> öffnen/schließen</div>
      </div>
    </div>,
    document.body,
  );
}
