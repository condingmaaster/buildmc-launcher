import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as api from "../lib/api";
import { useApp } from "../lib/store";
import { Icon } from "../components/Icon";
import { Badge, Button, Empty } from "../components/ui";
import { ago, num, playtime } from "../lib/format";
import type { Instance, KnownServer, LanServer, ServerOverview, ServerStatus } from "../lib/types";
import "./servers.css";

/* Server-Tab: gespeicherte Server mit echtem Status (alle 30 s neu
   abgefragt, mit Ping-Verlauf), der passenden Instanz je Server und
   Vorschlägen aus Serverlisten und Spielprotokollen („Hier hast du schon
   gespielt“). Mitspieler kommen aus den Protokollen, wer gerade online ist
   aus der Spielerauswahl, die der Server beim Ping mitschickt. */

const PING_EVERY_MS = 30_000;
const HISTORY = 20;

type Pings = Record<string, { status: ServerStatus; history: number[] }>;

/** Minecraft-Versionen in einer Versionsangabe des Servers. Bei Bereichen
 *  („1.8.x-1.21.x“, ViaVersion, Proxys) gibt es keine eindeutige Aussage. */
function serverVersion(v: string): string | null {
  const found = v.match(/\b\d+\.\d+(?:\.\d+)?(?:\.x)?\b/g) ?? [];
  if (found.length !== 1 || /x\b/.test(found[0]!) || /\d\s*-\s*\d/.test(v)) return null;
  return found[0]!;
}

function sameVersion(server: string, inst: string): boolean {
  return inst === server || inst.startsWith(`${server}.`);
}

function Sparkline({ values }: { values: number[] }) {
  if (values.length < 2) return null;
  const max = Math.max(...values, 50);
  const w = 56, h = 18;
  const pts = values.map((v, i) => `${(i / (HISTORY - 1)) * w},${h - 1 - (v / max) * (h - 2)}`).join(" ");
  return (
    <svg className="srvc__spark" width={w} height={h} viewBox={`0 0 ${w} ${h}`} aria-hidden>
      <polyline points={pts} fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinejoin="round" />
    </svg>
  );
}

function latencyTone(ms: number): "ok" | "warn" | "risk" {
  return ms < 80 ? "ok" : ms < 180 ? "warn" : "risk";
}

