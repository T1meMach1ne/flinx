export type FlinxMode = "launcher" | "clipboard" | "settings";

export interface DbStats {
  clipboard_count: number;
  snippet_count: number;
  db_path: string;
}

export interface ShortcutConfig {
  launcher: string;
  clipboard: string;
  quick_switch: string;
  paste_stack: string;
  selection: string;
  ocr: string;
  qr: string;
}

export interface WebSearchEngine {
  keyword: string;
  name: string;
  url_template: string;
}

export interface WebSearchMatch {
  engine_name: string;
  keyword: string;
  query: string;
  url: string;
}

export interface ActiveTimerState {
  id: number;
  label: string;
  ends_at_ms: number;
}

export interface PasteStackItem {
  id: number;
  kind: string;
  preview: string;
  content: string;
}

export interface PasteStackSnapshot {
  recording: boolean;
  items: PasteStackItem[];
}

export interface AppStatus {
  version: string;
  db: DbStats;
  portable_mode: boolean;
  autostart_enabled: boolean;
  indexed_apps: number;
  indexed_projects: number;
  indexed_ide_projects?: number;
  indexed_bookmarks?: number;
  indexed_files?: number;
  indexing_files?: boolean;
  index_duration_ms?: number;
  memory_mb?: number;
  shortcut_conflicts?: string[];
  theme?: "dark" | "light" | "system";
  privacy_mask?: boolean;
  panel_opacity?: number;
  text_expander_enabled?: boolean;
  shortcuts?: ShortcutConfig;
  paste_stack_count?: number;
  paste_stack_recording?: boolean;
  active_timer?: ActiveTimerState | null;
  active_file_dialog?: boolean;
  webdav_last_sync_status?: string | null;
}

export interface CustomRedactRule {
  name: string;
  pattern: string;
  replacement: string;
}

export interface WebDavConfig {
  url: string;
  username: string;
  password: string;
  passphrase: string;
  auto_sync: boolean;
  last_sync_at?: number | null;
  last_sync_status?: string | null;
}

export interface SyncImportSummary {
  settings_restored: number;
  snippets_merged: number;
  scripts_merged: number;
  pinned_merged: number;
}

export interface WebDavPullResponse {
  summary: SyncImportSummary;
  encrypted: boolean;
  remote_exported_at: number;
}

export interface UpdateAssetInfo {
  name: string;
  url: string;
  sha256?: string | null;
  size?: number | null;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  tag: string;
  published_at?: string | null;
  notes: string;
  release_url: string;
  platform_key: string;
  asset?: UpdateAssetInfo | null;
  checked_at: number;
}

export interface UpdateProgressEvent {
  stage: "downloading" | "verifying" | "installing" | "ready" | "error" | string;
  downloaded_bytes: number;
  total_bytes?: number | null;
  percent: number;
  message: string;
}

export interface UpdateInstallResult {
  action: string;
  file_path: string;
  message: string;
}

export interface FlinxSettings {
  max_history: number;
  image_cache_max_mb: number;
  ignored_apps: string[];
  workspace_roots: string[];
  custom_redact_rules: CustomRedactRule[];
  autostart: boolean;
  portable_mode: boolean;
  shortcuts: ShortcutConfig;
  theme: "dark" | "light" | "system";
  privacy_mask: boolean;
  web_search_engines: WebSearchEngine[];
  webdav: WebDavConfig;
  text_expander_enabled: boolean;
  text_expander_prefix: string;
  panel_opacity: number;
  auto_check_updates: boolean;
  update_mirror: string;
  everything_enabled?: boolean;
  everything_cli_path?: string;
}

export interface SaveSettingsResponse {
  settings: FlinxSettings;
  shortcut_conflicts: string[];
}

export interface ClipboardItem {
  id: number;
  kind: "text" | "code" | "image" | "file";
  content: string;
  preview: string;
  content_hash: string;
  source_app: string | null;
  pinned: boolean;
  tag?: string | null;
  created_at: number;
  updated_at: number;
}

export interface RedactResult {
  redacted: string;
  hit_count: number;
  matched_rules: string[];
}

export type TransformAction =
  | "json_pretty"
  | "json_minify"
  | "base64_encode"
  | "base64_decode"
  | "url_encode"
  | "url_decode"
  | "timestamp_to_date"
  | "date_to_timestamp"
  | "trim_lines"
  | "unique_lines"
  | "remove_blank_lines"
  | "uppercase"
  | "lowercase"
  | "sha256";

export interface TransformOption {
  action: TransformAction;
  label: string;
  recommended: boolean;
}

export interface QuickUtilityResult {
  label: string;
  value: string;
  subtitle?: string | null;
}

export interface PortInfo {
  port: number;
  protocol: string;
  local_addr: string;
  pid: number;
  process_name: string;
  memory_mb: number;
}

export interface ProcessEntry {
  pid: number;
  name: string;
  memory_mb: number;
  exe_path?: string | null;
  cmd_preview?: string | null;
  score?: number;
  matched_indices?: number[];
}

