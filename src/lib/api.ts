/* =========================================================================
   Die vollstaendige Backend-Schnittstelle, nach Domaenen geordnet.

   Die mit (0.1.3) markierten Befehle sind aus dem alten Binary
   wiederhergestellt und in Name und Argumentform unveraendert uebernommen
   (recovered/spec/api-contract.md). Alles ohne Marke ist neu in 0.2.
   Die AI-Befehle aus 0.1.3 sind ersatzlos entfallen.
   ========================================================================= */

import { call, on } from "./bridge";
import type {
  ForeignHints, ForeignImport, ForeignInstance, ForeignLauncher,
  ModProfile, ModProfileResult, LogFile, LogContent,
  ModProblem, ModDiff, InstServer, ConfigFile, PackFile, DataPack, WorldStats, Schematic, Screenshot, StorageEntry,
  Account, AiLogEvent, AiModel, AiStatus, AssistantSession, PlayerProfile, Understanding, BedrockInstance, BedrockStatus,
  BedrockVersion, ConflictExplanation, Config,
  CrashDiagnosis, DeviceLoginPoll,
  CrashReport, Instance, InstalledMod, JavaInfo, SearchIntent,
  JoinTarget, LanServer, Loader, LoaderVersion, ModVersion, Progress, ProjectType,
  ResolvePlan, RunningBedrockInstance, RunningInstance, SavedServer, SearchResult, ServerOverview, ServerStatus,
  Snapshot, Telemetry, UpdateInfo, ProjectPage, RadarReport, Watch, World, WorldBackup, WorldInfo, VersionEntry, FabricMod, RunningRustInstance, RustBuildEvent, RustInstance, RustStatus, RustVariant,
  BlockedFile, BlockedCollected,
} from "./types";

/* ---- Sonstiges --------------------------------------------------------- */
export const system = {
  /** Oeffnet eine http(s)-Adresse im Standardbrowser. */
  openExternal: (url: string) => call<void>("open_external", { url }),
  /** Ob diese Ausgabe die Discord-Anwesenheit kann. */
  discordAvailable: () => call<boolean>("discord_available"),
  /** Ob "Mit dem System starten" geht (nicht in der Store-Fassung). */
  autostartAvailable: () => call<boolean>("autostart_available"),
};

/* ---- Startseite -------------------------------------------------------- */
export interface NewsItem { title: string; link: string; summary: string; published: string; source: string }
export interface HomeInsight { kind: string; title: string; detail: string; instance_id: string | null; weight: number }
export interface HomeDashboard { headlines: NewsItem[]; insights: HomeInsight[]; total_playtime: number; instance_count: number }

export const news = {
  /** Neuigkeiten (30 min zwischengespeichert, `force` holt neu) und Hinweise zu den eigenen Instanzen. */
  dashboard: (force = false) => call<HomeDashboard>("news_dashboard", { force }),
};

/* ---- Datenordner ------------------------------------------------------ */
export interface DataPart { key: string; label: string; detail: string; bytes: number; cleanable: boolean }
export interface DataOverview { root: string; total: number; parts: DataPart[] }

export const data = {
  overview: () => call<DataOverview>("data_overview"),
  /** Leert Cache, Protokolle oder alte Downloads; meldet die frei gewordenen Bytes. */
  clean: (key: string) => call<number>("data_clean", { key }),
  openFolder: () => call<void>("open_data_dir"),
};

/* ---- Konten ---------------------------------------------------------- */
export const auth = {
  list:        () => call<Account[]>("get_accounts"),                              // 0.1.3
  startDevice: () => call<{ user_code: string; verification_uri: string; device_code: string; interval: number }>(
                       "start_device_code_login"),                                  // 0.1.3
  startWebview:() => call<Account>("start_microsoft_login_webview"),                // 0.1.3
  poll:    (deviceCode: string) => call<DeviceLoginPoll>("poll_device_code_login", { deviceCode }), // 0.1.3
  activate:(accountId: string)  => call<void>("set_active_account", { accountId }), // 0.1.3
  remove:  (accountId: string)  => call<void>("remove_account", { accountId }),     // 0.1.3
  refresh: (accountId: string)  => call<Account>("refresh_account", { accountId }),

  /** Legt ein Konto ohne Microsoft-Anmeldung an. Die UUID wird wie in
      Minecrafts Offline-Modus aus "OfflinePlayer:<name>" gebildet, damit
      Weltdaten und Inventare zwischen Starts stabil bleiben. */
  addOffline: (username: string) => call<Account>("add_offline_account", { username }),
  renameOffline: (accountId: string, username: string) =>
                   call<Account>("rename_offline_account", { accountId, username }),

  /** Azure-Anwendungskennung für die eigene Anmeldung (nur ein Anfang wird angezeigt). */
};

