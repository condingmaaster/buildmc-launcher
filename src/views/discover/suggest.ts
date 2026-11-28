/* "Passt zu deinen Mods": Vorschlaege aus dem, was schon in der Instanz
   steckt. Bewusst feste Regeln statt einer Rangliste -- jeder Vorschlag
   nennt seinen Grund, und keiner ist erfunden. Die Kennungen sind die
   Modrinth-Projekt-IDs (am 29.11.2026 gegen die API geprueft). */

export const ID = {
  sodium: "AANobbMI", iris: "YL57xq9U", lithium: "gvQqBUqZ", fabricApi: "P7dR8mSH",
  modmenu: "mOgUt4GM", ferrite: "uXXizFIs", entityCulling: "NNAgCjsB", immediatelyFast: "5ZwdcRci",
  jade: "nvQzSEkH", jei: "u6dRKJwZ", emi: "fRiHVvU7", appleskin: "EsAfCjCV",
  sodiumExtra: "PtjYWJkn", reeses: "Bh37bMuy", zoomify: "w7ThoJFB", continuity: "1IjD5062",
  dynamicFps: "LQ3K71Q1", krypton: "fQEb0iXm",
} as const;

const REI = "nfn13YXA";

export interface Suggestion { id: string; reason: string }

/** Welche Mods passen zur Instanz? `has` kennt die Projekt-IDs der Instanz. */
export function suggestions(has: Set<string>, loader: string, modCount: number): Suggestion[] {
  const fabricish = loader === "fabric" || loader === "buildmc" || loader === "quilt";
  const out: Suggestion[] = [];
  const add = (id: string, reason: string) => {
    if (!has.has(id) && !out.some((s) => s.id === id)) out.push({ id, reason });
  };

  if (has.has(ID.sodium)) {
    add(ID.iris, "Du hast Sodium – mit Iris laufen Shader darauf");
    add(ID.sodiumExtra, "Mehr Grafikoptionen für dein Sodium");
    add(ID.reeses, "Übersichtlicheres Einstellungsmenü für Sodium");
    add(ID.lithium, "Ergänzt Sodium: schnellere Spiellogik statt Grafik");
    add(ID.ferrite, "Weniger Arbeitsspeicher, passt zu jedem Sodium-Setup");
  } else if (fabricish || loader === "neoforge") {
    add(ID.sodium, "Noch kein Performance-Mod drin – Sodium bringt oft doppelte FPS");
  }
  if (has.has(ID.iris)) add(ID.continuity, "Verbundene Glastexturen, passt zu Shadern");

  if (fabricish) {
    if (modCount > 0) add(ID.fabricApi, "Fast jede Fabric-Mod braucht die Fabric API");
    if (modCount >= 5) add(ID.modmenu, `Bei ${modCount} Mods: Liste und Einstellungen im Spiel`);
  }
  const recipes = has.has(ID.jei) || has.has(ID.emi) || has.has(REI);
  if (recipes) add(ID.jade, "Du hast eine Rezeptanzeige – Jade zeigt dazu, worauf du schaust");
  else if (modCount >= 15) add(ID.emi, `Bei ${modCount} Mods verliert man ohne Rezeptanzeige den Überblick`);
  if (modCount >= 25) add(ID.ferrite, `Bei ${modCount} Mods spart FerriteCore spürbar Arbeitsspeicher`);
  if (modCount >= 1) add(ID.dynamicFps, "Spart Strom und Hitze, wenn das Spiel im Hintergrund ist");
  return out;
}
