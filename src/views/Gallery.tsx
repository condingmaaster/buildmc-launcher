import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon } from "../components/Icon";
import { Button, Empty } from "../components/ui";
import { bytes } from "../lib/format";
import type { Screenshot } from "../lib/types";
import "./gallery.css";

/* Galerie: alle F2-Bilder aus allen Instanzen an einem Ort, nach Monat
   gruppiert. Vorschauen werden erst geladen, wenn die Kachel in Sicht
   kommt -- sonst zöge ein Ordner mit 500 Bildern alles auf einmal ins
   Webview. */

type Shot = Screenshot & { instance_id: string };

const PAGE = 48;

const MONTH = new Intl.DateTimeFormat("de-DE", { month: "long", year: "numeric" });
const WHEN = new Intl.DateTimeFormat("de-DE", { dateStyle: "medium", timeStyle: "short" });

const key = (s: Shot) => `${s.instance_id}/${s.file}`;

/* Vorschauen über Kacheln und Großansicht hinweg merken; begrenzt, damit
   der Speicher nicht mit jedem Durchblättern wächst. */
const cache = new Map<string, string>();
/** Obergrenze in Zeichen (≈ Bytes) -- ein einzelnes Bild kann 20 MB haben. */
const CACHE_CHARS = 160 * 1024 * 1024;
let cached = 0;
function remember(k: string, v: string) {
  const old = cache.get(k);
  if (old) { cached -= old.length; cache.delete(k); }
  cache.set(k, v);
  cached += v.length;
  while ((cache.size > 120 || cached > CACHE_CHARS) && cache.size > 1) {
    const first = cache.keys().next().value as string;
    cached -= cache.get(first)!.length;
    cache.delete(first);
  }
}
function forget(k: string) {
  const old = cache.get(k);
  if (old) { cached -= old.length; cache.delete(k); }
}
function preview(s: Shot): Promise<string> {
  const hit = cache.get(key(s));
  if (hit) return Promise.resolve(hit);
  return api.screenshots.preview(s.instance_id, s.file).then((d) => { remember(key(s), d); return d; });
}

export function Gallery() {
  const instances = useApp((s) => s.instances);
  const notify = useApp((s) => s.notify);
  const go = useApp((s) => s.go);
  const [list, setList] = useState<Shot[] | null>(null);
  const [filter, setFilter] = useState<string>("alle");
  const [shown, setShown] = useState(PAGE);
  const [open, setOpen] = useState<number | null>(null);

  const load = useCallback(() => {
    void api.screenshots.all().then(setList).catch(() => setList([]));
  }, []);
  useEffect(load, [load]);

  const names = useMemo(() => new Map(instances.map((i) => [i.id, i.name])), [instances]);
  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const s of list ?? []) m.set(s.instance_id, (m.get(s.instance_id) ?? 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [list]);

  const visible = useMemo(
    () => (list ?? []).filter((s) => filter === "alle" || s.instance_id === filter),
    [list, filter],
  );
  const groups = useMemo(() => {
    const out: { label: string; items: { shot: Shot; index: number }[] }[] = [];
    visible.slice(0, shown).forEach((shot, index) => {
      const label = shot.modified ? MONTH.format(new Date(shot.modified * 1000)) : "Ohne Datum";
      const last = out[out.length - 1];
      if (last?.label === label) last.items.push({ shot, index });
      else out.push({ label, items: [{ shot, index }] });
    });
    return out;
  }, [visible, shown]);

  const total = (list ?? []).reduce((n, s) => n + s.size_bytes, 0);

  async function remove(s: Shot) {
    try {
      await api.screenshots.remove(s.instance_id, s.file);
      forget(key(s));
      notify({ kind: "ok", title: "Screenshot gelöscht" });
      setList((l) => l?.filter((x) => key(x) !== key(s)) ?? l);
      setOpen((i) => (i === null ? null : visible.length <= 1 ? null : Math.min(i, visible.length - 2)));
    } catch (e) {
      notify({ kind: "risk", title: "Das hat nicht geklappt", detail: String(e) });
    }
  }

  return (
    <>
      <header className="topbar">
        <div className="topbar__lead">
          <h1 className="topbar__title">Galerie</h1>
          {list && list.length > 0 && (
            <span className="topbar__count">{list.length} Bilder · {bytes(total)}</span>
          )}
        </div>
        <div className="topbar__spacer" />
        <Button tone="ghost" size="sm" icon="refresh" onClick={load}>Neu laden</Button>
      </header>

      <div className="gal u-scroll">
        {counts.length > 1 && (
          <div className="gal__chips" role="tablist" aria-label="Instanz">
            <button role="tab" aria-selected={filter === "alle"} className={`gal__chip${filter === "alle" ? " is-on" : ""}`}
                    onClick={() => { setFilter("alle"); setShown(PAGE); }}>
              Alle <span>{list?.length}</span>
            </button>
            {counts.map(([id, n]) => (
              <button key={id} role="tab" aria-selected={filter === id} className={`gal__chip${filter === id ? " is-on" : ""}`}
                      onClick={() => { setFilter(id); setShown(PAGE); }}>
                {names.get(id) ?? id} <span>{n}</span>
              </button>
            ))}
          </div>
        )}

        {list === null && <div className="gal__grid">{[0, 1, 2, 3, 4, 5].map((k) => <div key={k} className="gal__tile is-skeleton" />)}</div>}

        {list && !list.length && (
          <Empty icon="camera" title="Noch keine Screenshots"
                 detail="Drück im Spiel F2 – die Bilder aus allen Instanzen landen dann hier." />
        )}

        {groups.map((g) => (
          <section key={g.label} className="gal__group">
            <h2 className="gal__month">{g.label}</h2>
            <div className="gal__grid">
              {g.items.map(({ shot, index }) => (
                <Tile key={key(shot)} shot={shot} name={filter === "alle" ? names.get(shot.instance_id) : undefined}
                      onOpen={() => setOpen(index)} />
              ))}
            </div>
          </section>
        ))}

        {visible.length > shown && (
          <Button onClick={() => setShown((n) => n + PAGE)}>Mehr zeigen ({visible.length - shown} weitere)</Button>
        )}
      </div>

      {open !== null && visible[open] && (
        <Viewer shots={visible} index={open} names={names}
                onIndex={(i) => setOpen((i + visible.length) % visible.length)}
                onClose={() => setOpen(null)}
                onDelete={(s) => void remove(s)}
                onInstance={(id) => go({ name: "instance", id })} />
      )}
    </>
  );
}

