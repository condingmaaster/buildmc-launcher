/* =========================================================================
   Mock-Backend.

   Bedient dieselbe Schnittstelle wie Rust, damit die Oberflaeche ohne
   Tauri im Browser lauft. Die Instanzen entsprechen einer echten
   Installation, damit Layout und Textlaengen unter realistischen Daten
   geprueft werden. Wird im Tauri-Build nie geladen.
   ========================================================================= */

import type {
  ForeignLauncher,
  Watch,
  Account, Config, Instance, InstalledMod, JavaInfo, LanServer, ManifestType,
  ModVersion, ProjectType, World, WorldBackup, WorldInfo, ModProblem, ModDiff, ModProfile, ModProfileResult, InstServer, ConfigFile, PackFile, DataPack, WorldStats, Schematic, Screenshot, LogFile, LogContent, StorageEntry, RunningInstance, SavedServer, SearchResult, Snapshot, KnownServer, ServerOverview, ServerStatus,
  Telemetry, VersionEntry,
} from "./types";
import { withChannel } from "./versions";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const inst = (
  id: string, name: string, mc: string, loader: Instance["loader"],
  mods: number, lastPlayed: string, group: string | null,
  playSeconds: number, launches: number,
): Instance => ({
  id, name, mc_version: mc, loader,
  fabric_version: loader === "fabric" ? "0.19.5" : null,
  buildmc_mod_version: loader === "buildmc" ? "1.4.2" : null,
  mods: Array.from({ length: mods }, (_, i) => `mod-${i}.jar`),
  resource_packs: [], shader_packs: [], jvm_args: [],
  min_ram: 2048, max_ram: 6144, use_custom_ui: false,
  created_at: "2026-05-02T10:00:00Z", last_played: lastPlayed,
  group, play_seconds: playSeconds, launch_count: launches,
  icon: null, accent: null, notes: "", locked: false, java_path_override: null,
});

const INSTANCES: Instance[] = [
  inst("0c205d46", "Grade So",  "1.21.4",  "buildmc", 42, "2026-09-27T18:12:00Z", "Survival",  201_600, 148),
  inst("156caedd", "1.21.11",   "1.21.11", "buildmc", 18, "2026-09-27T09:41:00Z", "Survival",   54_300,  61),
  inst("24de3c6e", "1.16.5",    "1.16.5",  "buildmc", 96, "2026-09-26T21:03:00Z", "Modpacks",  388_800, 302),
  inst("3de6c8fa", "test",      "1.21.11", "vanilla",  0, "2026-09-25T14:20:00Z", null,          3_600,   7),
  inst("c32f091a", "26.1.2",    "26.1.2",  "buildmc",  7, "2026-08-13T19:55:00Z", "Testing",    21_900,  33),
  inst("d4972690", "1.21.1",    "1.21.1",  "buildmc", 31, "2026-09-25T16:38:00Z", "Survival",  142_200,  97),
  inst("fd52a932", "1.21.4",    "1.21.4",  "vanilla",  0, "2026-07-01T11:02:00Z", null,          8_100,  12),
];

/* Echte Kontonamen, UUIDs und Skins aus der vorhandenen Installation,
   damit Namenslaengen, Abstaende und der Kopf-Ausschnitt unter realen
   Daten geprueft werden.

   Die Skin-Adresse kommt im Betrieb aus dem Minecraft-Profil:
   fuer das eigene Konto ueber `api.minecraftservices.com/minecraft/profile`
   mit dem Zugriffstoken, fuer fremde Spieler ohne Token ueber
   `sessionserver.mojang.com/session/minecraft/profile/<uuid>`.
   Die hier eingetragenen Adressen stammen genau daher. */
const ACCOUNTS: Account[] = [
  { id: "a1", username: "JUWAN2011", uuid: "694aa712-2e20-499e-ab33-0ada95d10400",
    account_type: "microsoft", active: true, expires_at: Date.now() + 3_600_000,
    offline: false,
    skin_url: "https://textures.minecraft.net/texture/"
            + "3d996abc69ea70a20442855e429bf44b45111f9818d0f8c46272e12d12bec218" },
  { id: "a2", username: "CodingMaster_", uuid: "be61331d-4121-4692-bfb6-2d598421a01c",
    account_type: "microsoft", active: false, expires_at: Date.now() + 3_600_000,
    offline: false, skin_url: null },
  { id: "a3", username: "Testspieler", uuid: "b6f4a9c2-0000-3000-8000-1f2e3d4c5b6a",
    account_type: "offline", active: false, expires_at: 0,
    offline: true, skin_url: null },
];

/* Versions-Wecker, nur im Speicher. */
const WATCHES: Watch[] = [];
const MOD_GROUPS: Record<string, string> = {};

const SERVERS: SavedServer[] = [
  { id: "s1", name: "BuildMC Hauptserver", address: "play.buildmc.io", favorite: true, instance_id: null },
  { id: "s2", name: "CommunitySMP", address: "smp.example.net", favorite: false, instance_id: "d4972690" },
  { id: "s3", name: "Testserver", address: "localhost:25565", favorite: false, instance_id: null },
];

/* Was die Server im Mock antworten -- mit leicht schwankendem Ping. */
const MOCK_STATUS: Record<string, Omit<ServerStatus, "latency_ms"> & { ms: number }> = {
  "play.buildmc.io": { online: true, players_online: 47, players_max: 120, version: "Paper 1.21.4",
    motd: "Willkommen zurück", players: ["Steve", "Flowe_X2", "Alex"], favicon: null, ms: 24 },
  "smp.example.net": { online: true, players_online: 8, players_max: 40, version: "Paper 1.21.11",
    motd: "Saison 3 läuft", players: ["mka197"], favicon: null, ms: 91 },
  "cousinsmp.de": { online: true, players_online: 12, players_max: 100, version: "Velocity 1.21.x-26.1",
    motd: "Cousin SMP — Nova & Farmwelt", players: ["FossilGnat8554", "JasonABIII"], favicon: null, ms: 38 },
  "hugosmp.net": { online: true, players_online: 3, players_max: 20, version: "Paper 1.20.1",
    motd: "Hugo SMP", players: [], favicon: null, ms: 55 },
};

const MOCK_PLAYED: Record<string, Partial<KnownServer>> = {
  "play.buildmc.io": { seconds: 41 * 3600, joins: 63, friends: ["Flowe_X2", "Steve"],
    instance_id: "0c205d46", instance_reason: "damit hier 41 h gespielt" },
  "cousinsmp.de": { seconds: 207 * 3600, joins: 412, instance_id: "0c205d46", instance_reason: "damit hier 78 h gespielt",
    friends: ["FossilGnat8554", "Flowe_X2", "mka197", "JasonABIII", "ZyntraX_X"] },
  "hugosmp.net": { seconds: 16 * 3600, joins: 21, instance_id: "24de3c6e", instance_reason: "damit hier 16 h gespielt" },
  "jona.swiftservers.org": { seconds: 10 * 3600, joins: 14, instance_id: "156caedd", instance_reason: "steht in der Serverliste von „1.21.11“" },
};

function mockKnown(s: { id?: string; name: string; address: string; favorite?: boolean; instance_id?: string | null }): KnownServer {
  const p = MOCK_PLAYED[s.address] ?? {};
  const chosen = !!s.instance_id;
  return {
    saved_id: s.id ?? null, name: s.name, address: s.address, favorite: !!s.favorite,
    instance_id: s.instance_id ?? p.instance_id ?? null,
    instance_reason: chosen ? "von dir gewählt" : p.instance_reason ?? "",
    instance_chosen: chosen, seconds: p.seconds ?? 0, joins: p.joins ?? 0,
    last_played: p.seconds ? Math.floor(Date.now() / 1000) - 86_400 * 2 : 0, friends: p.friends ?? [],
  };
}

/* ---- Sicherheit (Mock) ----------------------------------------------- */
const SEC = {
  key: null as string | null, clamav: false, mode: "warn" as "warn" | "block", auto: true,
  allowed: new Set<string>(),
  scans: [] as { instance_id: string; checked_at: string; files: number; risk: number; warn: number; verified: number }[],
  quarantine: [] as { id: string; instance_id: string; instance_name: string; filename: string; sha1: string; reason: string; moved_at: string }[],
};

const MOCK_DATA = [
  { key: "instances", label: "Instanzen", detail: "Welten, Mods, Einstellungen deiner Java-Instanzen", bytes: 14_800_000_000, cleanable: false },
  { key: "game", label: "Spieldateien", detail: "Versionen, Bibliotheken und Ressourcen -- werden bei Bedarf neu geladen", bytes: 3_900_000_000, cleanable: false },
  { key: "java", label: "Java", detail: "Vom Launcher geladene Java-Laufzeiten", bytes: 820_000_000, cleanable: false },
  { key: "snapshots", label: "Sicherungen", detail: "Automatische und eigene Sicherungen", bytes: 2_100_000_000, cleanable: false },
  { key: "trash", label: "Papierkorb", detail: "Gelöschte Instanzen, wiederherstellbar in der Bibliothek", bytes: 640_000_000, cleanable: false },
  { key: "cache", label: "Cache", detail: "Zwischengespeicherte Suchergebnisse und Bilder", bytes: 312_000_000, cleanable: true },
  { key: "logs", label: "Protokolle", detail: "Protokolle des Launchers und Installer-Logs", bytes: 18_400_000, cleanable: true },
  { key: "downloads", label: "Alte Downloads", detail: "Heruntergeladene Updates und Installer", bytes: 96_000_000, cleanable: true },
];

type MockFile = { f: string; mr?: string; lv?: "info" | "warn" | "risk"; t?: string; d?: string; at?: string };
const SEC_FILES: MockFile[] = [
  { f: "sodium-fabric-0.6.5+mc1.21.4.jar", mr: "Sodium" },
  { f: "lithium-fabric-0.14.3+mc1.21.4.jar", mr: "Lithium" },
  { f: "fabric-api-0.110.5+1.21.4.jar", mr: "Fabric API" },
  { f: "iris-fabric-1.8.1+mc1.21.4.jar", mr: "Iris Shaders" },
  { f: "xaeros_minimap_24.6.1_Fabric_1.21.4.jar", mr: "Xaero's Minimap" },
  { f: "simple-voice-chat-fabric-1.21.4-2.5.26.jar", mr: "Simple Voice Chat", lv: "info",
    t: "Enthält native Programmteile", d: "Bibliotheken für das Betriebssystem (.dll/.so) -- üblich etwa für Discord-Anbindung oder Grafik.", at: "natives/windows-x64/opus4j.dll" },
  { f: "modmenu-13.0.2.jar", mr: "Mod Menu", lv: "info",
    t: "Kann Programme starten", d: "Nutzt ProcessBuilder oder Runtime.exec -- oft nur, um einen Link im Browser zu öffnen.", at: "com.terraformersmc.modmenu.util.OsUtil" },
  { f: "crashreporter-discord-1.2.jar", lv: "warn",
    t: "Sendet an einen Webhook oder Bot", d: "Enthält „discord.com/api/webhooks“. Manche Mods melden so Fehler, Diebe ihre Beute.", at: "dev.crash.Reporter" },
  { f: "FreeCapes-1.21.4.jar", lv: "risk",
    t: "Greift auf Zugangsdaten zu und sendet ins Netz", d: "Liest Discord-Anmeldung, Minecraft-Launcher-Konten und hat einen Versandweg (discord.com/api/webhooks). Typisch für Konto-Diebe.", at: "a.b.c.Loader" },
  { f: "OptiFine_1.21.4_HD_U_J3.jar" },
];

function mockSecSha(f: string) { let h = 0; for (const c of f) h = (h * 31 + c.charCodeAt(0)) >>> 0; return h.toString(16).padStart(8, "0").repeat(5); }