/* ---- Instanzen ------------------------------------------------------- */
export const instances = {
  list:   () => call<Instance[]>("list_instances"),                                 // 0.1.3
  create: (name: string, mcVersion: string, loader: Loader, useCustomUi = false) =>
            call<Instance>("create_instance", { name, mcVersion, loader, useCustomUi }), // 0.1.3
  update: (config: Instance) => call<Instance>("update_instance", { config }),      // 0.1.3
  trash:  (id: string) => call<void>("trash_instance", { id }),                     // 0.1.3
  restore:(id: string) => call<void>("restore_instance", { id }),                   // 0.1.3
  purge:  (id: string) => call<void>("permanently_delete_instance", { id }),        // 0.1.3
  listTrashed: () => call<Instance[]>("list_trashed_instances"),                    // 0.1.3

  duplicate: (id: string, name: string) => call<Instance>("duplicate_instance", { id, name }),
  setGroup:  (id: string, group: string | null) => call<void>("set_instance_group", { id, group }),
  openFolder:(id: string) => call<void>("open_instance_folder", { id }),
  /** Import aus Prism, CurseForge, ATLauncher, GDLauncher, Dawn, dem offiziellen Launcher … */
  importForeign: (path: string, hints?: ForeignHints) =>
    call<ForeignImport>("import_foreign_instance", { path, hints: hints ?? null }),
  detectForeign: () => call<ForeignLauncher[]>("detect_foreign_launchers"),
  inspectForeign: (path: string) => call<ForeignInstance>("inspect_foreign_instance", { path }),
  pickForeignFolder: () => call<string | null>("pick_foreign_folder"),
};

/* ---- Sicherungen ----------------------------------------------------- */
export const snapshots = {
  list:    (instanceId: string) => call<Snapshot[]>("list_snapshots", { instanceId }),
  create:  (instanceId: string, label: string, includeWorlds: boolean) =>
             call<Snapshot>("create_snapshot", { instanceId, label, includeWorlds }),
  restore: (snapshotId: string) => call<void>("restore_snapshot", { snapshotId }),
  remove:  (snapshotId: string) => call<void>("delete_snapshot", { snapshotId }),
};

/* ---- Welten ---------------------------------------------------------- */
export const modCheck = {
  run: (instanceId: string) => call<ModProblem[]>("check_mods", { instanceId }),
  exportList: (instanceId: string, includeDisabled: boolean) =>
               call<string>("export_mod_list", { instanceId, includeDisabled }),
  profiles: (instanceId: string) => call<ModProfile[]>("list_mod_profiles", { instanceId }),
  saveProfile: (instanceId: string, name: string) => call<void>("save_mod_profile", { instanceId, name }),
  deleteProfile: (instanceId: string, name: string) => call<void>("delete_mod_profile", { instanceId, name }),
  applyProfile: (instanceId: string, name: string) => call<ModProfileResult>("apply_mod_profile", { instanceId, name }),
  compare: (instanceA: string, instanceB: string) => call<ModDiff>("compare_mods", { instanceA, instanceB }),
  copy: (fromInstance: string, toInstance: string, filename: string) =>
          call<void>("copy_mod_between", { fromInstance, toInstance, filename }),
};

export const packFiles = {
  list:   (instanceId: string, kind: "resource" | "shader") => call<PackFile[]>("list_pack_files", { instanceId, kind }),
  remove: (instanceId: string, kind: "resource" | "shader", file: string) =>
            call<void>("delete_pack_file", { instanceId, kind, file }),
  /** Kopiert eine .zip als Paket in die Instanz; gibt den Zielnamen zurück. */
  add:    (instanceId: string, kind: "resource" | "shader", source: string) =>
            call<string>("add_pack_file", { instanceId, kind, source }),
  pick:   () => call<string | null>("pick_pack_file"),
};

export const dataPacks = {
  list:   (instanceId: string) => call<DataPack[]>("list_data_packs", { instanceId }),
  remove: (instanceId: string, world: string, file: string) =>
            call<void>("delete_data_pack", { instanceId, world, file }),
};