function Tile({ shot, name, onOpen }: { shot: Shot; name?: string; onOpen: () => void }) {
  const ref = useRef<HTMLButtonElement>(null);
  const [src, setSrc] = useState<string | null>(cache.get(key(shot)) ?? null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (src || failed || !ref.current) return;
    let alive = true;
    const io = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      io.disconnect();
      preview(shot).then((d) => { if (alive) setSrc(d); }).catch(() => { if (alive) setFailed(true); });
    }, { rootMargin: "300px" });
    io.observe(ref.current);
    return () => { alive = false; io.disconnect(); };
  }, [shot, src, failed]);

  return (
    <button ref={ref} className={`gal__tile${src ? "" : " is-skeleton"}`} onClick={onOpen}
            aria-label={`Screenshot ${shot.file} ansehen`}>
      {src && <img src={src} alt="" />}
      {failed && <span className="gal__ph">Keine Vorschau</span>}
      {name && <span className="gal__tag u-truncate">{name}</span>}
    </button>
  );
}

function Viewer({ shots, index, names, onIndex, onClose, onDelete, onInstance }: {
  shots: Shot[]; index: number; names: Map<string, string>;
  onIndex: (i: number) => void; onClose: () => void; onDelete: (s: Shot) => void; onInstance: (id: string) => void;
}) {
  const shot = shots[index]!;
  const [src, setSrc] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);

  useEffect(() => {
    let alive = true;
    setSrc(cache.get(key(shot)) ?? null);
    setConfirm(false);
    preview(shot).then((d) => { if (alive) setSrc(d); }).catch(() => { if (alive) setSrc(null); });
    return () => { alive = false; };
  }, [shot]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onClose();
      else if (e.key === "ArrowRight") onIndex(index + 1);
      else if (e.key === "ArrowLeft") onIndex(index - 1);
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [index, onClose, onIndex]);

  /* Ins body hängen: der Hauptbereich ist animiert (transform), darin
     wäre position: fixed nur so groß wie der Hauptbereich. */
  return createPortal(
    <div className="gal__view" role="dialog" aria-label="Screenshot" onClick={onClose}>
      <div className="gal__view-box" onClick={(e) => e.stopPropagation()}>
        <div className="gal__view-stage">
          {shots.length > 1 && (
            <button className="gal__nav is-prev" aria-label="Vorheriges Bild" onClick={() => onIndex(index - 1)}>
              <Icon name="chevron" size={20} />
            </button>
          )}
          {src ? <img src={src} alt={shot.file} /> : <p className="gal__ph">Lädt …</p>}
          {shots.length > 1 && (
            <button className="gal__nav" aria-label="Nächstes Bild" onClick={() => onIndex(index + 1)}>
              <Icon name="chevron" size={20} />
            </button>
          )}
        </div>
        <div className="gal__view-bar">
          <div className="gal__view-meta">
            <strong>{names.get(shot.instance_id) ?? shot.instance_id}</strong>
            <span>
              {shot.modified ? WHEN.format(new Date(shot.modified * 1000)) : shot.file} · {bytes(shot.size_bytes)} · {index + 1}/{shots.length}
            </span>
          </div>
          <Button size="sm" tone="ghost" icon="folder" onClick={() => void api.instances.openFolder(shot.instance_id)}>Ordner</Button>
          <Button size="sm" tone="ghost" onClick={() => onInstance(shot.instance_id)}>Zur Instanz</Button>
          {confirm
            ? <Button size="sm" tone="danger" icon="trash" onClick={() => onDelete(shot)}>Wirklich löschen</Button>
            : <Button size="sm" tone="ghost" icon="trash" onClick={() => setConfirm(true)}>Löschen</Button>}
          <Button size="sm" onClick={onClose}>Schließen</Button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