function mockVerdict(m: MockFile) {
  const sha1 = mockSecSha(m.f);
  const findings = m.lv ? [{ level: m.lv, title: m.t!, detail: m.d!, at: m.at ?? null }] : [];
  const origin = m.mr ? { source: "modrinth", project_id: m.mr.toLowerCase().replace(/\W+/g, "-"), title: m.mr, icon_url: null } : null;
  const flagged = m.lv === "risk" || (m.lv === "warn" && !origin);
  return {
    sha1, filename: m.f, flagged, checked_at: new Date(Date.now() - 3_600_000).toISOString(),
    reason: SEC.key ? (origin ? "Von Modrinth bestätigt" : "VirusTotal kennt die Datei nicht") : origin ? "Von Modrinth bestätigt" : "Nicht geprüft (kein Schlüssel, kein ClamAV)",
    allowed: SEC.allowed.has(sha1), findings, origin,
    level: flagged ? "risk" : m.lv === "warn" ? "warn" : m.lv ?? "ok",
    origin_checked: true, external_checked: !!origin, external_flagged: false,
  };
}

function mockReport(instanceId: string) {
  const i = INSTANCES.find((x) => x.id === instanceId);
  const n = instanceId.charCodeAt(0) % 3;
  const files = SEC_FILES
    .filter((m, k) => (n === 0 ? true : n === 1 ? k < 7 || k === 7 : k < 6 || k === 9))
    .filter((m) => !SEC.quarantine.some((q) => q.instance_id === instanceId && q.filename === m.f))
    .map(mockVerdict);
  const checked_at = new Date().toISOString();
  SEC.scans = SEC.scans.filter((x) => x.instance_id !== instanceId);
  SEC.scans.push({ instance_id: instanceId, checked_at, files: files.length,
    risk: files.filter((f) => f.flagged && !f.allowed).length, warn: files.filter((f) => f.level === "warn").length,
    verified: files.filter((f) => f.origin).length });
  return { instance_id: instanceId, name: i?.name ?? instanceId, files, checked_at };
}

function mockSecStatus() {
  return {
    virustotal_configured: !!SEC.key, virustotal_key_hint: SEC.key ? `${SEC.key.slice(0, 4)}…${SEC.key.slice(-4)}` : null,
    clamav_available: SEC.clamav, defender_available: false, platform: "linux", mode: SEC.mode, auto_scan: SEC.auto, known_files: SEC_FILES.length,
    allowed: SEC.allowed.size, quarantined: SEC.quarantine.length, scans: [...SEC.scans],
  };
}

/* Je Inhaltstyp eigene Eintraege -- sonst zeigt jeder Reiter dasselbe,
   und genau das war der Fehler. */
/** Titel, Beschreibung, Autor, Modrinth-Kennung. */
type Entry = [string, string, string, string?];

const CATALOG: Record<ProjectType, Entry[]> = {
  mod: [
    ["Sodium", "Rendering-Engine mit deutlich höheren Bildraten", "jellysquid3", "sodium"],
    ["Iris Shaders", "Shaderpack-Unterstützung, verträgt sich mit Sodium", "coderbot", "iris"],
    ["Lithium", "Optimiert die Server-Tick-Schleife ohne Verhaltensänderung", "jellysquid3", "lithium"],
    ["FerriteCore", "Senkt den Speicherverbrauch der Blockzustände", "malte0811", "ferrite-core"],
    ["ModMenu", "Listet installierte Mods und öffnet ihre Einstellungen", "Prospector", "modmenu"],
    ["Cloth Config", "Gemeinsame Konfigurationsoberfläche für viele Mods", "shedaniel", "cloth-config"],
    ["JEI", "Zeigt Rezepte und Verwendungen zu jedem Gegenstand", "mezz", "jei"],
    ["Create", "Mechanische Bauteile, Wellen und Automatisierung", "simibubi", "create"],
    ["Distant Horizons", "Sichtweite weit über die Chunk-Grenze hinaus", "jeseibel", "distanthorizons"],
    ["Entity Culling", "Überspringt das Zeichnen verdeckter Entitäten", "tr7zw", "entityculling"],
    ["Xaeros Minimap", "Minikarte mit Wegpunkten und Höhlenansicht", "xaero96", "xaeros-minimap"],
    ["Mod Loading Screen", "Zeigt den Fortschritt beim Laden der Mods", "Prospector"],
  ],
  modpack: [
    ["Fabulously Optimized", "Vanilla-Gefühl, deutlich höhere Bildraten", "robotkoer"],
    ["Better MC", "Großes Abenteuerpaket mit Strukturen und Gegnern", "Luna Pixel"],
    ["Cobblemon Official", "Sammelmonster-Paket auf Fabric-Basis", "Cobblemon"],
    ["Create: Above and Beyond", "Fortschrittsbaum rund um Create", "simibubi"],
    ["Prominence II RPG", "Rollenspiel-Paket mit Klassen und Quests", "Hypnotic"],
    ["Vault Hunters 3rd", "Gewölbe-Läufe mit Fähigkeiten und Beute", "Iskall85"],
  ],
  resourcepack: [
    ["Faithful 32x", "Vanilla-Optik in doppelter Auflösung", "Faithful Team"],
    ["Bare Bones", "Flächige Texturen ohne Rauschen", "RobotPants"],
    ["Stay True", "Bleibt nah am Original, wirkt nur weicher", "TBurn"],
    ["Mizunos 16 Craft", "Ruhige, japanisch anmutende Bauoptik", "Mizuno"],
    ["Motschens Better Leaves", "Laub als volle Büschel statt flacher Flächen", "Motschen"],
    ["Fresh Animations", "Belebte Bewegungsabläufe für alle Kreaturen", "FreshLX"],
  ],
  shader: [
    ["Complementary Reimagined", "Ausgewogen, läuft auch auf schwacher Grafik", "EminGT"],
    ["BSL Shaders", "Weiches Licht, kräftige Farben", "CaptTatsu"],
    ["Sildurs Vibrant", "Viele Stufen von sparsam bis üppig", "Sildur"],
    ["Rethinking Voxels", "Voxelbasierte Beleuchtung mit echten Schatten", "gri573"],
    ["Photon", "Kräftige Himmel und glaubwürdiger Dunst", "SixthSurge"],
    ["MakeUp Ultra Fast", "Auf Bildrate getrimmt, kaum Einbußen", "Rutherin"],
  ],
  datapack: [
    ["Terralith", "Über hundert neue Biome ohne Mod", "Stardust Labs"],
    ["Incendium", "Überarbeitetes Nether mit neuen Bauwerken", "Stardust Labs"],
    ["Nullscape", "Weitläufiges, ruhigeres Ende", "Stardust Labs"],
    ["Vanilla Tweaks", "Viele kleine Verbesserungen zum Zusammenstellen", "Vanilla Tweaks"],
    ["Double Shulker Shells", "Schulker lassen zwei Schalen fallen", "Vanilla Tweaks"],
  ],
};

/* Die Vorschau fragt die echte Modrinth-API ab -- oeffentlich, ohne
   Schluessel, und genau der Weg, den das Rust-Backend spaeter nimmt.
   Damit zeigt die Oberflaeche echte Projektsymbole, Beschreibungen und
   Downloadzahlen statt erfundener Platzhalter. Faellt das Netz aus,
   uebernimmt der eingebaute Katalog, damit die Gestaltungsarbeit
   offline weitergeht. */

const MODRINTH = "https://api.modrinth.com/v2";

interface Hit {
  project_id: string; slug: string; title: string; description: string;
  author: string; downloads: number; follows: number;
  icon_url: string | null; categories: string[]; project_type: string;
  versions: string[]; date_modified: string; license: string | null;
  client_side: string; server_side: string;
}

const LOADER_CATEGORIES = new Set(["fabric", "forge", "neoforge", "quilt"]);

function fromHit(h: Hit): SearchResult {
  return {
    provider: "modrinth",
    project_id: h.project_id,
    slug: h.slug,
    title: h.title,
    description: h.description,
    author: h.author,
    downloads: h.downloads,
    follows: h.follows,
    icon_url: h.icon_url || null,
    /* Modrinth mischt Loader unter die Kategorien -- hier wieder trennen. */
    categories: h.categories.filter((c) => !LOADER_CATEGORIES.has(c)),
    project_type: (h.project_type as ProjectType) ?? "mod",
    loaders: h.categories.filter((c) => LOADER_CATEGORIES.has(c)) as SearchResult["loaders"],
    game_versions: h.versions,
    updated_at: h.date_modified,
    license: h.license,
    client_side: h.client_side as SearchResult["client_side"],
    server_side: h.server_side as SearchResult["server_side"],
  };
}

async function searchModrinth(
  query: string, page: number, type: ProjectType,
  gameVersion: string | null, loader: string | null,
  categories: string[] = [],
): Promise<{ results: SearchResult[]; total: number } | null> {
  const facets: string[][] = [[`project_type:${type}`]];
  if (gameVersion) facets.push([`versions:${gameVersion}`]);
  /* Vanilla und der BuildMC-Client sind keine Modrinth-Loader. */
  if (loader && LOADER_CATEGORIES.has(loader)) facets.push([`categories:${loader}`]);
  /* Kategorien als eigene Gruppe: innerhalb ODER, zwischen den Gruppen UND.
     Entscheidend für brauchbare Treffer -- „optimization" als Volltext
     findet nur Mods mit dem Wort im Namen, als Kategorie die echten. */
  if (categories.length) facets.push(categories.map((c) => `categories:${c}`));

  /* Ohne Suchwort nach Beliebtheit ordnen. */
  const index = query.trim() ? "" : "&index=downloads";
  const url = `${MODRINTH}/search?query=${encodeURIComponent(query)}`
            + `&limit=20&offset=${page * 20}${index}`
            + `&facets=${encodeURIComponent(JSON.stringify(facets))}`;

  try {
    const res = await fetch(url, { headers: { Accept: "application/json" } });
    if (!res.ok) return null;
    const data = await res.json() as { hits: Hit[]; total_hits: number };
    return { results: data.hits.map(fromHit), total: data.total_hits };
  } catch {
    return null;                      // offline: der Katalog uebernimmt
  }
}

/** Ersatz ohne Netz. */
function fallbackResults(query: string, page: number, type: ProjectType): SearchResult[] {
  const q = query.trim().toLowerCase();
  return (CATALOG[type] ?? [])
    .filter(([n, d]) => !q || n.toLowerCase().includes(q) || d.toLowerCase().includes(q))
    .slice(page * 10, page * 10 + 10)
    .map(([title, description, author], i) => ({
      provider: i % 3 === 2 ? "curseforge" : "modrinth",
      project_id: `p-${title.toLowerCase().replace(/\W+/g, "-")}`,
      slug: title.toLowerCase().replace(/\W+/g, "-"),
      title, description, author,
      downloads: 1_200_000 - i * 87_000,
      follows: 42_000 - i * 2_900,
      icon_url: null,
      categories: ["optimization", "utility"].slice(0, (i % 2) + 1),
      project_type: type,
      loaders: ["fabric", "quilt"],
      game_versions: ["1.21.4", "1.21.11"],
      updated_at: "2026-09-20T12:00:00Z",
      license: "LGPL-3.0",
      client_side: "required",
      server_side: i % 2 ? "optional" : "unsupported",
    }));
}

/* Modrinth beantwortet mehrere Kennungen in einem Aufruf. Ein Aufruf je
   Mod waere bei 96 Eintraegen ein Sturm von Anfragen -- und die Liste
   soll sofort stehen, nicht nach und nach aufploppen. */
const iconCache = new Map<string, string | null>();

async function loadIcons(slugs: string[]): Promise<void> {
  const missing = slugs.filter((s) => s && !iconCache.has(s));
  if (!missing.length) return;
  try {
    const ids = encodeURIComponent(JSON.stringify(missing));
    const res = await fetch(`${MODRINTH}/projects?ids=${ids}`);
    if (!res.ok) throw new Error(String(res.status));
    for (const p of await res.json() as { slug: string; icon_url: string | null }[]) {
      iconCache.set(p.slug, p.icon_url || null);
    }
  } catch {
    /* Offline: die Eintraege bekommen das erzeugte Ersatzbild. */
  }
  // Auch Fehlschlaege merken, damit nicht bei jedem Aufruf erneut gefragt wird.
  for (const s of missing) if (!iconCache.has(s)) iconCache.set(s, null);
}