export const schematics = {
  list:   (instanceId: string) => call<Schematic[]>("list_schematics", { instanceId }),
  remove: (instanceId: string, source: string, file: string) =>
            call<void>("delete_schematic", { instanceId, source, file }),
};

export const worldStats = {
  list: (instanceId: string) => call<WorldStats[]>("list_world_stats", { instanceId }),
};

export const configFiles = {
  list:    (instanceId: string) => call<ConfigFile[]>("list_config_files", { instanceId }),
  read:    (instanceId: string, path: string) => call<string>("read_config_file", { instanceId, path }),
  write:   (instanceId: string, path: string, content: string) =>
             call<void>("write_config_file", { instanceId, path, content }),
  restore: (instanceId: string, path: string) => call<void>("restore_config_file", { instanceId, path }),
};

export const instServers = {
  list:   (instanceId: string) => call<InstServer[]>("list_instance_servers", { instanceId }),
  add:    (instanceId: string, name: string, ip: string) => call<void>("add_instance_server", { instanceId, name, ip }),
  update: (instanceId: string, index: number, name: string, ip: string) =>
            call<void>("update_instance_server", { instanceId, index, name, ip }),
  remove: (instanceId: string, index: number) => call<void>("remove_instance_server", { instanceId, index }),
  shift:  (instanceId: string, index: number, up: boolean) => call<void>("shift_instance_server", { instanceId, index, up }),
};

export const logview = {
  list: (instanceId: string) => call<LogFile[]>("list_log_files", { instanceId }),
  read: (instanceId: string, folder: string, file: string) =>
          call<LogContent>("read_log_file", { instanceId, folder, file }),
};

export const notes = {
  get:  (instanceId: string) => call<string>("get_notes", { instanceId }),
  save: (instanceId: string, text: string) => call<void>("save_notes", { instanceId, text }),
};

export const storage = {
  usage: (instanceId: string) => call<StorageEntry[]>("storage_usage", { instanceId }),
  clean: (instanceId: string, folder: string) => call<number>("clean_storage", { instanceId, folder }),
};

export const screenshots = {
  list:    (instanceId: string) => call<Screenshot[]>("list_screenshots", { instanceId }),
  all:     () => call<(Screenshot & { instance_id: string })[]>("list_all_screenshots"),
  preview: (instanceId: string, file: string) => call<string>("screenshot_preview", { instanceId, file }),
  remove:  (instanceId: string, file: string) => call<void>("delete_screenshot", { instanceId, file }),
};

export const worlds = {
  list:          (instanceId: string) => call<World[]>("list_instance_worlds", { instanceId }),
  info:          (instanceId: string, folder: string) => call<WorldInfo>("world_info", { instanceId, folder }),
  icon:          (instanceId: string, folder: string) => call<string | null>("world_icon", { instanceId, folder }),
  backup:        (instanceId: string, folder: string) => call<WorldBackup>("backup_world", { instanceId, folder }),
  /** Sichert alle Welten mit level.dat; Fehler einzelner Welten stoppen die übrigen nicht. */
  backupAll:     (instanceId: string) => call<{ done: WorldBackup[]; failed: string[] }>("backup_all_worlds", { instanceId }),
  backups:       (instanceId: string) => call<WorldBackup[]>("list_world_backups", { instanceId }),
  restore:       (instanceId: string, file: string) => call<void>("restore_world_backup", { instanceId, file }),
  removeBackup:  (instanceId: string, file: string) => call<void>("delete_world_backup", { instanceId, file }),
  duplicate:     (instanceId: string, folder: string) => call<string>("duplicate_world", { instanceId, folder }),
  rename:        (instanceId: string, folder: string, newName: string) => call<string>("rename_world", { instanceId, folder, newName }),
  /** Importiert eine Welt aus einem .zip (nie überschreibend); gibt den Weltnamen zurück. */
  import:        (instanceId: string, source: string) => call<string>("import_world", { instanceId, source }),
  /** Wählt einen Zielordner für den Export (null bei Abbruch). */
  pickExportFolder: () => call<string | null>("pick_export_folder"),
  /** Kopiert eine Weltsicherung in den Ordner (nie überschreibend); gibt den Zielpfad zurück. */
  exportBackup:  (instanceId: string, file: string, destDir: string) => call<string>("export_world_backup", { instanceId, file, destDir }),
  verifyBackup:  (instanceId: string, file: string) => call<number>("verify_world_backup", { instanceId, file }),
  remove:        (instanceId: string, folder: string) => call<WorldBackup>("delete_world", { instanceId, folder }),
};