export function Servers() {
  const notify = useApp((s) => s.notify);
  const instances = useApp((s) => s.instances);
  const startInstance = useApp((s) => s.startInstance);
  const go = useApp((s) => s.go);
  const [data, setData] = useState<ServerOverview | null>(null);
  const [pings, setPings] = useState<Pings>({});
  const [pinging, setPinging] = useState(false);
  const [lan, setLan] = useState<LanServer[]>([]);
  const [scanning, setScanning] = useState(false);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [joining, setJoining] = useState("");

  const load = useCallback(() => {
    api.servers.overview().then(setData).catch((e) => {
      setData({ saved: [], suggested: [], learned: false });
      notify({ kind: "risk", title: "Server konnten nicht geladen werden", detail: String(e) });
    });
  }, [notify]);
  useEffect(load, [load]);

  const addresses = useMemo(
    () => [...new Set([...(data?.saved ?? []), ...(data?.suggested ?? [])].map((s) => s.address))],
    [data],
  );
  const addrRef = useRef(addresses);
  addrRef.current = addresses;

  const pingAll = useCallback(async () => {
    const list = addrRef.current;
    if (!list.length) return;
    setPinging(true);
    await Promise.all(list.map(async (a) => {
      const status = await api.servers.ping(a).catch(() => null);
      if (!status) return;
      setPings((p) => {
        const prev = p[a]?.history ?? [];
        const history = status.online ? [...prev, status.latency_ms].slice(-HISTORY) : prev;
        return { ...p, [a]: { status, history } };
      });
    }));
    setPinging(false);
  }, []);

  // Erst abfragen, sobald die Liste da ist; danach regelmäßig, aber nicht,
  // solange das Fenster versteckt ist.
  const key = addresses.join("|");
  useEffect(() => {
    void pingAll();
    const t = setInterval(() => { if (!document.hidden) void pingAll(); }, PING_EVERY_MS);
    return () => clearInterval(t);
  }, [key, pingAll]);

  const fallback = useMemo(
    () => [...instances].sort((a, b) => (b.last_played ?? "").localeCompare(a.last_played ?? ""))[0],
    [instances],
  );

  async function join(addr: string, instanceId: string | null) {
    const id = instanceId && instances.some((i) => i.id === instanceId) ? instanceId : fallback?.id;
    if (!id) {
      notify({ kind: "warn", title: "Keine Instanz vorhanden",
               detail: "Leg in der Bibliothek zuerst eine Instanz an." });
      return;
    }
    setJoining(addr);
    try {
      await startInstance(id, { kind: "server", address: addr });
    } catch (e) {
      notify({ kind: "risk", title: "Beitritt fehlgeschlagen", detail: String(e) });
    } finally {
      setJoining("");
    }
  }

  async function scan() {
    setScanning(true);
    try { setLan(await api.lan.discover()); }
    finally { setScanning(false); }
  }

  async function save(n: string, a: string, instanceId?: string | null) {
    const s = await api.servers.save(n, a);
    if (instanceId) await api.servers.update(s.id, { instanceId });
    return s;
  }

  async function add(e: React.FormEvent) {
    e.preventDefault();
    const a = address.trim();
    if (!a) return;
    if (data?.saved.some((s) => s.address.toLowerCase() === a.toLowerCase())) {
      notify({ kind: "warn", title: "Schon gespeichert", detail: a });
      return;
    }
    try {
      await save(name.trim() || a, a);
      setName(""); setAddress("");
      notify({ kind: "ok", title: "Server gespeichert" });
      load();
    } catch (err) {
      notify({ kind: "risk", title: "Speichern fehlgeschlagen", detail: String(err) });
    }
  }

  async function adopt(s: KnownServer) {
    try {
      // Die vorgeschlagene Instanz bleibt ein Vorschlag -- gewählt ist sie
      // erst, wenn man sie selbst auswählt.
      await save(s.name, s.address);
      notify({ kind: "ok", title: `${s.name} gespeichert` });
      load();
    } catch (err) {
      notify({ kind: "risk", title: "Speichern fehlgeschlagen", detail: String(err) });
    }
  }

  async function patch(s: KnownServer, p: { instanceId?: string | null; favorite?: boolean }) {
    if (!s.saved_id) return;
    try { await api.servers.update(s.saved_id, p); load(); }
    catch (err) { notify({ kind: "risk", title: "Ändern fehlgeschlagen", detail: String(err) }); }
  }

  async function remove(s: KnownServer) {
    if (!s.saved_id) return;
    try { await api.servers.remove(s.saved_id); load(); }
    catch (err) { notify({ kind: "risk", title: "Entfernen fehlgeschlagen", detail: String(err) }); }
  }

  const saved = useMemo(
    () => [...(data?.saved ?? [])].sort((a, b) => Number(b.favorite) - Number(a.favorite)),
    [data],
  );
  const onlineCount = saved.filter((s) => pings[s.address]?.status.online).length;

  return (
    <>
      <header className="topbar">
        <div className="topbar__lead">
          <h1 className="topbar__title">Server</h1>
          <span className="topbar__count">
            {num(saved.length)} gespeichert{saved.length > 0 && ` · ${num(onlineCount)} online`}
          </span>
        </div>
        <div className="topbar__spacer" />
        <Button icon="refresh" busy={pinging} onClick={() => void pingAll()}>Aktualisieren</Button>
        <Button icon="search" busy={scanning} onClick={() => void scan()}>LAN durchsuchen</Button>
      </header>

      <div className="srv u-scroll">
        <form className="srv__add" onSubmit={add}>
          <input className="input" placeholder="Name (optional)"
                 value={name} onChange={(e) => setName(e.target.value)}
                 aria-label="Servername" />
          <input className="input" placeholder="Adresse, z. B. play.buildmc.io"
                 value={address} onChange={(e) => setAddress(e.target.value)}
                 aria-label="Serveradresse" />
          <Button tone="primary" icon="plus" type="submit" disabled={!address.trim()}>
            Hinzufügen
          </Button>
        </form>

        {data && !saved.length && (
          <Empty icon="server" title="Keine Server gespeichert"
                 detail={data.suggested.length
                   ? "Übernimm unten einen Server, auf dem du schon gespielt hast, oder trag oben eine Adresse ein."
                   : "Trag oben eine Adresse ein oder durchsuche das lokale Netz."} />
        )}

        <ul className="srvc__list u-stagger">
          {saved.map((s) => (
            <ServerCard key={s.saved_id ?? s.address} s={s} ping={pings[s.address]} instances={instances}
                        fallback={fallback} joining={joining === s.address}
                        onJoin={(id) => void join(s.address, id)}
                        onInstance={(id) => void patch(s, { instanceId: id })}
                        onFavorite={() => void patch(s, { favorite: !s.favorite })}
                        onRemove={() => void remove(s)} />
          ))}
        </ul>

        {!!data?.suggested.length && (
          <section className="srv__section">
            <h2 className="strip__title">Hier hast du schon gespielt</h2>
            <p className="srv__lead">
              Aus den Serverlisten deiner Instanzen{data.learned ? " und deinen Spielprotokollen" : ""}.
              Übernimm sie, dann stehen sie oben bei deinen Servern.
            </p>
            <ul className="srvc__list">
              {data.suggested.map((s) => (
                <ServerCard key={s.address} s={s} ping={pings[s.address]} instances={instances}
                            fallback={fallback} joining={joining === s.address}
                            onJoin={(id) => void join(s.address, id)}
                            onAdopt={() => void adopt(s)} />
              ))}
            </ul>
          </section>
        )}

        {data && !data.learned && (
          <p className="srv__note">
            <Icon name="spark" size={14} />
            <span>
              Mit eingeschaltetem Spielerprofil siehst du hier auch, wie lange du wo gespielt hast,
              mit wem — und welche Instanz am besten passt.{" "}
              <button className="srv__link" onClick={() => go({ name: "settings" })}>Einstellungen</button>
            </span>
          </p>
        )}

        {lan.length > 0 && (
          <section className="srv__section">
            <h2 className="strip__title">Im lokalen Netz</h2>
            <ul className="srv__list">
              {lan.map((l) => (
                <li className="srv__item" key={`${l.address}:${l.port}`}>
                  <span className="srv__pulse is-on" />
                  <div className="srv__id">
                    <span className="srv__name u-truncate">{l.motd}</span>
                    <span className="srv__addr">{l.address}:{l.port}</span>
                  </div>
                  <div className="topbar__spacer" />
                  <Button size="sm" tone="primary" icon="play"
                          busy={joining === `${l.address}:${l.port}`} disabled={!fallback}
                          onClick={() => void join(`${l.address}:${l.port}`, null)}>
                    Beitreten
                  </Button>
                </li>
              ))}
            </ul>
          </section>
        )}
      </div>
    </>
  );
}