function installed(n: number): InstalledMod[] {
  return CATALOG.mod.slice(0, n).map(([name, , , slug], i) => ({
    filename: `${name.toLowerCase().replace(/\W+/g, "-")}-1.4.${i}.jar`,
    name, version: `1.4.${i}`,
    enabled: i !== 3,
    provider: i % 3 === 2 ? "curseforge" : "modrinth",
    project_id: slug ?? `p-${i}`, version_id: `v-${i}`,
    icon_url: slug ? iconCache.get(slug) ?? null : null,
    update_available: i === 1 || i === 5 ? `1.5.${i}` : null,
    depends_on: i === 1 ? ["sodium-1.4.0.jar"] : [],
    size_bytes: 420_000 + i * 81_000,
  }));
}

const CONFIG: Config = {
  theme: "dark", accent_color: "#7c5cff", background_shade: 8,
  min_ram: 2048, max_ram: 6144, java_path: "", use_zgc: true,
  concurrent_downloads: 8, verify_sha1: true, close_on_launch: false,
  auto_update: true, skipped_update_version: null, discord_rpc: true, background_mode: false, start_with_system: false, desktop_notifications: true,
  player_profile: false, setup_done: false, profile_hint_at: null, profile_hint_never: false,
  performance_mode: false, high_process_priority: false,
  easter_eggs_enabled: true, easter_egg_frequency: 3,
  ai_reasoning: true, ai_tools: true,
  language: "de", auto_snapshot: true, snapshot_keep: 5, auto_world_backup: false, world_backup_keep: 3,
  mod_update_check: true, curseforge_enabled: true, telemetry_overlay: true,
};

/* Ein Querschnitt durch alle sieben Kanaele, damit die Filter und die
   Warnhinweise fuer instabile Versionen unter echten Ids gepruefbar sind. */
const RAW: [string, ManifestType, string, boolean, number][] = [
  ["26.2-rc1",             "snapshot",  "2026-09-22", false, 25],
  ["26.2-pre3",            "snapshot",  "2026-09-15", false, 25],
  ["26w38a",               "snapshot",  "2026-09-17", false, 25],
  ["26.1.2",               "release",   "2026-08-01", true,  25],
  ["26.1.1",               "release",   "2026-07-18", false, 25],
  ["26.1",                 "release",   "2026-07-02", false, 25],
  ["22w13oneblockatatime", "snapshot",  "2026-04-01", false, 21],
  ["1.21.11",              "release",   "2026-06-12", true,  21],
  ["1.21.4",               "release",   "2025-12-03", true,  21],
  ["1.21.4-rc1",           "snapshot",  "2025-11-28", false, 21],
  ["1.21.4-pre1",          "snapshot",  "2025-11-20", false, 21],
  ["1.21.1",               "release",   "2025-08-08", true,  21],
  ["23w13a_or_b",          "snapshot",  "2023-04-01", false, 17],
  ["1.20.1",               "release",   "2023-06-12", false, 17],
  ["20w14infinite",        "snapshot",  "2020-04-01", false, 8],
  ["1.16.5",               "release",   "2021-01-15", true,  8],
  ["1.RV-Pre1",            "snapshot",  "2016-04-01", false, 8],
  ["15w14a",               "snapshot",  "2015-04-01", false, 8],
  ["1.8.9",                "release",   "2015-12-09", false, 8],
  ["b1.7.3",               "old_beta",  "2011-07-08", false, 8],
  ["b1.5_01",              "old_beta",  "2011-04-19", false, 8],
  ["a1.2.6",               "old_alpha", "2011-01-13", false, 8],
  ["inf-20100618",         "old_alpha", "2010-06-18", false, 8],
];

const MANIFEST: VersionEntry[] = RAW.map(([id, kind, released_at, installed, java_major]) =>
  withChannel({
    id, kind, released_at, installed, java_major,
    available_loaders: kind === "release" && java_major >= 17
      ? ["vanilla", "buildmc", "fabric", "neoforge", "quilt"]
      : kind === "release" ? ["vanilla", "buildmc", "fabric", "forge"]
      : ["vanilla"],
  }),
);

const LOG_LINES: string[] = [
  "[21:40:58] [main/INFO]: Loading Minecraft 1.16.5 with Fabric Loader 0.19.5",
  "[21:40:59] [main/INFO]: Loading 96 mods:",
  "[21:41:02] [Render thread/INFO]: Setting user: Jona",
  "[21:41:04] [Render thread/WARN]: Unable to resolve texture reference: buildmc:wings",
  "[21:41:07] [Render thread/INFO]: OpenAL initialized on device Lautsprecher",
  "[21:41:11] [Render thread/ERROR]: Mixin apply for mod entity-culling failed",
  "[21:41:12] [Render thread/ERROR]: java.lang.NoSuchMethodError: net.minecraft.class_310.method_1551()",
  "[21:41:12] [Render thread/ERROR]: \tat tr7zw.entityculling.EntityCullingMod.onInit(EntityCullingMod.java:84)",
  "[21:41:12] [Render thread/ERROR]: \tat net.fabricmc.loader.impl.FabricLoaderImpl.invokeEntrypoints",
  "[21:41:12] [main/ERROR]: Minecraft wurde mit Code 1 beendet",
];

const DIAGNOSIS = {
  cause: "Mod passt nicht zur Minecraft-Version",
  explanation:
    "Entity Culling ruft eine Methode auf, die es in 1.16.5 nicht gibt. " +
    "Die installierte Fassung wurde für eine neuere Minecraft-Version gebaut. " +
    "Fabric lädt die Mod trotzdem, der Fehler fällt erst beim Zugriff auf.",
  suggestions: [
    "Entity Culling auf eine für 1.16.5 gebaute Fassung wechseln",
    "Die Mod vorübergehend abschalten und erneut starten",
    "Prüfen, ob weitere Mods für eine andere Version installiert sind",
  ],
  culprit_mod: "entity-culling",
};

/* Der Fragebogen, wie ihn das Backend liefert. */
const ASSIST_QUESTIONS: any[] = [
  { id: "version", prompt: "Welche Minecraft-Version?",
    why: "Bestimmt, welche Mods es überhaupt gibt.", multi: false,
    options: ["1.21.11", "1.21.4", "1.21.1", "1.16.5"].map((v, i) => ({
      id: v, label: v, detail: i === 0 ? "Neueste Ausgabe" : "", queries: [], project_type: null })) },
  { id: "loader", prompt: "Welcher Mod-Loader?",
    why: "Mods sind zwischen Loadern nicht austauschbar.", multi: false,
    options: [
      { id: "fabric", label: "Fabric", detail: "Die größte Auswahl an Mods, schlank und schnell aktuell.", queries: [], project_type: null },
      { id: "quilt", label: "Quilt", detail: "Abspaltung von Fabric, verträgt sich mit den meisten Fabric-Mods.", queries: [], project_type: null },
      { id: "vanilla", label: "Keiner", detail: "Reines Minecraft ohne Mods. Dann entfallen die Modfragen.", queries: [], project_type: null },
    ] },
  { id: "ziel", prompt: "Worum soll es in dieser Instanz gehen?",
    why: "Bestimmt, wonach gesucht wird. Mehreres ist möglich.", multi: true,
    options: [
      { id: "vanilla_plus", label: "Vanilla, nur besser", detail: "Spielgefühl bleibt, nur Bildrate und Bedienung werden besser.", queries: ["performance"], project_type: null },
      { id: "technik", label: "Technik und Automatisierung", detail: "Maschinen, Fließbänder, Energie.", queries: ["automation"], project_type: null },
      { id: "abenteuer", label: "Abenteuer und Erkundung", detail: "Neue Biome, Strukturen, Gegner, Aufgaben.", queries: ["adventure"], project_type: null },
      { id: "bauen", label: "Bauen und Gestalten", detail: "Mehr Blöcke, Formen und Werkzeuge zum Bauen.", queries: ["building"], project_type: null },
      { id: "magie", label: "Magie", detail: "Zauber, Rituale, Verzauberungen.", queries: ["magic"], project_type: null },
    ] },
  { id: "geraet", prompt: "Wie stark ist dein Rechner?",
    why: "Entscheidet über Sichtweite, Partikel und die Mod-Auswahl.", multi: false,
    options: [
      { id: "schwach", label: "Eher schwach", detail: "Ältere Grafik, wenig Arbeitsspeicher. Jede Bildrate zählt.", queries: [], project_type: null },
      { id: "mittel", label: "Durchschnittlich", detail: "Läuft normal, soll aber flüssig bleiben.", queries: [], project_type: null },
      { id: "stark", label: "Kräftig", detail: "Genug Reserven, Optik darf kosten.", queries: [], project_type: null },
    ] },
  { id: "optik", prompt: "Soll die Optik verändert werden?",
    why: "Shader und Texturen kosten spürbar Leistung.", multi: true,
    options: [
      { id: "shader", label: "Shader", detail: "Licht, Schatten, Wasserspiegelungen. Kostet am meisten.", queries: ["shaders"], project_type: "shader" },
      { id: "texturen", label: "Andere Texturen", detail: "Ein Resourcepack statt der Vanilla-Optik.", queries: ["faithful"], project_type: "resourcepack" },
      { id: "keine", label: "Nichts davon", detail: "Vanilla-Optik behalten.", queries: [], project_type: null },
    ] },
  { id: "komfort", prompt: "Welche Bequemlichkeiten willst du?",
    why: "Kleine Mods, die den Alltag angenehmer machen.", multi: true,
    options: [
      { id: "karte", label: "Minikarte und Wegpunkte", detail: "Orientierung ohne ständiges F3.", queries: ["minimap"], project_type: null },
      { id: "rezepte", label: "Rezepte nachschlagen", detail: "Zeigt, wie sich etwas herstellen lässt.", queries: ["recipe viewer"], project_type: null },
      { id: "inventar", label: "Inventar sortieren", detail: "Sortieren und Verschieben mit weniger Klicks.", queries: ["inventory management"], project_type: null },
      { id: "keine_extras", label: "Nichts davon", detail: "", queries: [], project_type: null },
    ] },
  { id: "server", prompt: "Willst du auf fremden Servern spielen?",
    why: "Manche Mods gelten dort als unerlaubt.", multi: false,
    options: [
      { id: "ja", label: "Ja, auch auf öffentlichen Servern", detail: "Du bekommst einen Hinweis, welche Mod-Arten dort häufig unerwünscht sind. Geprüft wird das nicht.", queries: [], project_type: null },
      { id: "nein", label: "Nur allein oder mit Freunden", detail: "Keine Einschränkung.", queries: [], project_type: null },
    ] },
  { id: "ram", prompt: "Wie viel Arbeitsspeicher soll die Instanz bekommen?",
    why: "Dein Rechner hat 32 GB. Mehr als die Hälfte zu geben bringt selten etwas.", multi: false,
    options: [
      { id: "2048", label: "2 GB — Vanilla und wenige Mods", detail: "", queries: [], project_type: null },
      { id: "4096", label: "4 GB — die übliche Wahl", detail: "", queries: [], project_type: null },
      { id: "6144", label: "6 GB — viele Mods oder große Sichtweite", detail: "", queries: [], project_type: null },
      { id: "8192", label: "8 GB — große Modpakete", detail: "", queries: [], project_type: null },
    ] },
];

let ASSIST: any = null;

let AI_STATE = {
  configured: false,
  key_hint: null as string | null,
  model: "mistral-medium-latest",
  from_env: false,
  rejected: [] as string[],
};

let RUNNING: RunningInstance[] = [
  { instance_id: "0c205d46", pid: 48211, started_at: new Date(Date.now() - 1_920_000).toISOString() },
];

let BEDROCK_INSTANCES = [
  { id: "bed-01", name: "Survival", version_dir_name: "1.21.50.07",
    created_at: "2026-08-01T10:00:00Z", last_played: "2026-09-26T20:00:00Z",
    play_seconds: 42_000, launch_count: 12 },
];
let BEDROCK_RUNNING: { instance_id: string; pid: number; started_at: string }[] = [];
const BEDROCK_VERSIONS = [{ dir_name: "1.21.50.07" }, { dir_name: "1.21.44.01" }];

/* --------------------------------------------------------------------- */

/* Grobe Nachbildung von assistant/understand.rs -- reicht, um die
   Oberfläche im Browser zu prüfen. */