/* ---- Versionen, Loader, Java ----------------------------------------- */
export const manifest = {
  /** Das vollstaendige Manifest, alle Kanaele. Gefiltert wird in der
      Oberflaeche, nicht hier -- so bleibt der Aufruf zwischenspeicherbar. */
  versions:       () => call<VersionEntry[]>("get_versions"),                       // 0.1.3
  download:       (mcVersion: string) => call<void>("download_version", { mcVersion }), // 0.1.3
  fabricVersions: (mcVersion: string) => call<string[]>("get_fabric_versions", { mcVersion }), // 0.1.3
  loaderVersions: (loader: Loader, mcVersion: string) =>
                    call<LoaderVersion[]>("get_loader_versions", { loader, mcVersion }),
  installLoader:  (instanceId: string, loader: Loader, version: string) =>
                    call<void>("install_loader", { instanceId, loader, version }),
};

export const java = {
  detect:   (mcVersion: string) => call<JavaInfo[]>("detect_java", { mcVersion }),   // 0.1.3
  check:    (javaPath: string)  => call<JavaInfo>("check_java_path", { javaPath }),  // 0.1.3
  systemRam:() => call<number>("get_system_memory"),                                 // 0.1.3
  /** Laedt ein passendes Temurin-JDK herunter und registriert es. */
  install:  (major: number) => call<JavaInfo>("install_java", { major }),
  listInstalled: () => call<JavaInfo[]>("list_installed_java"),
};

/* ---- Starten --------------------------------------------------------- */
export const launch = {
  /** Startet die Instanz. Mit `join` springt das Spiel direkt in einen
      Server, eine Welt oder ein Realm (Quick Play ab 1.20, davor
      --server/--port). */
  start:   (instanceId: string, join: JoinTarget = { kind: "none" }) =>
             call<void>("launch_instance", { instanceId, join }),                    // 0.1.3 (erweitert)
  /** Legt die Instanz als Profil im offiziellen Minecraft-Launcher an und öffnet ihn. */
  official: (instanceId: string) => call<string>("launch_in_official_launcher", { instanceId }),
  stop:    (instanceId: string) => call<void>("stop_instance", { instanceId }),      // 0.1.3
  running: () => call<RunningInstance[]>("get_running_instances"),                   // 0.1.3
  log:     (instanceId: string) => call<string[]>("get_launch_log", { instanceId }), // 0.1.3
  clearLog:(instanceId: string) => call<void>("clear_launch_log", { instanceId }),   // 0.1.3
  telemetry:(instanceId: string) => call<Telemetry>("get_telemetry", { instanceId }),
  crashes: (instanceId: string) => call<CrashReport[]>("list_crash_reports", { instanceId }),
  /** Wertet das zuletzt geschriebene Protokoll aus und benennt die Ursache. */
  analyze: (instanceId: string) =>
             call<CrashDiagnosis | null>("analyze_log", { instanceId }),
  /** Wertet eine beliebige Protokolldatei aus, z. B. eine hineingezogene. */
  analyzeText: (text: string) => call<CrashDiagnosis | null>("analyze_log_text", { text }),
  /** Schlaegt JVM-Flags fuer RAM, Version und Modanzahl vor. */
  suggestFlags: (instanceId: string) => call<string[]>("suggest_jvm_flags", { instanceId }),
  /** Listet die Welten einer Instanz, damit Quick Play sie anspringen kann. */
  worlds: (instanceId: string) =>
            call<{ folder: string; name: string; last_played: string }[]>(
              "list_worlds", { instanceId }),
};

/* ---- LAN ------------------------------------------------------------- */
export const lan = {
  /** Hoert kurz auf Minecrafts LAN-Broadcast (224.0.2.60:4445). */
  discover: (timeoutMs = 3000) => call<LanServer[]>("discover_lan", { timeoutMs }),
};

/* ---- Mods ------------------------------------------------------------ */
export const blocked = {
  list:    (instanceId: string) => call<BlockedFile[]>("blocked_files", { instanceId }),
  collect: (instanceId: string) => call<BlockedCollected>("collect_blocked_files", { instanceId }),
};