export interface FilePreview {
  path: string;
  name: string;
  is_dir: boolean;
  size_bytes: number;
  modified_at?: number | null;
  kind: "text" | "image" | "dir" | "binary";
  language?: string | null;
  text_content?: string | null;
  line_count?: number | null;
  truncated: boolean;
  image_data_url?: string | null;
  image_width?: number | null;
  image_height?: number | null;
  dir_entries: string[];
  dir_total_count?: number | null;
}

export interface AppEntry {
  name: string;
  path: string;
  category: string;
  aliases?: string;
  icon_data_url?: string | null;
  score?: number;
  matched_indices?: number[];
}

export interface GitProject {
  name: string;
  path: string;
  parent: string;
  score?: number;
  matched_indices?: number[];
}

export interface IdeProject {
  name: string;
  path: string;
  parent: string;
  ide: string;
  ide_label: string;
  score?: number;
  matched_indices?: number[];
}

export interface BookmarkEntry {
  title: string;
  url: string;
  browser: string;
  folder: string;
  score?: number;
  matched_indices?: number[];
}

export interface WindowEntry {
  hwnd: number;
  title: string;
  process_name: string;
  pid: number;
  is_topmost: boolean;
  is_minimized: boolean;
  score?: number;
  matched_indices?: number[];
}

export interface SystemCommandEntry {
  id: string;
  title: string;
  subtitle: string;
  keywords: string;
  score?: number;
  matched_indices?: number[];
}

export interface ParsedTimerSpec {
  seconds: number;
  label: string;
  display: string;
}

export interface FileEntry {
  name: string;
  path: string;
  parent: string;
  is_dir: boolean;
  score?: number;
  matched_indices?: number[];
}

export interface GrepMatch {
  path: string;
  file_name: string;
  rel_path: string;
  line_number: number;
  line_text: string;
  match_start: number;
  match_end: number;
}

export interface Snippet {
  id: number;
  title: string;
  keyword: string | null;
  body: string;
  category: string;
  usage_count: number;
  created_at: number;
  updated_at: number;
  score?: number;
  matched_indices?: number[];
}

export interface UpsertSnippetInput {
  id: number | null;
  title: string;
  keyword: string | null;
  body: string;
  category: string;
}

export interface ScriptCommand {
  id: number;
  title: string;
  keyword: string | null;
  shell: string;
  script: string;
  working_dir: string | null;
  mode?: "text" | "script_filter" | string;
  created_at: number;
  updated_at: number;
  score?: number;
  matched_indices?: number[];
  args?: string | null;
  rendered_preview?: string | null;
  source?: "db" | "plugin" | string;
  plugin_id?: string | null;
  live_query?: boolean;
}

export interface LocalPlugin {
  id: string;
  title: string;
  keyword: string;
  description?: string | null;
  shell: string;
  mode: "script_filter" | "text" | string;
  plugin_dir: string;
  resolved_script: string;
  resolved_working_dir?: string | null;
  live_query: boolean;
}

export type PluginLoadErrorKind =
  | "missing_manifest"
  | "read_manifest_failed"
  | "invalid_json"
  | "missing_required_fields"
  | "duplicate_id"
  | "invalid_entry_path"
  | "path_traversal"
  | "empty_script";

export interface PluginLoadError {
  dir_name: string;
  plugin_dir: string;
  kind: PluginLoadErrorKind | string;
  message: string;
}

export interface LocalPluginsScanResult {
  plugins: LocalPlugin[];
  errors: PluginLoadError[];
}

export interface ScriptPreset {
  title: string;
  keyword: string;
  shell: string;
  script: string;
  description: string;
  mode?: "text" | "script_filter" | string;
}

export interface ScriptFilterItem {
  id: string;
  title: string;
  subtitle: string;
  arg: string;
  action: "copy" | "paste" | "open_url" | "open_path" | string;
  badge?: string | null;
  secondary_action?: "copy" | "paste" | "open_url" | "open_path" | string | null;
  secondary_arg?: string | null;
  secondary_label?: string | null;
}

export interface ScriptFilterResult {
  items: ScriptFilterItem[];
  duration_ms: number;
  stderr: string;
}

export interface ScriptRunResult {
  exit_code: number;
  stdout: string;
  stderr: string;
  duration_ms: number;
}

export interface LauncherSearchResult {
  utilities: QuickUtilityResult[];
  ports: PortInfo[];
  processes?: ProcessEntry[];
  snippets: Snippet[];
  scripts?: ScriptCommand[];
  apps: AppEntry[];
  projects: GitProject[];
  ide_projects?: IdeProject[];
  bookmarks?: BookmarkEntry[];
  windows?: WindowEntry[];
  system_commands?: SystemCommandEntry[];
  timer_spec?: ParsedTimerSpec | null;
  files: FileEntry[];
  grep_matches?: GrepMatch[];
  web_match?: WebSearchMatch | null;
  indexed_files?: number;
  indexing_files?: boolean;
  active_file_dialog?: boolean;
}

export interface ImageMetadata {
  path: string;
  file_name: string;
  width: number;
  height: number;
  format: string;
  size_bytes: number;
  preview_data_url: string;
}

export interface ImageCacheStats {
  file_count: number;
  total_bytes: number;
  max_bytes: number;
}

export interface ImageCacheCleanupResult {
  removed_files: number;
  freed_bytes: number;
  remaining_files: number;
  remaining_bytes: number;
}
