import { useEffect, useState } from "react";
import { useApp } from "../lib/store";
import { Button, Switch } from "../components/ui";
import { Icon, type IconName } from "../components/Icon";
import { PROFILE_EXPLAINED } from "../views/PlayerProfile";
import "./setup.css";

/* Einrichtung beim ersten Start: kurz durch den Launcher führen und das
   Spielerprofil erklären. Das Profil bleibt aus, solange niemand es hier
   (oder später) bewusst einschaltet. Jederzeit überspringbar. */

const TOUR: { icon: IconName; title: string; text: string }[] = [
  { icon: "home", title: "Start", text: "Das zuletzt gespielte mit einem Klick fortsetzen, Hinweise zu deinen Instanzen und Neuigkeiten von Minecraft, Fabric und NeoForge." },
  { icon: "library", title: "Bibliothek", text: "Deine Instanzen. Starten, Mods verwalten, Sicherungen — alles an einem Ort." },
  { icon: "compass", title: "Entdecken", text: "Mods, Shader und Modpacks suchen und mit einem Klick in eine Instanz legen." },
  { icon: "spark", title: "Assistent", text: "Beschreib in eigenen Worten, was du spielen willst — er stellt dir eine passende Instanz zusammen." },
  { icon: "server", title: "Server", text: "Deine Server mit Live-Status, passender Instanz und wer von deinen Mitspielern gerade online ist." },
  { icon: "shield", title: "Sicherheit", text: "Prüft jede Mod auf Herkunft und Schadcode, mit Quarantäne für Verdächtiges." },
  { icon: "gear", title: "Einstellungen", text: "Konten, Arbeitsspeicher, Java, Aussehen, Speicherplatz – mit Suche über alles." },
];

const STEPS = ["Willkommen", "Rundgang", "Spielerprofil", "Fertig"] as const;

export function Setup() {
  const config = useApp((s) => s.config);
  const patchConfig = useApp((s) => s.patchConfig);
  const [step, setStep] = useState(0);
  const [profile, setProfile] = useState(false);
  const [notes, setNotes] = useState(!!config?.desktop_notifications);

  const open = !!config && !config.setup_done;
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") void finish(false); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!config || config.setup_done) return null;

  /** `chosen`: false heißt übersprungen -- dann bleibt alles, wie es war. */
  async function finish(chosen: boolean) {
    await patchConfig({
      setup_done: true,
      profile_hint_at: new Date().toISOString(),
      ...(chosen ? { player_profile: profile, desktop_notifications: notes } : {}),
    });
  }

  const last = step === STEPS.length - 1;

  return (
    <div className="setup" role="dialog" aria-modal="true" aria-label="Einrichtung">
      <div className="setup__card u-rise">
        <ol className="setup__dots" aria-label="Fortschritt">
          {STEPS.map((s, i) => (
            <li key={s} className={i === step ? "is-on" : i < step ? "is-done" : ""}>{s}</li>
          ))}
        </ol>

        {step === 0 && (
          <div className="setup__body">
            <div className="setup__hero"><Icon name="grass" size={34} /></div>
            <h2>Willkommen bei BuildMC</h2>
            <p>
              In einer Minute zeigen wir dir, wo was ist, und du entscheidest, ob der Launcher
              lernen darf, wie du spielst. Du kannst das jederzeit überspringen und alles später
              in den Einstellungen ändern.
            </p>
          </div>
        )}

        {step === 1 && (
          <div className="setup__body">
            <h2>Kurzer Rundgang</h2>
            <ul className="setup__tour">
              {TOUR.map((t) => (
                <li key={t.title}>
                  <Icon name={t.icon} size={18} />
                  <span><strong>{t.title}</strong>{t.text}</span>
                </li>
              ))}
            </ul>
          </div>
        )}

        {step === 2 && (
          <div className="setup__body">
            <h2>Spielerprofil <span className="setup__opt">freiwillig</span></h2>
            <p>{PROFILE_EXPLAINED}</p>
            <ul className="setup__list">
              <li>Zeigt dir, was für ein Spielertyp du bist, und empfiehlt passende Mods.</li>
              <li>Der Assistent kennt deinen Stil und muss weniger fragen.</li>
              <li>Jederzeit abschaltbar, „Gelerntes löschen“ setzt alles zurück.</li>
            </ul>
            <label className="setup__switch">
              <span><strong>Spielerprofil einschalten</strong>
                <em>Standardmäßig aus. Nur wenn du es willst.</em></span>
              <Switch checked={profile} onChange={setProfile} label="Spielerprofil einschalten" />
            </label>
            <label className="setup__switch">
              <span><strong>Systembenachrichtigungen</strong>
                <em>Meldet Versions-Wecker und Updates, wenn das Fenster nicht im Blick ist.</em></span>
              <Switch checked={notes} onChange={setNotes} label="Systembenachrichtigungen" />
            </label>
          </div>
        )}

        {last && (
          <div className="setup__body">
            <div className="setup__hero"><Icon name="check" size={34} /></div>
            <h2>Alles bereit</h2>
            <p>
              {profile
                ? "Das Spielerprofil ist an. Nach etwa einer Stunde Spielzeit siehst du im Assistenten, wie du spielst."
                : "Das Spielerprofil bleibt aus. Du findest es im Assistenten und unter Einstellungen → Assistent."}
              {" "}Leg am besten in der Bibliothek deine erste Instanz an — oder frag den Assistenten.
            </p>
          </div>
        )}

        <div className="setup__actions">
          {!last && <button className="setup__skip" onClick={() => void finish(false)}>Überspringen</button>}
          <div className="setup__spacer" />
          {step > 0 && <Button tone="ghost" onClick={() => setStep(step - 1)}>Zurück</Button>}
          {last
            ? <Button tone="primary" icon="check" onClick={() => void finish(true)}>Los geht’s</Button>
            : <Button tone="primary" iconRight="chevron" onClick={() => setStep(step + 1)}>Weiter</Button>}
        </div>
      </div>
    </div>
  );
}