const MOCK_WORDS: [string, string, string[]][] = [
  ["ziel", "technik", ["technik", "automatis", "create"]],
  ["ziel", "abenteuer", ["abenteuer", "erkund", "dungeon"]],
  ["ziel", "magie", ["magie", "zauber"]],
  ["ziel", "bauen", ["bauen", "deko"]],
  ["geraet", "schwach", ["schwach", "lagt", "alter laptop", "kartoffel"]],
  ["geraet", "stark", ["gaming pc", "rtx"]],
  ["komfort", "karte", ["minikarte", "minimap", "karte"]],
  ["optik", "shader", ["shader"]],
  ["server", "freunde", ["freund", "kumpel", "zusammen"]],
  ["server", "nein", ["allein", "solo"]],
];
function mockUnderstand(goal: string) {
  const t = goal.toLowerCase().replace(/ä/g, "ae").replace(/ö/g, "oe").replace(/ü/g, "ue");
  const found = new Map<string, { options: string[]; because: string[] }>();
  for (const [q, o, words] of MOCK_WORDS) {
    for (const w of words) {
      const i = t.indexOf(w);
      if (i < 0) continue;
      const before = t.slice(Math.max(0, i - 12), i);
      const neg = /\b(kein\w*|ohne|nicht)\s+$/.test(before)
        || new RegExp(w + "\\w*\\s+brauch\\w*\\s+ich\\s+nicht").test(t);
      const e = found.get(q) ?? { options: [], because: [] };
      if (neg) {
        if (q === "optik" && !e.options.length) found.set(q, { options: ["keine"], because: ["kein " + w] });
        break;
      }
      if (!e.options.includes(o)) e.options.push(o);
      e.because.push(w);
      found.set(q, e);
      break;
    }
  }
  const version = t.match(/\b(1\.\d{1,2}(\.\d{1,2})?|2\d\.\d)\b/)?.[0] ?? null;
  return {
    inferred: [...found].map(([question, v]) => ({ question, options: v.options, labels: v.options, because: v.because.join(", "), learned: false })),
    version,
    notes: /\bforge\b/.test(t) ? ["Forge und NeoForge legt der Assistent nicht an — er schlägt Fabric vor."] : [],
  };
}

const MOCK_IMPORTED: string[] = [];