function ServerCard({ s, ping, instances, fallback, joining, onJoin, onInstance, onFavorite, onRemove, onAdopt }: {
  s: KnownServer;
  ping?: { status: ServerStatus; history: number[] };
  instances: Instance[];
  fallback?: Instance;
  joining: boolean;
  onJoin: (instanceId: string | null) => void;
  onInstance?: (id: string | null) => void;
  onFavorite?: () => void;
  onRemove?: () => void;
  onAdopt?: () => void;
}) {
  const st = ping?.status;
  const proposed = instances.find((i) => i.id === s.instance_id);
  const inst = proposed ?? fallback;
  const reason = proposed ? s.instance_reason : inst ? "zuletzt gespielt" : "";
  const want = st?.online ? serverVersion(st.version) : null;
  const mismatch = want && inst && !sameVersion(want, inst.mc_version) ? want : null;
  const better = mismatch ? instances.find((i) => sameVersion(mismatch, i.mc_version)) : undefined;
  const friendsOnline = st?.online ? s.friends.filter((f) => st.players.includes(f)) : [];

  return (
    <li className={`srvc${s.favorite ? " is-fav" : ""}`}>
      <div className="srvc__icon">
        {st?.favicon ? <img src={st.favicon} alt="" /> : <Icon name="server" size={22} />}
        <span className={`srv__pulse${st?.online ? " is-on" : ""}`}
              title={!st ? "wird abgefragt" : st.online ? "online" : "nicht erreichbar"} />
      </div>

      <div className="srvc__main">
        <div className="srvc__head">
          <span className="srv__name u-truncate">{s.name}</span>
          {s.address !== s.name && <span className="srv__addr u-truncate">{s.address}</span>}
        </div>

        <div className="srvc__status">
          {!st ? <span className="srvc__muted">wird abgefragt …</span>
            : st.online ? (
              <>
                <Badge tone="ok" title={st.players.length ? st.players.join(", ") : undefined}>
                  {num(st.players_online)}/{num(st.players_max)} Spieler
                </Badge>
                <span className={`srvc__ping is-${latencyTone(st.latency_ms)}`}
                      title={ping!.history.length > 1 ? `Verlauf: ${ping!.history.join(", ")} ms` : undefined}>
                  <Sparkline values={ping!.history} />
                  {st.latency_ms} ms
                </span>
                {st.version && <Badge>{st.version}</Badge>}
                {st.motd && <span className="srvc__motd u-truncate">{st.motd}</span>}
              </>
            ) : <Badge tone="risk">nicht erreichbar</Badge>}
        </div>

        {(s.seconds > 0 || s.friends.length > 0) && (
          <div className="srvc__facts">
            {s.seconds > 0 && (
              <span><Icon name="clock" size={13} /> {playtime(s.seconds)} gespielt
                {s.last_played > 0 && ` · zuletzt ${ago(new Date(s.last_played * 1000).toISOString())}`}</span>
            )}
            {friendsOnline.length > 0 ? (
              <span className="srvc__friends is-on">
                <Icon name="users" size={13} /> online: {friendsOnline.join(", ")}
              </span>
            ) : s.friends.length > 0 && (
              <span className="srvc__friends" title="Haben oft mit dir gespielt">
                <Icon name="users" size={13} /> {s.friends.slice(0, 4).join(", ")}
                {s.friends.length > 4 && ` +${s.friends.length - 4}`}
              </span>
            )}
          </div>
        )}

        {mismatch && (
          <div className="srvc__warn">
            <Icon name="warn" size={13} />
            <span>Server läuft auf {mismatch}, „{inst!.name}“ auf {inst!.mc_version}.</span>
            {better && onInstance && (
              <button className="srv__link" onClick={() => onInstance(better.id)}>
                „{better.name}“ nehmen
              </button>
            )}
          </div>
        )}
      </div>

      <div className="srvc__side">
        <label className="srvc__inst">
          <span>mit</span>
          {onInstance ? (
            <select className="input" value={s.instance_chosen ? s.instance_id ?? "" : ""}
                    disabled={!instances.length}
                    onChange={(e) => onInstance(e.target.value || null)}>
              <option value="">{inst && !s.instance_chosen ? `${inst.name} (automatisch)` : "automatisch"}</option>
              {instances.map((i) => <option key={i.id} value={i.id}>{i.name} · {i.mc_version}</option>)}
            </select>
          ) : <strong className="u-truncate">{inst?.name ?? "—"}</strong>}
        </label>
        {reason && <span className="srvc__reason">{reason}</span>}
        <div className="srvc__actions">
          {onFavorite && (
            <button className={`srvc__star${s.favorite ? " is-on" : ""}`} onClick={onFavorite}
                    aria-label={s.favorite ? "Nicht mehr anheften" : "Anheften"} aria-pressed={s.favorite}>
              <Icon name="star" size={16} />
            </button>
          )}
          {onAdopt && <Button size="sm" icon="plus" onClick={onAdopt}>Übernehmen</Button>}
          <Button size="sm" tone="primary" icon="play" busy={joining} disabled={!inst}
                  onClick={() => onJoin(inst?.id ?? null)}>
            Beitreten
          </Button>
          {onRemove && (
            <button className="mod__x" aria-label={`${s.name} entfernen`} onClick={onRemove}>
              <Icon name="trash" size={15} />
            </button>
          )}
        </div>
      </div>
    </li>
  );
}