export const mods = {
  search: (query: string, gameVersion: string | null, loader: Loader | null,
           projectType: ProjectType, page: number, sort?: string) =>
            call<{ results: SearchResult[]; total: number }>(
              "search_mods", { query, gameVersion, loader, projectType, page, sort: sort ?? null }), // 0.1.3
  versions: (projectId: string, gameVersion: string | null, loader: Loader | null,
             provider?: string) =>
              call<ModVersion[]>("get_mod_versions", { projectId, gameVersion, loader, provider }), // 0.1.3
  install:  (instanceId: string, versionId: string, provider?: string) =>
              call<InstalledMod>("install_mod", { instanceId, versionId, provider }),  // 0.1.3
  installShader: (instanceId: string, versionId: string) =>
              call<string>("install_shader_pack", { instanceId, versionId }),
  installed:(instanceId: string) => call<InstalledMod[]>("list_instance_mods", { instanceId }), // 0.1.3
  remove:   (instanceId: string, modFilename: string) =>
              call<void>("remove_mod", { instanceId, modFilename }),                   // 0.1.3
  groups:   (instanceId: string) => call<Record<string, string>>("list_mod_groups", { instanceId }),
  setGroup: (instanceId: string, key: string, group: string) =>
    call<Record<string, string>>("set_mod_group", { instanceId, key, group }),
  toggle:   (instanceId: string, modFilename: string) =>
              call<void>("toggle_mod", { instanceId, modFilename }),                   // 0.1.3
  addLocal: (instanceId: string, sourcePath: string) =>
              call<void>("add_local_mod", { instanceId, sourcePath }),                 // 0.1.3

  /** Plant eine Installation samt Abhaengigkeiten, bevor etwas geschrieben wird. */
  resolve:  (instanceId: string, versionId: string) =>
              call<ResolvePlan>("resolve_mod_install", { instanceId, versionId }),
  applyPlan:(instanceId: string, versionIds: string[]) =>
              call<void>("apply_mod_plan", { instanceId, versionIds }),
  checkUpdates: (instanceId: string) => call<InstalledMod[]>("check_mod_updates", { instanceId }),
  updateAll:    (instanceId: string) => call<void>("update_all_mods", { instanceId }),
  projectInfo:  (provider: string, projectId: string) =>
                  call<SearchResult>("get_project_info", { provider, projectId }),
};

/* ---- Modpacks -------------------------------------------------------- */
export const modpacks = {
  preview: (path: string) => call<{ name: string; version: string; mod_count: number }>(
                               "preview_modpack", { path }),                           // 0.1.3
  import:  (path: string) => call<Instance>("import_modpack", { path }),               // 0.1.3
  /** Dateiauswahl für ein .mrpack oder CurseForge-.zip; null bei Abbruch. */
  pick:    () => call<string | null>("pick_modpack_file"),
  /** Modpack-Fassung von Modrinth als neue Instanz anlegen. */
  installModrinth: (versionId: string) => call<Instance>("install_modrinth_modpack", { versionId }),
  /** Schreibt ein .mrpack in den Downloads-Ordner (Import in der Modrinth App); gibt den Pfad zurück. */
  exportModrinth: (instanceId: string) => call<string>("export_for_modrinth", { instanceId }),
  export:  (instanceId: string, options: Record<string, unknown>, outputPath: string) =>
             call<void>("export_modpack", { instanceId, options, outputPath }),         // 0.1.3
};

/* ---- Server ---------------------------------------------------------- */
export const servers = {
  list:   () => call<SavedServer[]>("list_servers"),                                   // 0.1.3
  save:   (name: string, address: string) => call<SavedServer>("save_server", { name, address }), // 0.1.3
  remove: (id: string) => call<void>("delete_server", { id }),                          // 0.1.3
  ping:   (address: string) => call<ServerStatus>("ping_server", { address }),          // 0.1.3
  overview: () => call<ServerOverview>("server_overview"),
  /** `instanceId`: undefined = unverändert, null = wieder dem Launcher überlassen. */
  update: (id: string, patch: { instanceId?: string | null; favorite?: boolean }) =>
    call<void>("update_server", {
      id, favorite: patch.favorite,
      instanceId: patch.instanceId === undefined ? undefined : patch.instanceId ?? "",
    }),
};