const handlers: Record<string, (a: any) => unknown> = {
  get_accounts: () => ACCOUNTS,
  list_instances: () => INSTANCES,
  list_trashed_instances: () => [],
  get_config: () => CONFIG,
  save_config: ({ config }: { config: Config }) => { Object.assign(CONFIG, config); return undefined; },
  get_running_instances: () => RUNNING,

  export_for_modrinth: () => "/home/user/Downloads/Instanz.mrpack",
  launch_in_official_launcher: () => "Das Profil liegt im Minecraft-Launcher bereit. Dort auf „Spielen“ drücken.",
  launch_instance: ({ instanceId }: { instanceId: string }) => {
    if (!RUNNING.some((r) => r.instance_id === instanceId)) {
      RUNNING = [...RUNNING, {
        instance_id: instanceId,
        pid: 40000 + Math.floor(Math.random() * 9999),
        started_at: new Date().toISOString(),
      }];
    }
    return undefined;
  },

  stop_instance: ({ instanceId }: { instanceId: string }) => {
    RUNNING = RUNNING.filter((r) => r.instance_id !== instanceId);
    return undefined;
  },

  bedrock_status: () => ({
    platform_supported: true,
    client_found: true,
    client_path: "/usr/bin/mcpelauncher-client",
    ui_found: true,
    ui_path: "/usr/bin/mcpelauncher-ui-qt",
    google_account_linked: true,
    available_versions: BEDROCK_VERSIONS.length,
  }),
  bedrock_open_ui: () => undefined,
  rust_status: ({ variant }: { variant: "horizon" | "bhh" }) => ({
    variant, jdk_found: true, bundled: true, source_found: false, source_revision: "", cargo_found: false,
    built: true, outdated: false, horizon_version: "0.9.2", launch_api: "1", prepared: true,
    microsoft_account: true, account_name: "JUWAN2011", minecraft_version: "26.3", building: false, preparing: false,
  }),
  horizon_list_mods: () => H_MODS.map((m) => ({ ...m })),
  horizon_set_mod: ({ modId, enabled }: { modId: string; enabled: boolean }) => {
    const m = H_MODS.find((x) => x.id === modId);
    if (m) m.enabled = enabled;
  },
  horizon_pick_mods: () => [],
  horizon_remove_mod: ({ file }: { file: string }) => {
    const i = H_MODS.findIndex((x) => x.file === file);
    if (i >= 0) H_MODS.splice(i, 1);
  },
  horizon_open_mods_dir: () => undefined,
  rust_list_instances: ({ variant }: { variant: "horizon" | "bhh" }) => variant === "horizon"
    ? [{ id: "h1", name: "Horizon Survival", created_at: "2026-11-20T18:00:00Z", last_played: "2026-11-28T21:10:00Z",
         play_seconds: 14_400, launch_count: 9, quick_server: "", quick_world: "", fullscreen: false, variant: "horizon", jvm_heap_mb: 0 }]
    : [{ id: "b1", name: "Hybrid-Test", created_at: "2026-11-12T18:00:00Z", last_played: "2026-11-14T20:00:00Z",
         play_seconds: 1_800, launch_count: 2, quick_server: "", quick_world: "", fullscreen: false, variant: "bhh", jvm_heap_mb: 2048 }],
  rust_running: () => [],
  bedrock_list_versions: () => BEDROCK_VERSIONS,
  bedrock_list_instances: () => BEDROCK_INSTANCES,
  bedrock_create_instance: ({ name, versionDirName }: { name: string; versionDirName: string }) => {
    const created = {
      id: `bed-${Math.random().toString(36).slice(2, 8)}`,
      name, version_dir_name: versionDirName,
      created_at: new Date().toISOString(), last_played: "",
      play_seconds: 0, launch_count: 0,
    };
    BEDROCK_INSTANCES = [...BEDROCK_INSTANCES, created];
    return created;
  },
  bedrock_start: ({ instanceId }: { instanceId: string }) => {
    if (!BEDROCK_RUNNING.some((r) => r.instance_id === instanceId)) {
      BEDROCK_RUNNING = [...BEDROCK_RUNNING, {
        instance_id: instanceId,
        pid: 50000 + Math.floor(Math.random() * 9999),
        started_at: new Date().toISOString(),
      }];
    }
    return { instance_id: instanceId, pid: 50000, started_at: new Date().toISOString() };
  },
  bedrock_stop: ({ instanceId }: { instanceId: string }) => {
    BEDROCK_RUNNING = BEDROCK_RUNNING.filter((r) => r.instance_id !== instanceId);
    return undefined;
  },
  bedrock_running: () => BEDROCK_RUNNING,

  list_servers: () => SERVERS,
  server_overview: (): ServerOverview => {
    const saved = SERVERS.map(mockKnown);
    const suggested = ["cousinsmp.de", "hugosmp.net", "jona.swiftservers.org"]
      .filter((a) => !SERVERS.some((s) => s.address === a))
      .map((a) => mockKnown({ name: a, address: a }));
    return { saved, suggested, learned: true };
  },
  ping_server: ({ address }: { address: string }): ServerStatus => {
    const m = MOCK_STATUS[address];
    if (!m) return { online: false, players_online: 0, players_max: 0, version: "", motd: "", latency_ms: 0, players: [], favicon: null };
    const { ms, ...rest } = m;
    return { ...rest, latency_ms: Math.round(ms * (0.8 + Math.random() * 0.5)) };
  },
  save_server: ({ name, address }: { name: string; address: string }): SavedServer => {
    const s = { id: `s${Date.now()}`, name: name.trim() || address, address, favorite: false, instance_id: null };
    SERVERS.push(s);
    return s;
  },
  delete_server: ({ id }: { id: string }) => {
    const i = SERVERS.findIndex((s) => s.id === id);
    if (i >= 0) SERVERS.splice(i, 1);
  },
  update_server: ({ id, instanceId, favorite }: { id: string; instanceId?: string; favorite?: boolean }) => {
    const s = SERVERS.find((x) => x.id === id);
    if (!s) throw new Error("Server nicht gefunden");
    if (instanceId !== undefined) s.instance_id = instanceId || null;
    if (favorite !== undefined) s.favorite = favorite;
  },
  get_system_memory: () => 32 * 1024,
  discord_available: () => true,
  autostart_available: () => true,
  list_mod_groups: () => ({ ...MOD_GROUPS }),
  set_mod_group: ({ key, group }: { key: string; group: string }) => {
    if (group.trim()) MOD_GROUPS[key] = group.trim(); else delete MOD_GROUPS[key];
    return { ...MOD_GROUPS };
  },
  blocked_files: () => [
    { title: "OptiFine", filename: "OptiFine_1.20.1_HD_U_I6.jar", sha1: null, size: 0,
      page_url: "https://www.curseforge.com/minecraft/mc-mods/optifine/download/1" },
  ],
  collect_blocked_files: () => ({ added: [], remaining: [
    { title: "OptiFine", filename: "OptiFine_1.20.1_HD_U_I6.jar", sha1: null, size: 0,
      page_url: "https://www.curseforge.com/minecraft/mc-mods/optifine/download/1" },
  ] }),

  list_instance_mods: async ({ instanceId }: { instanceId: string }) => {
    const n = INSTANCES.find((i) => i.id === instanceId)?.mods.length ?? 0;
    await loadIcons(CATALOG.mod.slice(0, n).map(([, , , slug]) => slug ?? ""));
    return installed(n);
  },

  search_mods: async ({ query, page, projectType, gameVersion, loader }: {
    query: string; page: number; projectType: ProjectType;
    gameVersion: string | null; loader: string | null;
  }) => {
    const type = projectType ?? "mod";
    const live = await searchModrinth(query ?? "", page ?? 0, type, gameVersion, loader);
    if (live) return live;
    return { results: fallbackResults(query ?? "", page ?? 0, type),
             total: (CATALOG[type] ?? []).length };
  },

  get_mod_versions: (): ModVersion[] => [{
    version_id: "v-1", provider: "modrinth", name: "Sodium 0.6.9",
    version_number: "0.6.9", changelog: "Behebt Flackern bei aktivem Nebel.",
    release_type: "release", downloads: 880_000, published_at: "2026-09-18T00:00:00Z",
    game_versions: ["1.21.4"], loaders: ["fabric"], filename: "sodium-0.6.9.jar",
    size_bytes: 912_000, sha1: null, dependencies: [],
  }, {
    version_id: "v-0", provider: "modrinth", name: "Sodium 0.6.8-beta",
    version_number: "0.6.8-beta", changelog: null,
    release_type: "beta", downloads: 120_000, published_at: "2026-08-30T00:00:00Z",
    game_versions: ["1.21.3", "1.21.4"], loaders: ["fabric"], filename: "sodium-0.6.8.jar",
    size_bytes: 905_000, sha1: null, dependencies: [],
  }],

  pick_modpack_file: () => null,

  get_versions: (): VersionEntry[] => MANIFEST,

  detect_java: (): JavaInfo[] => [
    { path: "/usr/lib/jvm/java-21", version: "21.0.5", major: 21,
      vendor: "Temurin", arch: "x86_64", is_bundled: false },
  ],

  get_telemetry: ({ instanceId }: { instanceId: string }): Telemetry => ({
    instance_id: instanceId,
    rss_bytes: 4_180_000_000 + Math.random() * 3e8,
    max_bytes: 6_442_450_944,
    cpu_percent: 28 + Math.random() * 22,
    uptime_seconds: 1_920,
  }),

  list_snapshots: ({ instanceId }: { instanceId: string }): Snapshot[] => [
    { id: "snap-1", instance_id: instanceId, label: "Vor dem Mod-Update",
      created_at: "2026-09-26T20:14:00Z", size_bytes: 284_000_000,
      includes_worlds: true, automatic: true },
  ],

  get_launch_log: () => LOG_LINES,

  list_crash_reports: ({ instanceId }: { instanceId: string }) => [{
    instance_id: instanceId,
    occurred_at: "2026-09-26T21:41:12Z",
    exit_code: 1,
    signature: "java.lang.NoSuchMethodError: net.minecraft.class_310.method_1551()",
    diagnosis: DIAGNOSIS,
    log_excerpt: LOG_LINES.slice(-6).join("\n"),
  }],

  /* ---- Assistent ---- */
  assistant_start: ({ goal }: { goal: string }) => {
    ASSIST = {
      id: "sess-1",
      goal: goal ?? "",
      step: "answer",
      questions: ASSIST_QUESTIONS,
      answers: {},
      candidates: [],
      selected: [],
      plan: null,
      source: AI_STATE.configured ? "modell" : "katalog",
      created_at: new Date().toISOString(),
      notes: AI_STATE.configured
        ? ["Verstanden als: eine Instanz für Technik und Automatisierung."]
        : [],
      assumed: {},
    };
    const u = mockUnderstand(goal ?? "");
    for (const i of u.inferred) {
      if (!ASSIST.questions.some((q: any) => q.id === i.question)) continue;
      ASSIST.answers[i.question] = i.options;
      ASSIST.assumed![i.question] = `„${i.because}“`;
    }
    if (u.version && ASSIST.questions[0]?.options.some((o: any) => o.id === u.version)) {
      ASSIST.answers.version = [u.version];
      ASSIST.assumed!.version = `„${u.version}“ stand in deiner Beschreibung`;
    }
    const open = ASSIST.questions.filter((q: any) => !ASSIST!.answers[q.id]).length;
    ASSIST.notes.unshift(u.inferred.length
      ? `Alles klar: ${u.inferred.map((i) => i.options.join(" + ")).join(", ")}. Dazu noch ${open} kurze Fragen.`
      : `Verstanden. Damit es passt, frage ich ein paar Dinge nach. Dazu noch ${open} kurze Fragen.`);
    return ASSIST;
  },
  assistant_understand: ({ goal }: { goal: string }) => mockUnderstand(goal ?? ""),
  assistant_reopen: ({ questionId }: { questionId: string }) => {
    if (!ASSIST) throw new Error("keine Sitzung");
    const answers = { ...ASSIST.answers }; delete answers[questionId];
    const assumed = { ...(ASSIST.assumed ?? {}) }; delete assumed[questionId];
    ASSIST = { ...ASSIST, answers, assumed, step: "answer", candidates: [], searched: false, selected: [], plan: null };
    return ASSIST;
  },
  assistant_back: () => {
    if (!ASSIST) throw new Error("keine Sitzung");
    if (ASSIST.step === "review") { ASSIST = { ...ASSIST, step: "choose", plan: null }; return ASSIST; }
    const qs = ASSIST.questions;
    const openAt = qs.findIndex((q: any) => !ASSIST!.answers[q.id]);
    const prev = qs.slice(0, openAt < 0 ? qs.length : openAt).reverse().find((q: any) => ASSIST!.answers[q.id]);
    if (!prev) throw new Error("Das ist schon die erste Frage");
    return handlers.assistant_reopen!({ questionId: prev.id });
  },
  player_profile: () => (CONFIG.player_profile ? {
    enabled: true, hours: 243.3, enough: true, headline: "Kämpfer mit Hang zum PvP",
    server_hours: 243.3, imported: [...MOCK_IMPORTED], import_hint: MOCK_IMPORTED.length === 0,
    live: { minutes: 37, server: "cousinsmp.de", advancements: 1, deaths: 0, pvp_kills: 3 },
    traits: [
      { id: "entdecker", label: "Entdecker", score: 0.92, detail: "7.400 m pro Stunde unterwegs" },
      { id: "baumeister", label: "Baumeister", score: 0.61, detail: "etwa 730 gesetzte Blöcke pro Stunde" },
      { id: "bergarbeiter", label: "Bergarbeiter", score: 0.38, detail: "570 abgebaute Blöcke pro Stunde" },
      { id: "kaempfer", label: "Kämpfer", score: 0.22, detail: "13 besiegte Kreaturen pro Stunde" },
      { id: "tueftler", label: "Tüftler", score: 0.18, detail: "72 hergestellte Gegenstände pro Stunde" },
      { id: "draufgaenger", label: "Draufgänger", score: 0.1, detail: "0,3 Tode pro Stunde" },
    ],
    facts: [
      { label: "Gespielt", value: "56 h" }, { label: "Strecke", value: "417 km" },
      { label: "Besiegt", value: "733" }, { label: "Abgebaut", value: "32.150" }, { label: "Tode", value: "17" },
      { label: "Auf Servern", value: "243 h" }, { label: "Lieblingsserver", value: "cousinsmp.de (208 h)" },
      { label: "Spieler besiegt", value: "299" },
    ],
    suggestions: [
      { title: "Weltkarte und Wegpunkte", detail: "Du legst große Strecken zurück — eine Weltkarte merkt sich alles Erkundete.", query: "world map" },
      { title: "Bauwerkzeuge", detail: "Du baust viel. Werkzeuge zum Füllen, Spiegeln und Kopieren sparen Stunden.", query: "building tools" },
    ],
    recent_advancements: ["Stone Age", "Getting an Upgrade", "Hot Stuff"],
  } : { enabled: false, hours: 0, enough: false, headline: "", traits: [], facts: [], suggestions: [],
          recent_advancements: [], server_hours: 0, imported: [], import_hint: false, live: null }),
  player_profile_forget: () => { MOCK_IMPORTED.length = 0; },
  player_profile_import: () => { for (const l of ["nova", "farmwelt"]) if (!MOCK_IMPORTED.includes(l)) MOCK_IMPORTED.push(l); return ["nova", "farmwelt"]; },
  player_profile_unimport: ({ label }: { label: string }) => { const i = MOCK_IMPORTED.indexOf(label); if (i >= 0) MOCK_IMPORTED.splice(i, 1); },
  assistant_load: () => ASSIST,
  assistant_open_sessions: () => (ASSIST && ASSIST.step !== "done" ? [ASSIST] : []),
  assistant_discard: () => { ASSIST = null; return undefined; },

  assistant_answer: ({ questionId, choices }: { questionId: string; choices: string[] }) => {
    if (!ASSIST) throw new Error("keine Sitzung");
    ASSIST = { ...ASSIST, answers: { ...ASSIST.answers, [questionId]: choices } };
    const gilt = (q: any) => !(ASSIST!.answers.loader?.includes("vanilla")
                               && ["ziel", "komfort"].includes(q.id));
    const offen = ASSIST.questions.filter(gilt).some((q: any) => !ASSIST!.answers[q.id]);
    if (!offen) ASSIST = { ...ASSIST, step: "choose" };
    return ASSIST;
  },

  assistant_candidates: async () => {
    if (!ASSIST) throw new Error("keine Sitzung");
    const version = ASSIST.answers.version?.[0] ?? "1.21.4";
    const loader = ASSIST.answers.loader?.[0] ?? "fabric";

    /* Aus den Antworten die Kategorien ableiten -- wie im Backend. */
    const KAT: Record<string, string[]> = {
      vanilla_plus: ["optimization", "utility"],
      technik: ["technology", "transportation"],
      abenteuer: ["adventure", "worldgen"],
      bauen: ["decoration"],
      magie: ["magic"],
    };
    const gewaehlteKats = (ASSIST.answers.ziel ?? []).flatMap((z: string) => KAT[z] ?? []);
    /* Die Optimierung kommt immer dazu — sie trägt die Bildrate. */
    const kats = [...new Set([...gewaehlteKats, "optimization"])];

    const live = await searchModrinth("", 0, "mod", version, loader, kats);
    const treffer = (live?.results ?? []).slice(0, 12);
    ASSIST = {
      ...ASSIST,
      candidates: treffer.map((r) => {
        /* Von wie vielen gewählten Kategorien wird der Treffer getragen? */
        const passend = kats.filter((k) => r.categories.includes(k));
        return {
          ...r,
          matched: passend.length ? passend : [kats[0]!],
          preselected: passend.length > 1 || r.downloads > 20_000_000,
        };
      }),
      selected: treffer
        .filter((r) => kats.filter((k) => r.categories.includes(k)).length > 1
                       || r.downloads > 20_000_000)
        .map((r) => r.project_id),
    };
    return ASSIST;
  },

  assistant_select: ({ projectIds }: { projectIds: string[] }) => {
    if (!ASSIST) throw new Error("keine Sitzung");
    ASSIST = { ...ASSIST, selected: projectIds };
    return ASSIST;
  },

  assistant_plan: ({ name }: { name?: string }) => {
    if (!ASSIST) throw new Error("keine Sitzung");
    const gewaehlt = ASSIST.candidates.filter((c: any) => ASSIST!.selected.includes(c.project_id));
    ASSIST = {
      ...ASSIST,
      step: "review",
      plan: {
        name: name || `${ASSIST.answers.version?.[0] ?? "1.21.4"} Fabric`,
        mc_version: ASSIST.answers.version?.[0] ?? "1.21.4",
        loader: (ASSIST.answers.loader?.[0] as any) ?? "fabric",
        loader_version: "0.19.5",
        min_ram: 2048,
        max_ram: Number(ASSIST.answers.ram?.[0] ?? 4096),
        optimization: ASSIST.answers.geraet?.[0] === "schwach" ? "Maximal" : "Leistung",
        frame_cap: 90,
        jvm_args: ["-XX:+UseZGC", "-XX:+AlwaysPreTouch"],
        mods: [
          ...gewaehlt.map((c: any) => ({
            project_id: c.project_id, title: c.title, icon_url: c.icon_url,
            reason: `Gefunden über: ${c.matched.join(", ")}`,
            from_optimization: false,
          })),
          { project_id: "sodium", title: "Rendering-Engine", icon_url: null,
            reason: "Ersetzt Minecrafts Renderer. Der größte Einzelgewinn überhaupt.",
            from_optimization: true },
          { project_id: "lithium", title: "Spiellogik", icon_url: null,
            reason: "Optimiert die Tick-Schleife, ohne das Spielverhalten zu ändern.",
            from_optimization: true },
        ],
        rationale: AI_STATE.configured
          ? "Die Zusammenstellung zielt auf flüssiges Spielen bei begrenzter Grafik. "
          + "Sodium und Lithium tragen den größten Teil, die übrigen Mods ergänzen "
          + "Bequemlichkeiten ohne nennenswerte Kosten."
          : null,
        notes: ASSIST.answers.server?.includes("ja")
          ? ["Für öffentliche Server: Minikarten mit Höhlenansicht gelten vielerorts als unerlaubt."]
          : [],
      },
    };
    return ASSIST;
  },

  assistant_apply: () => {
    if (ASSIST) ASSIST = { ...ASSIST, step: "done" };
    return INSTANCES[0];
  },

  ai_status: () => AI_STATE,
  security_status: () => mockSecStatus(),
  security_set_key: ({ key }: { key: string | null }) => { SEC.key = key?.trim() || null; return mockSecStatus(); },
  security_set_mode: ({ mode }: { mode: "warn" | "block" }) => { SEC.mode = mode; },
  security_set_auto_scan: ({ enabled }: { enabled: boolean }) => { SEC.auto = enabled; },
  security_report: ({ instanceId }: { instanceId: string }) => mockReport(instanceId),
  security_report_all: () => INSTANCES.map((i) => mockReport(i.id)),
  security_scan_instance: ({ instanceId }: { instanceId: string }) =>
    mockReport(instanceId).files.filter((f) => f.flagged && !f.allowed),
  security_history: () => SEC_FILES.map(mockVerdict),
  security_allow_hash: ({ sha1, allowed }: { sha1: string; allowed?: boolean }) => {
    if (allowed === false) SEC.allowed.delete(sha1); else SEC.allowed.add(sha1);
  },
  security_reset_cache: () => { SEC.scans = []; },
  security_upload_unknown: () => undefined,
  security_quarantine_list: () => [...SEC.quarantine],
  security_quarantine: ({ instanceId, filename, reason }: { instanceId: string; filename: string; reason: string }) => {
    const e = { id: `q${Date.now()}`, instance_id: instanceId, instance_name: INSTANCES.find((i) => i.id === instanceId)?.name ?? "",
                filename, sha1: mockSecSha(filename), reason, moved_at: new Date().toISOString() };
    SEC.quarantine.unshift(e);
    return e;
  },
  security_quarantine_restore: ({ id }: { id: string }) => {
    const i = SEC.quarantine.findIndex((q) => q.id === id);
    const [e] = SEC.quarantine.splice(i, 1);
    return e;
  },
  security_quarantine_delete: ({ id }: { id: string }) => { SEC.quarantine = SEC.quarantine.filter((q) => q.id !== id); },
  ai_set_key: ({ key }: { key: string | null }) => {
    AI_STATE = { ...AI_STATE, configured: !!key,
                 key_hint: key ? `••••••••${key.slice(-4)}` : null };
    return AI_STATE;
  },
  ai_set_model: ({ model }: { model: string }) => {
    AI_STATE = { ...AI_STATE, model };
    return undefined;
  },
  /* Nur Modelle, die chatten können. Codestral, Pixtral und die
     Sonderzwecke wie mistral-embed stehen bewusst nicht zur Wahl — sie
     würden nur in unverständliche Fehler führen. */
  ai_list_models: () => [
    { id: "mistral-medium-latest", description: "Voreinstellung" },
    { id: "mistral-small-latest",  description: "Kleiner und schneller" },
    { id: "ministral-14b-latest",  description: "Großzügigere Anfragegrenze" },
    { id: "ministral-8b-latest",   description: "Schnell" },
    { id: "ministral-3b-latest",   description: "Sehr schnell" },
  ],
  ai_interpret_search: ({ wish }: { wish: string }) => ({
    queries: ["performance", "shaders", "optimization"],
    project_type: "mod",
    game_version: "1.21.4",
    loader: "fabric",
    reading: `Verstanden als: ${wish.trim() || "bessere Bildrate"} — gesucht wird nach `
           + "Leistungs- und Shader-Mods für 1.21.4 auf Fabric.",
  }),
  ai_explain_conflict: () => ({
    summary: "Zwei Mods verändern dieselbe Stelle im Rendering.",
    detail: "Sodium und OptiFine greifen beide tief in die Grafikausgabe ein "
          + "und ersetzen dort denselben Code. Zusammen installiert überschreibt "
          + "eine die Arbeit der anderen, was beim Laden der Welt abstürzt.",
    options: [
      "Bei Sodium bleiben und für Shader zusätzlich Iris installieren",
      "OptiFine entfernen, es wird für Fabric ohnehin kaum noch gepflegt",
    ],
  }),

  analyze_log: () => DIAGNOSIS,
  analyze_log_text: () => DIAGNOSIS,
  check_mod_updates: async ({ instanceId }: { instanceId: string }) => {
    const n = INSTANCES.find((i) => i.id === instanceId)?.mods.length ?? 0;
    await loadIcons(CATALOG.mod.slice(0, n).map(([, , , slug]) => slug ?? ""));
    return installed(n).filter((m) => m.update_available);
  },
  check_for_update: () => ({
    version: "v0.6.0", name: "BuildMC Launcher v0.6.0", notes: "", size: 9_800_000,
    url: "https://example.org/BuildMC_Launcher_0.6.0_amd64.deb", filename: "BuildMC_Launcher_0.6.0_amd64.deb",
    prerelease: false, install: "deb", sha256: null,
    summary: ["Welten-Reiter mit Sicherung und Wiederherstellung", "Mod-Profile und Mod-Vergleich",
              "Forge und NeoForge starten mit dem passenden Java"],
  }),
  apply_update: async () => { await new Promise((r) => setTimeout(r, 1500)); },
  app_version: () => "0.5.0",
  list_installed_java: (): JavaInfo[] => [
    { path: "/home/du/.local/share/buildmc-launcher/jdks/temurin-21/bin/java", version: "21.0.5", major: 21, vendor: "Eclipse Adoptium", arch: "x86_64", is_bundled: true },
    { path: "/home/du/.local/share/buildmc-launcher/jdks/temurin-17/bin/java", version: "17.0.13", major: 17, vendor: "Eclipse Adoptium", arch: "x86_64", is_bundled: true },
    { path: "/usr/lib/jvm/java-8-openjdk/bin/java", version: "1.8.0_432", major: 8, vendor: "OpenJDK", arch: "x86_64", is_bundled: false },
  ],
  check_java_path: ({ javaPath }: { javaPath: string }): JavaInfo => {
    if (!/java(\.exe)?$/.test(javaPath)) throw new Error("Unter diesem Pfad liegt kein Java");
    return { path: javaPath, version: "21.0.2", major: 21, vendor: "OpenJDK", arch: "x86_64", is_bundled: false };
  },
  data_overview: () => ({
    root: "/home/du/.local/share/buildmc-launcher",
    total: MOCK_DATA.reduce((n, p) => n + p.bytes, 0) + 4_200_000,
    parts: MOCK_DATA.map((p) => ({ ...p })),
  }),
  data_clean: ({ key }: { key: string }) => {
    const p = MOCK_DATA.find((x) => x.key === key && x.cleanable);
    if (!p) throw new Error("Dieser Bereich lässt sich nicht leeren");
    const freed = p.bytes; p.bytes = 0; return freed;
  },
  open_data_dir: () => {},
  news_dashboard: () => ({
    total_playtime: 0, instance_count: INSTANCES.length,
    insights: [
      { kind: "security", title: "Eine auffällige Mod", detail: "In „Grade So“. Im Reiter Sicherheit ansehen, freigeben oder in die Quarantäne legen.", instance_id: INSTANCES[0]?.id ?? null, weight: 2 },
      { kind: "crash", title: `${INSTANCES[1]?.name ?? "1.21.11"} ist abgestürzt`, detail: "Sodium und OptiFine vertragen sich nicht – eine von beiden entfernen.", instance_id: INSTANCES[1]?.id ?? null, weight: 2 },
      { kind: "version", title: "Minecraft 26.3 ist da", detail: `Keine deiner ${INSTANCES.length} Instanzen nutzt diese Version.`, instance_id: null, weight: 1 },
    ],
    headlines: [
      { source: "Minecraft.net", title: "Minecraft Live 2026: alles Wichtige", link: "https://www.minecraft.net/en-us/article/minecraft-live-2026", summary: "Neue Mobs, ein neues Biom und das Ergebnis der Mob-Abstimmung – die Ankündigungen im Überblick.", published: "Sat, 28 Nov 2026 16:00:00 GMT" },
      { source: "Minecraft.net", title: "Snapshot 26w48a", link: "https://www.minecraft.net/en-us/article/snapshot-26w48a", summary: "Feinschliff an den Kupfer-Golems und eine Handvoll Fehlerbehebungen.", published: "Wed, 25 Nov 2026 15:00:00 GMT" },
      { source: "Fabric", title: "Fabric für 26.3", link: "https://fabricmc.net/2026/11/20/263.html", summary: "Loader und API sind bereit für 26.3. Was sich für Moddende ändert.", published: "2026-11-20T12:00:00Z" },
      { source: "NeoForge", title: "NeoForge 26.3 beta", link: "https://neoforged.net/news/26.3release/", summary: "Die ersten Beta-Builds für 26.3 sind da.", published: "Mon, 23 Nov 2026 10:00:00 +0000" },
    ],
  }),

  get_project_page: async ({ projectId }: { projectId: string }) => {
    /* Im Browser direkt bei Modrinth nachsehen; die Zerlegung in Bloecke
       macht im echten Launcher das Backend, hier reicht die Beschreibung. */
    try {
      const r = await fetch(`https://api.modrinth.com/v2/project/${projectId}`);
      const p = await r.json();
      return {
        blocks: [{ kind: "heading", text: p.title }, { kind: "text", text: p.description },
                 { kind: "item", text: "Vorschau im Browser: der volle Text kommt im Launcher" }],
        gallery: (p.gallery ?? []).map((g: { url: string; title?: string }) => ({ url: g.url, title: g.title ?? "" })),
        links: [{ label: "Auf Modrinth", url: `https://modrinth.com/mod/${p.slug}` },
                ...(p.source_url ? [{ label: "Quellcode", url: p.source_url }] : [])],
      };
    } catch {
      return { blocks: [{ kind: "text", text: "Keine Beschreibung" }], gallery: [], links: [] };
    }
  },
  upgrade_radar: async ({ target }: { target: string }) => {
    await new Promise((r) => setTimeout(r, 900));
    const m = (name: string, slug: string) => ({ filename: `${slug}.jar`, name, icon_url: null, project_id: slug });
    return { target,
      ready: [m("Sodium", "sodium"), m("Lithium", "lithium"), m("Iris", "iris"), m("Mod Menu", "modmenu"), m("Fabric API", "fabric-api")],
      missing: [m("Dynamic Crosshair Compat", "dcc"), m("Mace Aim", "mace-aim")],
      neoforge: [m("AppleSkin", "appleskin"), m("Cloth Config API", "cloth-config")],
      unknown: [m("eigene-mod", "x")] };
  },
  suggest_projects: async ({ ids }: { ids: string[] }) => {
    try {
      const r = await fetch(`https://api.modrinth.com/v2/projects?ids=${encodeURIComponent(JSON.stringify(ids))}`);
      const list = await r.json();
      return list.map((p: Record<string, unknown>) => ({
        provider: "modrinth", project_id: p.id, slug: p.slug, title: p.title, description: p.description,
        author: "", downloads: p.downloads, follows: p.followers, icon_url: p.icon_url, categories: p.categories,
        project_type: p.project_type, loaders: p.loaders, game_versions: p.game_versions, updated_at: p.updated,
        license: null, client_side: p.client_side, server_side: p.server_side,
      }));
    } catch { return []; }
  },
  list_watches: () => WATCHES,
  add_watch: ({ watch }: { watch: Watch }) => {
    const i = WATCHES.findIndex((w) => w.project_id === watch.project_id && w.instance_id === watch.instance_id);
    if (i >= 0) WATCHES.splice(i, 1);
    WATCHES.push({ ...watch, ready_version: null });
    return [...WATCHES];
  },
  remove_watch: ({ projectId, instanceId }: { projectId: string; instanceId: string }) => {
    const i = WATCHES.findIndex((w) => w.project_id === projectId && w.instance_id === instanceId);
    if (i >= 0) WATCHES.splice(i, 1);
    return [...WATCHES];
  },
  check_watches: () => [],

  add_offline_account: ({ username }: { username: string }): Account => {
    const acc: Account = {
      id: `off-${Date.now()}`, username, account_type: "offline",
      /* Im echten Backend: UUID v3 ueber MD5("OfflinePlayer:" + name). */
      uuid: "00000000-0000-3000-8000-000000000000",
      active: false, expires_at: 0, offline: true, skin_url: null,
    };
    ACCOUNTS.push(acc);
    return acc;
  },

  discover_lan: (): LanServer[] => [
    { address: "192.168.1.42", port: 25565, motd: "Jonas Welt",
      discovered_at: new Date().toISOString() },
  ],

  list_worlds: () => [
    { folder: "Neue_Welt",  name: "Neue Welt",  last_played: "2026-09-27T18:00:00Z" },
    { folder: "Hardcore_3", name: "Hardcore 3", last_played: "2026-09-21T20:14:00Z" },
  ],
  world_info: ({ folder }: { folder: string }): WorldInfo => {
    if (!WORLDS.some((w) => w.folder === folder && w.valid)) throw "Diese Welt hat keine level.dat";
    const hc = folder.startsWith("Hardcore");
    return { level_name: folder.replace(/_/g, " "), game_mode: hc ? "survival" : "creative", difficulty: hc ? "hard" : "normal",
             hardcore: hc, cheats: !hc, seed: hc ? -4172144997902289642 : 8675309, version: "1.21.1", last_played: 1_790_000_000 };
  },
  world_icon: ({ folder }: { folder: string }): string | null => {
    if (folder.startsWith("Hardcore")) return null;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="hsl(${(folder.length * 53) % 360},45%,40%)"/><rect y="40" width="64" height="24" fill="hsl(110,40%,30%)"/></svg>`;
    return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
  },
  list_instance_worlds: (): World[] => WORLDS.map((w) => ({ ...w })),
  backup_world: ({ folder }: { folder: string }): WorldBackup => {
    const b = { file: `${folder}-${Math.floor(Date.now() / 1000)}.zip`, world: folder,
                size_bytes: 40_000_000, created: Math.floor(Date.now() / 1000) };
    WORLD_BACKUPS.unshift(b);
    return b;
  },
  import_world: ({ source }: { source: string }): string => {
    const base = (source.split("/").pop() ?? "Welt").replace(/\.zip$/i, "") || "Welt";
    let name = base, n = 2;
    while (WORLDS.some((w) => w.folder === name)) name = `${base} (${n++})`;
    WORLDS.push({ folder: name, size_bytes: 25_000_000, modified: Math.floor(Date.now() / 1000), valid: true });
    return name;
  },
  backup_all_worlds: () => ({
    done: WORLDS.filter((w) => w.valid).map((w) => ({ file: `${w.folder}-${Math.floor(Date.now() / 1000)}.zip`, world: w.folder, size_bytes: w.size_bytes, created: Math.floor(Date.now() / 1000) })),
    failed: [] as string[],
  }),
  list_world_backups: (): WorldBackup[] => WORLD_BACKUPS.map((b) => ({ ...b })),
  restore_world_backup: ({ file }: { file: string }) => {
    const b = WORLD_BACKUPS.find((x) => x.file === file);
    if (b && !WORLDS.some((w) => w.folder === b.world))
      WORLDS.push({ folder: b.world, size_bytes: b.size_bytes, modified: b.created, valid: true });
  },
  pick_export_folder: () => "/home/demo/Dokumente",
  export_world_backup: ({ file, destDir }: { file: string; destDir: string }): string => `${destDir}/${file}`,
  verify_world_backup: (): number => 42,
  delete_world_backup: ({ file }: { file: string }) => {
    const i = WORLD_BACKUPS.findIndex((x) => x.file === file);
    if (i >= 0) WORLD_BACKUPS.splice(i, 1);
  },
  duplicate_world: ({ folder }: { folder: string }): string => {
    const src = WORLDS.find((w) => w.folder === folder);
    let name = `${folder} (Kopie)`;
    for (let n = 2; WORLDS.some((w) => w.folder === name); n++) name = `${folder} (Kopie ${n})`;
    WORLDS.push({ ...(src ?? { size_bytes: 0, valid: true }), folder: name, modified: Math.floor(Date.now() / 1000) });
    return name;
  },
  rename_world: ({ folder, newName }: { folder: string; newName: string }): string => {
    const n = newName.trim();
    if (!n || /[<>:"/\\|?*]/.test(n) || n.endsWith(".")) throw new Error("Dieser Weltname ist nicht erlaubt");
    if (WORLDS.some((w) => w.folder !== folder && w.folder.toLowerCase() === n.toLowerCase()))
      throw new Error("Eine Welt mit diesem Namen gibt es schon");
    const w = WORLDS.find((x) => x.folder === folder);
    if (w) w.folder = n;
    return n;
  },
  delete_world: ({ folder }: { folder: string }): WorldBackup => {
    const i = WORLDS.findIndex((w) => w.folder === folder);
    const size = WORLDS[i]?.size_bytes ?? 0;
    if (i >= 0) WORLDS.splice(i, 1);
    const b = { file: `${folder}-${Math.floor(Date.now() / 1000)}.zip`, world: folder,
                size_bytes: size, created: Math.floor(Date.now() / 1000) };
    WORLD_BACKUPS.unshift(b);
    return b;
  },
  compare_mods: ({ instanceA, instanceB }: { instanceA: string; instanceB: string }): ModDiff => {
    if (instanceA === instanceB) throw new Error("Wähle zwei verschiedene Instanzen");
    const a = installed(INSTANCES.find((i) => i.id === instanceA)?.mods.length ?? 0);
    const b = installed(INSTANCES.find((i) => i.id === instanceB)?.mods.length ?? 0);
    const bm = new Map(b.map((m) => [m.name, m]));
    const out: ModDiff = { only_a: [], only_b: [], different: [], same: 0 };
    const e = (x?: InstalledMod, y?: InstalledMod) => ({
      name: (x ?? y)!.name, filename_a: x?.filename ?? null, filename_b: y?.filename ?? null,
      version_a: x?.version ?? null, version_b: y?.version ?? null,
      enabled_a: x?.enabled ?? false, enabled_b: y?.enabled ?? false,
    });
    for (const m of a) {
      const o = bm.get(m.name);
      if (!o) out.only_a.push(e(m));
      else if (o.version === m.version && o.enabled === m.enabled) out.same++;
      else out.different.push(e(m, o));
    }
    const an = new Set(a.map((m) => m.name));
    for (const m of b) if (!an.has(m.name)) out.only_b.push(e(undefined, m));
    return out;
  },
  copy_mod_between: () => undefined,
  list_mod_profiles: ({ instanceId }: { instanceId: string }): ModProfile[] =>
    [...(PROFILES[instanceId] ?? [])].sort((a, b) => a.name.localeCompare(b.name)),
  save_mod_profile: ({ instanceId, name }: { instanceId: string; name: string }) => {
    const n = name.trim();
    if (!n || n.length > 60) throw new Error("Der Profilname ist leer oder zu lang");
    const mods = installed(INSTANCES.find((x) => x.id === instanceId)?.mods.length ?? 0);
    const list = (PROFILES[instanceId] ??= []).filter((p) => p.name.toLowerCase() !== n.toLowerCase());
    list.push({ name: n, on: mods.filter((m) => m.enabled).map((m) => m.filename), off: mods.filter((m) => !m.enabled).map((m) => m.filename) });
    PROFILES[instanceId] = list;
  },
  delete_mod_profile: ({ instanceId, name }: { instanceId: string; name: string }) => {
    PROFILES[instanceId] = (PROFILES[instanceId] ?? []).filter((p) => p.name !== name);
  },
  apply_mod_profile: ({ instanceId, name }: { instanceId: string; name: string }): ModProfileResult => {
    const p = (PROFILES[instanceId] ?? []).find((x) => x.name === name);
    if (!p) throw new Error("Profil nicht gefunden");
    return { enabled: 1, disabled: 2, missing: 0, unknown: 0 };
  },
  export_mod_list: ({ instanceId }: { instanceId: string }): string => {
    const i = INSTANCES.find((x) => x.id === instanceId);
    const mods = installed(i?.mods.length ?? 0).filter((m) => m.enabled);
    return `# ${i?.name ?? "Instanz"}\n\nMinecraft ${i?.mc_version ?? ""} · ${i?.loader ?? ""} · ${mods.length} Mods\n\n` +
      mods.map((m) => `- ${m.name} ${m.version}`).join("\n") + "\n";
  },
  check_mods: (): ModProblem[] => [
    { kind: "missing_dependency", filename: "sodium-extra-0.6.0.jar", name: "Sodium Extra",
      message: "Braucht „sodium“, das nicht installiert ist" },
  ],
  list_pack_files: ({ kind }: { kind: string }): PackFile[] => PACKS.filter((p) => p.kind === kind).map((p) => ({ ...p })),
  delete_pack_file: ({ kind, file }: { kind: string; file: string }) => {
    const i = PACKS.findIndex((p) => p.kind === kind && p.file === file);
    if (i >= 0) PACKS.splice(i, 1);
  },
  pick_pack_file: () => "/home/demo/Downloads/Neues-Paket.zip",
  add_pack_file: ({ kind, source }: { kind: "resource" | "shader"; source: string }): string => {
    const base = String(source).split(/[\\/]/).pop() ?? "Paket.zip";
    let name = base, n = 2;
    while (PACKS.some((p) => p.kind === kind && p.file === name)) name = base.replace(/\.zip$/i, ` (${n++}).zip`);
    PACKS.push({ file: name, kind, size_bytes: 1_200_000, modified: Math.floor(Date.now() / 1000), active: false });
    return name;
  },
  list_schematics: (): Schematic[] => SCHEMATICS.map((s) => ({ ...s })),
  delete_schematic: ({ source, file }: { source: string; file: string }) => {
    const i = SCHEMATICS.findIndex((s) => s.source === source && s.file === file);
    if (i >= 0) SCHEMATICS.splice(i, 1);
  },
  list_world_stats: (): WorldStats[] => WORLD_STATS.map((w) => ({ ...w })),
  list_data_packs: (): DataPack[] => DATAPACKS.map((d) => ({ ...d })),
  delete_data_pack: ({ world, file }: { world: string; file: string }) => {
    const i = DATAPACKS.findIndex((d) => d.world === world && d.file === file);
    if (i >= 0) DATAPACKS.splice(i, 1);
  },
  list_config_files: (): ConfigFile[] =>
    Object.keys(CONFIGS).sort().map((path) => ({
      path, size_bytes: (CONFIGS[path] ?? "").length, modified: 1_795_900_000, has_backup: path in CONFIG_BAK,
    })),
  read_config_file: ({ path }: { path: string }): string => {
    if (!(path in CONFIGS)) throw new Error("Diese Datei gibt es nicht");
    return CONFIGS[path] ?? "";
  },
  write_config_file: ({ path, content }: { path: string; content: string }) => {
    if (!(path in CONFIGS)) throw new Error("Diese Datei gibt es nicht");
    if (CONFIGS[path] !== content) CONFIG_BAK[path] = CONFIGS[path] ?? "";
    CONFIGS[path] = content;
  },
  restore_config_file: ({ path }: { path: string }) => {
    if (!(path in CONFIG_BAK)) throw new Error("Es gibt keine Sicherung");
    const alt = CONFIG_BAK[path] ?? "";
    CONFIG_BAK[path] = CONFIGS[path] ?? "";
    CONFIGS[path] = alt;
  },
  list_instance_servers: (): InstServer[] => INST_SERVERS.map((x) => ({ ...x })),
  add_instance_server: ({ name, ip }: { name: string; ip: string }) => {
    const a = String(ip).trim();
    if (!a) throw new Error("Bitte eine Serveradresse angeben");
    if (INST_SERVERS.some((x) => x.ip.toLowerCase() === a.toLowerCase())) throw new Error("Diese Adresse steht schon in der Liste");
    INST_SERVERS.push({ name: String(name).trim() || a, ip: a, hidden: false });
  },
  update_instance_server: ({ index, name, ip }: { index: number; name: string; ip: string }) => {
    const e = INST_SERVERS[index];
    if (!e) throw new Error("Diesen Eintrag gibt es nicht");
    const a = String(ip).trim();
    if (!a) throw new Error("Bitte eine Serveradresse angeben");
    if (INST_SERVERS.some((x, i) => i !== index && x.ip.toLowerCase() === a.toLowerCase())) throw new Error("Diese Adresse steht schon in der Liste");
    e.ip = a;
    e.name = String(name).trim() || a;
  },
  remove_instance_server: ({ index }: { index: number }) => {
    if (!INST_SERVERS[index]) throw new Error("Diesen Eintrag gibt es nicht");
    INST_SERVERS.splice(index, 1);
  },
  shift_instance_server: ({ index, up }: { index: number; up: boolean }) => {
    const t = up ? index - 1 : index + 1;
    if (!INST_SERVERS[index] || t < 0 || t >= INST_SERVERS.length) return;
    [INST_SERVERS[index], INST_SERVERS[t]] = [INST_SERVERS[t]!, INST_SERVERS[index]!];
  },
  list_log_files: (): LogFile[] => [
    { folder: "logs", file: "latest.log", size_bytes: 4200, modified: Math.floor(Date.now() / 1000) - 600 },
    { folder: "logs", file: "2026-11-27-1.log.gz", size_bytes: 1800, modified: Math.floor(Date.now() / 1000) - 86_400 },
    { folder: "crash-reports", file: "crash-2026-11-26_20.14.03-client.txt", size_bytes: 900, modified: Math.floor(Date.now() / 1000) - 172_800 },
  ],
  read_log_file: ({ file }: { file: string }): LogContent => ({
    truncated: false,
    text: file.startsWith("crash")
      ? "---- Minecraft Crash Report ----\nDescription: Ticking entity\n\njava.lang.NullPointerException: Cannot invoke \"x\"\n\tat net.minecraft.Foo.bar(Foo.java:42)\n"
      : "[18:01:02] [main/INFO]: Loading Minecraft\n[18:01:03] [main/WARN]: Mod xyz ist veraltet\n[18:01:05] [Render thread/ERROR]: Shader konnte nicht geladen werden\n[18:01:09] [main/INFO]: Fertig\n",
  }),
  get_notes: ({ instanceId }: { instanceId: string }): string => NOTES[instanceId] ?? "",
  save_notes: ({ instanceId, text }: { instanceId: string; text: string }) => {
    if (text.length > 256 * 1024) throw new Error("Die Notizen sind zu lang (höchstens 256 KB)");
    NOTES[instanceId] = text;
  },
  storage_usage: (): StorageEntry[] => STORAGE.map((e) => ({ ...e })).sort((a, b) => b.size_bytes - a.size_bytes),
  clean_storage: ({ folder }: { folder: string }): number => {
    const e = STORAGE.find((x) => x.folder === folder && x.cleanable);
    if (!e) throw new Error("Dieser Ordner darf nicht aufgeräumt werden");
    const freed = e.size_bytes;
    e.size_bytes = 0;
    e.files = 0;
    return freed;
  },
  list_screenshots: (): Screenshot[] => SHOTS.map((x) => ({ ...x })),
  list_all_screenshots: () => [
    ...SHOTS.map((x) => ({ ...x, instance_id: "0c205d46" })),
    ...MORE_SHOTS.map((x) => ({ ...x })),
  ].sort((a, b) => b.modified - a.modified),
  screenshot_preview: ({ file }: { file: string }): string => {
    const hue = (file.length * 47) % 360;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="hsl(${hue},45%,38%)"/><rect y="120" width="320" height="60" fill="hsl(${hue},40%,24%)"/></svg>`;
    return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
  },
  delete_screenshot: ({ file }: { file: string }) => {
    const i = SHOTS.findIndex((x) => x.file === file);
    if (i >= 0) SHOTS.splice(i, 1);
    const j = MORE_SHOTS.findIndex((x) => x.file === file);
    if (j >= 0) MORE_SHOTS.splice(j, 1);
  },
  detect_foreign_launchers: () => FOREIGN,
  inspect_foreign_instance: ({ path }: { path: string }) => ({
    launcher: "", name: path.split("/").pop() || path, path, mc_version: "1.21.4",
    loader: "fabric", loader_version: null, mod_count: 23, guessed: true,
  }),
  pick_foreign_folder: () => "/home/du/.dawn/profiles/PvP",
  import_foreign_instance: ({ path, hints }: { path: string; hints: { mc_version?: string; loader?: string } | null }) => {
    const src = FOREIGN.flatMap((l) => l.instances).find((i) => i.path === path);
    const inst = {
      ...INSTANCES[0], id: `imp-${Math.random().toString(36).slice(2, 8)}`,
      name: src?.name ?? path.split("/").pop() ?? "Import",
      mc_version: hints?.mc_version || src?.mc_version || "1.21.4",
      loader: (hints?.loader || src?.loader || "fabric") as Instance["loader"],
      last_played: "", play_seconds: 0, notes: `Übernommen aus ${src?.launcher ?? "Ordner"} (${path})`,
    } as Instance;
    INSTANCES.push(inst);
    return { instance: inst, warning: null };
  },
  suggest_jvm_flags: () => [
    "-XX:+UseZGC", "-XX:+ZGenerational", "-Xmx6G", "-Xms2G",
    "-XX:+AlwaysPreTouch", "-XX:+UseTransparentHugePages",
  ],
};

const FOREIGN: ForeignLauncher[] = [
  { launcher: "Prism Launcher", path: "~/.local/share/PrismLauncher/instances", count: 2, instances: [
    { launcher: "Prism / MultiMC", name: "Fabulously Optimized", path: "~/.local/share/PrismLauncher/instances/FO", mc_version: "1.21.4", loader: "fabric", loader_version: "0.16.10", mod_count: 72, guessed: false },
    { launcher: "Prism / MultiMC", name: "All the Mods 9", path: "~/.local/share/PrismLauncher/instances/ATM9", mc_version: "1.20.1", loader: "forge", loader_version: "47.2.0", mod_count: 412, guessed: false },
  ] },
  { launcher: "CurseForge", path: "~/curseforge/minecraft/Instances", count: 1, instances: [
    { launcher: "CurseForge", name: "Better MC", path: "~/curseforge/minecraft/Instances/Better MC", mc_version: "1.20.1", loader: "neoforge", loader_version: "47.1.106", mod_count: 260, guessed: false },
  ] },
  { launcher: "Dawn", path: "~/.dawn", count: 1, instances: [
    { launcher: "Dawn", name: "PvP 1.8.9", path: "~/.dawn/profiles/PvP", mc_version: "1.8.9", loader: "forge", loader_version: null, mod_count: 9, guessed: true },
  ] },
];

const WORLDS: World[] = [
  { folder: "Neue_Welt",  size_bytes: 412_000_000, modified: 1_790_000_000, valid: true },
  { folder: "Hardcore_3", size_bytes: 96_000_000,  modified: 1_789_000_000, valid: true },
  { folder: "alter_Ordner", size_bytes: 1_200,     modified: 1_700_000_000, valid: false },
];
const PACKS: PackFile[] = [
  { file: "Faithful 64x.zip", kind: "resource", size_bytes: 48_000_000, modified: 1_795_000_000, active: true },
  { file: "Fresh Animations.zip", kind: "resource", size_bytes: 9_000_000, modified: 1_794_000_000, active: false },
  { file: "BSL Shaders.zip", kind: "shader", size_bytes: 1_200_000, modified: 1_795_500_000, active: true },
];
const SCHEMATICS: Schematic[] = [
  { source: "litematica", file: "Schloss.litematic", size_bytes: 480_000, modified: 1_795_000_000 },
  { source: "litematica", file: "Bauernhof.litematic", size_bytes: 92_000, modified: 1_794_000_000 },
  { source: "worldedit", file: "Turm.schem", size_bytes: 14_300, modified: 1_793_000_000 },
];
const WORLD_STATS: WorldStats[] = [
  { world: "Neue_Welt", players: 1, play_seconds: 93_600, distance_m: 41_250, deaths: 12, mob_kills: 388, jumps: 5_120,
    blocks_mined: 14_870, items_crafted: 902, damage_dealt: 2_640,
    top_mined: [{ id: "stone", count: 6_210 }, { id: "deepslate", count: 3_400 }, { id: "dirt", count: 1_950 }, { id: "iron_ore", count: 410 }, { id: "diamond_ore", count: 37 }],
    top_killed: [{ id: "zombie", count: 140 }, { id: "skeleton", count: 96 }, { id: "creeper", count: 54 }] },
  { world: "Hardcore_3", players: 1, play_seconds: 5_400, distance_m: 2_800, deaths: 1, mob_kills: 21, jumps: 310,
    blocks_mined: 640, items_crafted: 48, damage_dealt: 130, top_mined: [{ id: "oak_log", count: 210 }], top_killed: [{ id: "spider", count: 9 }] },
  { world: "Leere_Welt", players: 0, play_seconds: 0, distance_m: 0, deaths: 0, mob_kills: 0, jumps: 0,
    blocks_mined: 0, items_crafted: 0, damage_dealt: 0, top_mined: [], top_killed: [] },
];
const DATAPACKS: DataPack[] = [
  { world: "Neue_Welt", file: "vanilla_tweaks.zip", size_bytes: 210_000, modified: 1_795_000_000 },
  { world: "Neue_Welt", file: "Mein_Paket", size_bytes: 4_200, modified: 1_794_000_000 },
  { world: "Hardcore_3", file: "coordinates.zip", size_bytes: 18_000, modified: 1_793_000_000 },
];
const CONFIGS: Record<string, string> = {
  "options.txt": "version:3955\nfov:0.0\nrenderDistance:12\nmaxFps:120\n",
  "config/sodium-options.json": '{\n  "quality": { "weather_quality": "DEFAULT" }\n}\n',
  "config/lithium.properties": "mixin.ai.pathing=true\n",
};
const CONFIG_BAK: Record<string, string> = {};
const INST_SERVERS: InstServer[] = [
  { name: "Hypixel", ip: "mc.hypixel.net", hidden: false },
  { name: "Freunde-Server", ip: "play.example.org:25570", hidden: false },
];
const PROFILES: Record<string, ModProfile[]> = {};
const NOTES: Record<string, string> = {};
const STORAGE: StorageEntry[] = [
  { folder: "mods", size_bytes: 210_000_000, files: 64, cleanable: false },
  { folder: "saves", size_bytes: 180_000_000, files: 1200, cleanable: false },
  { folder: "resourcepacks", size_bytes: 57_000_000, files: 2, cleanable: false },
  { folder: "logs", size_bytes: 34_000_000, files: 41, cleanable: true },
  { folder: "crash-reports", size_bytes: 600_000, files: 3, cleanable: true },
  { folder: "", size_bytes: 12_000, files: 6, cleanable: false },
];
const SHOTS: Screenshot[] = [
  { file: "2026-11-27_20.14.03.png", size_bytes: 2_400_000, modified: 1_795_900_000 },
  { file: "2026-11-26_19.02.51.png", size_bytes: 2_100_000, modified: 1_795_800_000 },
  { file: "2026-11-20_21.40.12.png", size_bytes: 2_600_000, modified: 1_795_200_000 },
];
const H_MODS = [
  { file: "zoom.hmod", kind: "content" as const, id: "zoom", name: "Zoom", version: "0.3.0", description: "Mit C heranzoomen.",
    authors: ["horizon-rust"], capabilities: ["input", "render"], enabled: true, size_bytes: 48_000, problem: "" },
  { file: "copper_tools.hmod", kind: "content" as const, id: "copper_tools", name: "Kupferwerkzeuge", version: "1.2.0",
    description: "Werkzeuge und Rüstung aus Kupfer.", authors: ["Ana"], capabilities: ["registries"], enabled: false,
    size_bytes: 820_000, problem: "" },
  { file: "kaputt.hmod", kind: "content" as const, id: "", name: "kaputt", version: "", description: "", authors: [],
    capabilities: [], enabled: false, size_bytes: 12, problem: "Kein gültiges Zip-Archiv" },
  { file: "minimap.hnmod", kind: "native" as const, id: "minimap", name: "minimap", version: "0.9.1", description: "",
    authors: [], capabilities: [], enabled: true, size_bytes: 210_000, problem: "" },
];
const MORE_SHOTS: (Screenshot & { instance_id: string })[] = [
  { instance_id: "156caedd", file: "2026-11-25_18.30.10.png", size_bytes: 2_300_000, modified: 1_795_700_000 },
  { instance_id: "156caedd", file: "2026-11-25_18.31.44.png", size_bytes: 2_250_000, modified: 1_795_700_090 },
  { instance_id: "24de3c6e", file: "2026-11-12_22.05.03.png", size_bytes: 3_100_000, modified: 1_794_500_000 },
  { instance_id: "24de3c6e", file: "2026-10-30_16.44.20.png", size_bytes: 2_900_000, modified: 1_793_400_000 },
  { instance_id: "24de3c6e", file: "2026-10-30_16.47.02.png", size_bytes: 2_950_000, modified: 1_793_400_160 },
  { instance_id: "3de6c8fa", file: "2026-10-02_12.00.00.png", size_bytes: 1_800_000, modified: 1_791_000_000 },
  { instance_id: "156caedd", file: "2026-09-14_20.20.20.png", size_bytes: 2_000_000, modified: 1_789_400_000 },
];
const WORLD_BACKUPS: WorldBackup[] = [
  { file: "Neue_Welt-1789500000.zip", world: "Neue_Welt", size_bytes: 180_000_000, created: 1_789_500_000 },
];

export async function mockInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  await sleep(60 + Math.random() * 180);          // spuerbare, aber kurze Latenz
  const h = handlers[cmd];
  if (!h) {
    console.warn(`[mock] unbehandelt: ${cmd}`, args);
    return undefined as T;
  }
  return h(args ?? {}) as T;
}

/** Im Mock feuert nur die Telemetrie, damit die Live-Anzeige etwas zeigt. */
export function mockListen<T>(event: string, handler: (p: T) => void): () => void {
  if (event !== "telemetry") return () => {};
  const timer = setInterval(() => {
    handler(handlers.get_telemetry!({ instanceId: "0c205d46" }) as T);
  }, 1200);
  return () => clearInterval(timer);
}