/* ---- Gelegentlicher Hinweis ------------------------------------------ */

const HINT_EVERY_DAYS = 14;
const HINT_DELAY_MS = 45_000;

/** Erinnert ab und zu ans Spielerprofil -- nur solange es aus ist, nie
 *  während des Spielens, und nie wieder nach „Nicht mehr erinnern“. */
export function ProfileHint() {
  const config = useApp((s) => s.config);
  const patchConfig = useApp((s) => s.patchConfig);
  const go = useApp((s) => s.go);
  const playing = useApp((s) => s.running.length > 0);
  const [due, setDue] = useState(false);

  const eligible = !!config && config.setup_done && !config.player_profile && !config.profile_hint_never;
  const last = config?.profile_hint_at ? Date.parse(config.profile_hint_at) : 0;
  const old = Date.now() - last >= HINT_EVERY_DAYS * 86_400_000;

  useEffect(() => {
    if (!eligible || !old) { setDue(false); return; }
    const t = setTimeout(() => setDue(true), HINT_DELAY_MS);
    return () => clearTimeout(t);
  }, [eligible, old]);

  if (!due || !eligible || playing) return null;

  const later = () => { setDue(false); void patchConfig({ profile_hint_at: new Date().toISOString() }); };

  return (
    <aside className="upd phint" role="dialog" aria-label="Spielerprofil">
      <div className="upd__head">
        <Icon name="spark" size={17} />
        <div className="upd__title">
          <strong>Soll der Launcher lernen, wie du spielst?</strong>
          <span>Das Spielerprofil ist aus</span>
        </div>
      </div>
      <p className="upd__hint">
        Er erkennt deinen Spielstil, empfiehlt passende Mods und der Assistent muss weniger fragen.
        Alles bleibt auf deinem Rechner.
      </p>
      <div className="upd__actions">
        <Button tone="ghost" size="sm" onClick={() => { setDue(false); void patchConfig({ profile_hint_never: true }); }}>
          Nicht mehr erinnern
        </Button>
        <Button tone="ghost" size="sm" onClick={later}>Später</Button>
        <Button tone="primary" size="sm" onClick={() => {
          setDue(false);
          void patchConfig({ player_profile: true, profile_hint_at: new Date().toISOString() });
          go({ name: "assistant" });
        }}>Einschalten</Button>
      </div>
    </aside>
  );
}