/* ---- Entdecken ------------------------------------------------------- */
export const discover = {
  page:     (provider: string, projectId: string) =>
              call<ProjectPage>("get_project_page", { provider, projectId }),
  /** Welche Mods der Instanz es schon fuer `target` gibt. */
  radar:    (instanceId: string, target: string) =>
              call<RadarReport>("upgrade_radar", { instanceId, target }),
  suggest:  (ids: string[]) => call<SearchResult[]>("suggest_projects", { ids }),
  watches:  () => call<Watch[]>("list_watches"),
  watch:    (watch: Watch) => call<Watch[]>("add_watch", { watch }),
  unwatch:  (provider: string, projectId: string, instanceId: string) =>
              call<Watch[]>("remove_watch", { provider, projectId, instanceId }),
  /** Gibt die Eintraege zurueck, die bei diesem Lauf fertig wurden. */
  checkWatches: () => call<Watch[]>("check_watches"),
};

/* ---- Einstellungen und Aktualisierung -------------------------------- */
export const settings = {
  get:  () => call<Config>("get_config"),                                              // 0.1.3
  save: (config: Config) => call<void>("save_config", { config }),                      // 0.1.3
};

export const updater = {
  check:   () => call<UpdateInfo | null>("check_for_update"),                          // 0.1.3
  /** Nur herunterladen, Pfad der fertigen Datei zurueck -- fuer
      Installationen, die sich nicht selbst einspielen koennen. */
  install: (url: string, filename?: string) =>
    call<string>("download_and_install_update", { url, filename }),                     // 0.1.3
  /** Laedt, prueft und spielt ein; der Launcher beendet sich danach und
      startet in der neuen Fassung wieder. */
  apply:   () => call<void>("apply_update"),
  version: () => call<string>("app_version"),
};

/* ---- Assistent -------------------------------------------------------- */
/* Optional. Ohne hinterlegten Schlüssel meldet jede Funktion null, und die
   Oberfläche bleibt bei Regeltafel und Stichwortsuche. */
export const ai = {
  status: () => call<AiStatus>("ai_status"),
  setKey: (key: string | null) => call<AiStatus>("ai_set_key", { key }),
  models: () => call<AiModel[]>("ai_list_models"),
  setModel: (model: string) => call<void>("ai_set_model", { model }),
  /** Übersetzt einen Wunsch in Suchanfragen. */
  interpret: (wish: string) => call<SearchIntent | null>("ai_interpret_search", { wish }),
  explainConflict: (facts: string) =>
                     call<ConflictExplanation | null>("ai_explain_conflict", { facts }),
};

/* ---- CurseForge --------------------------------------------------------- */
export interface CurseforgeStatus { configured: boolean; key_hint: string | null; from_env: boolean }
export const curseforge = {
  status: () => call<CurseforgeStatus>("curseforge_status"),
  setKey: (key: string | null) => call<CurseforgeStatus>("curseforge_set_key", { key }),
};

/* ---- Sicherheit ---------------------------------------------------------
   Pflichtpruefung vor jedem Start (siehe launch::start im Backend). Warnt
   standardmaessig, statt zu blockieren -- ein einzelner Fehlalarm soll nie
   versehentlich das Spiel aussperren.                                    */
export type SecurityMode = "warn" | "block";

export interface ScanSummary {
  instance_id: string;
  checked_at: string;
  files: number;
  risk: number;
  warn: number;
  verified: number;
}

export interface SecurityStatus {
  virustotal_configured: boolean;
  virustotal_key_hint: string | null;
  clamav_available: boolean;
  defender_available: boolean;
  platform: string;
  mode: SecurityMode;
  auto_scan: boolean;
  known_files: number;
  allowed: number;
  quarantined: number;
  scans: ScanSummary[];
}

export type FindingLevel = "info" | "warn" | "risk";

export interface Finding {
  level: FindingLevel;
  title: string;
  detail: string;
  at: string | null;
}

export interface FileOrigin {
  source: string;
  project_id: string;
  title: string;
  icon_url: string | null;
}

export interface FileVerdict {
  sha1: string;
  filename: string;
  /** Zählt beim Spielstart als Fund. */
  flagged: boolean;
  /** Urteil von VirusTotal/ClamAV. */
  reason: string;
  checked_at: string;
  allowed: boolean;
  findings: Finding[];
  origin: FileOrigin | null;
  level: "ok" | FindingLevel;
  origin_checked: boolean;
  external_checked: boolean;
  external_flagged: boolean;
}

export interface InstanceReport {
  instance_id: string;
  name: string;
  files: FileVerdict[];
  checked_at: string;
}

export interface QuarantineEntry {
  id: string;
  instance_id: string;
  instance_name: string;
  filename: string;
  sha1: string;
  reason: string;
  moved_at: string;
}

export const security = {
  status: () => call<SecurityStatus>("security_status"),
  setKey: (key: string | null) => call<SecurityStatus>("security_set_key", { key }),
  setMode: (mode: SecurityMode) => call<void>("security_set_mode", { mode }),
  setAutoScan: (enabled: boolean) => call<void>("security_set_auto_scan", { enabled }),
  scanInstance: (instanceId: string) => call<FileVerdict[]>("security_scan_instance", { instanceId }),
  report: (instanceId: string) => call<InstanceReport>("security_report", { instanceId }),
  reportAll: () => call<InstanceReport[]>("security_report_all"),
  history: () => call<FileVerdict[]>("security_history"),
  allowHash: (sha1: string, allowed = true) => call<void>("security_allow_hash", { sha1, allowed }),
  resetCache: () => call<void>("security_reset_cache"),
  uploadUnknown: (instanceId: string, filename: string) =>
                   call<void>("security_upload_unknown", { instanceId, filename }),
  quarantine: {
    list: () => call<QuarantineEntry[]>("security_quarantine_list"),
    add: (instanceId: string, filename: string, reason: string) =>
           call<QuarantineEntry>("security_quarantine", { instanceId, filename, reason }),
    restore: (id: string) => call<QuarantineEntry>("security_quarantine_restore", { id }),
    remove: (id: string) => call<void>("security_quarantine_delete", { id }),
  },
};

/* ---- Bedrock ------------------------------------------------------------ */
export const bedrock = {
  status: () => call<BedrockStatus>("bedrock_status"),
  openUi: () => call<void>("bedrock_open_ui"),
  listVersions: () => call<BedrockVersion[]>("bedrock_list_versions"),
  listInstances: () => call<BedrockInstance[]>("bedrock_list_instances"),
  createInstance: (name: string, versionDirName: string) =>
                    call<BedrockInstance>("bedrock_create_instance", { name, versionDirName }),
  start: (instanceId: string) => call<RunningBedrockInstance>("bedrock_start", { instanceId }),
  stop: (instanceId: string) => call<void>("bedrock_stop", { instanceId }),
  running: () => call<RunningBedrockInstance[]>("bedrock_running"),
};

/* ---- Instanz-Assistent ------------------------------------------------ */
/* Höchstens zwei Modellanfragen: Fragebogen zuschneiden, Plan begründen.
   Gesucht wird dazwischen ohne Modell. Ohne Schlüssel läuft alles über den
   festen Katalog — dann fehlen nur die Begründungen. */
export const assistant = {
  start: (goal: string, model?: string, research?: boolean) =>
           call<AssistantSession>("assistant_start", { goal, model, research }),
  load: (sessionId: string) => call<AssistantSession>("assistant_load", { sessionId }),
  openSessions: () => call<AssistantSession[]>("assistant_open_sessions"),
  discard: (sessionId: string) => call<void>("assistant_discard", { sessionId }),
  answer: (sessionId: string, questionId: string, choices: string[]) =>
            call<AssistantSession>("assistant_answer", { sessionId, questionId, choices }),
  candidates: (sessionId: string) =>
                call<AssistantSession>("assistant_candidates", { sessionId }),
  select: (sessionId: string, projectIds: string[]) =>
            call<AssistantSession>("assistant_select", { sessionId, projectIds }),
  plan: (sessionId: string, name?: string, model?: string) =>
          call<AssistantSession>("assistant_plan", { sessionId, name, model }),
  apply: (sessionId: string) => call<Instance>("assistant_apply", { sessionId }),
  understand: (goal: string) => call<Understanding>("assistant_understand", { goal }),
  back: (sessionId: string) => call<AssistantSession>("assistant_back", { sessionId }),
  reopen: (sessionId: string, questionId: string) =>
            call<AssistantSession>("assistant_reopen", { sessionId, questionId }),
};

/* ---- Spielerprofil ---------------------------------------------------- */
export const profile = {
  get: () => call<PlayerProfile>("player_profile"),
  forget: () => call<void>("player_profile_forget"),
  /** Dateiauswahl; leer bei Abbruch. */
  importStats: () => call<string[]>("player_profile_import"),
  unimport: (label: string) => call<void>("player_profile_unimport", { label }),
};

/* ---- Rust-Edition (Horizon) ------------------------------------------- */
export const rust = {
  status: (variant: RustVariant) => call<RustStatus>("rust_status", { variant }),
  build: (variant: RustVariant) => call<void>("rust_build", { variant }),
  prepare: (variant: RustVariant) => call<void>("rust_prepare", { variant }),
  listInstances: (variant: RustVariant) => call<RustInstance[]>("rust_list_instances", { variant }),
  createInstance: (variant: RustVariant, name: string, quickServer?: string) =>
    call<RustInstance>("rust_create_instance", { variant, name, quickServer }),
  updateInstance: (variant: RustVariant, instanceId: string,
                   patch: { name?: string; quickServer?: string; quickWorld?: string; fullscreen?: boolean; jvmHeapMb?: number }) =>
    call<RustInstance>("rust_update_instance", { variant, instanceId, ...patch }),
  deleteInstance: (variant: RustVariant, instanceId: string) => call<void>("rust_delete_instance", { variant, instanceId }),
  start: (variant: RustVariant, instanceId: string) => call<RunningRustInstance>("rust_start", { variant, instanceId }),
  stop: (instanceId: string) => call<void>("rust_stop", { instanceId }),
  running: () => call<RunningRustInstance[]>("rust_running"),
};

/* ---- BHH: Fabric-Mods ---------------------------------------------------- */
export const bhh = {
  listMods: (instanceId: string) => call<FabricMod[]>("bhh_list_mods", { instanceId }),
  addMod: (instanceId: string, path: string) => call<FabricMod>("bhh_add_mod", { instanceId, path }),
  pickMods: (instanceId: string) => call<FabricMod[]>("bhh_pick_mods", { instanceId }),
  removeMod: (instanceId: string, file: string) => call<void>("bhh_remove_mod", { instanceId, file }),
  openModsDir: (instanceId: string) => call<void>("bhh_open_mods_dir", { instanceId }),
};

/* ---- Horizon: eigene Mods (.hmod/.hnmod) ---------------------------------- */
export interface HorizonMod {
  file: string;
  kind: "content" | "native";
  id: string;
  name: string;
  version: string;
  description: string;
  authors: string[];
  capabilities: string[];
  enabled: boolean;
  size_bytes: number;
  problem: string;
}
export const horizonMods = {
  list:    (instanceId: string) => call<HorizonMod[]>("horizon_list_mods", { instanceId }),
  set:     (instanceId: string, modId: string, enabled: boolean) => call<void>("horizon_set_mod", { instanceId, modId, enabled }),
  pick:    (instanceId: string) => call<HorizonMod[]>("horizon_pick_mods", { instanceId }),
  remove:  (instanceId: string, file: string) => call<void>("horizon_remove_mod", { instanceId, file }),
  openDir: (instanceId: string) => call<void>("horizon_open_mods_dir", { instanceId }),
};

/* ---- Ereignisse ------------------------------------------------------ */
export const events = {
  downloadProgress: (h: (p: Progress) => void) => on<Progress>("download-progress", h),         // 0.1.3
  modpackProgress:  (h: (p: Progress) => void) => on<Progress>("modpack-download-progress", h), // 0.1.3
  updateProgress:   (h: (p: Progress) => void) => on<Progress>("update-download-progress", h),  // 0.1.3
  instanceStopped:  (h: (p: { instance_id: string; exit_code: number }) => void) =>
                      on("instance-stopped", h),                                                // 0.1.3
  bedrockInstanceStopped: (h: (p: { instance_id: string; exit_code: number }) => void) =>
                      on("bedrock-instance-stopped", h),
  rustInstanceStopped: (h: (p: { instance_id: string; exit_code: number; played_seconds: number; crash_report: string | null }) => void) =>
                      on("rust-instance-stopped", h),
  rustBuild:   (h: (p: RustBuildEvent) => void) => on<RustBuildEvent>("rust-build", h),
  rustPrepareProgress: (h: (p: Progress) => void) => on<Progress>("rust-prepare-progress", h),
  rustLogLine: (h: (p: { instance_id: string; line: string }) => void) => on("rust-log-line", h),
  updateAvailable:  (h: (p: { version: string }) => void) => on("update-available", h),         // 0.1.3
  logLine:     (h: (p: { instance_id: string; line: string }) => void) => on("log-line", h),
  telemetry:   (h: (p: Telemetry) => void) => on<Telemetry>("telemetry", h),
  crashed:     (h: (p: CrashReport) => void) => on<CrashReport>("instance-crashed", h),
  aiLog:       (h: (p: AiLogEvent) => void) => on<AiLogEvent>("assistant-ai-log", h),
};
