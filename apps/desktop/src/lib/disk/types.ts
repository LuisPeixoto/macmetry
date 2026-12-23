// Mirrors the Rust side of the Disk view.

export type Category = "apps" | "developer" | "video" | "photos" | "documents" | "caches" | "other" | "system";
export type EntryKind = "folder" | "file" | "small" | "unaccounted";

export interface Entry {
  name: string; kind: EntryKind; id: number | null; path: string; size: number; items: number; modified: number;
  category: Category; cloned: boolean; dataless: boolean; denied: boolean;
}
export interface MapNode { name: string; path: string; id: number | null; kind: EntryKind; size: number; category: Category; children: MapNode[] }
export interface FolderView { id: number; path: string; size: number; crumbs: { id: number; name: string }[]; entries: Entry[]; map: MapNode }
export interface Summary {
  root: string; total: number; items: number; denied: number; unaccounted: number; shared: number;
  volume_total: number | null; volume_free: number | null; scanned_at_ms: number; took_ms: number;
}
export interface ScanStatus { running: boolean; root: string; items: number; bytes: number; seconds: number; current: string; error: string | null; result: Summary | null }
export interface FileFilter { category: Category | null; min_size: number; older_than_days: number | null }
export interface FileHit { path: string; size: number; modified: number; category: Category; cloned: boolean }
export type Rule = "rust_target" | "node_modules" | "derived_data" | "simulators" | "old_installers" | "app_caches";
export interface Suggestion { rule: Rule; safe: boolean; size: number; items: { path: string; size: number }[] }
export interface DuplicateGroup { size: number; copies: { path: string; cloned: boolean; modified: number }[] }
export interface DuplicateStatus { running: boolean; read: number; groups: DuplicateGroup[] | null }
export interface Growth { since_ms: number; total_change: number; folders: { path: string; change: number; size: number }[] }
export type Refusal = "missing" | "invalid" | "protected" | "holds_protected" | "volume" | "changed";
export interface Plan { token: string; items: { path: string; folder: boolean; size: number; items: number }[]; size: number; count: number; refused: [string, Refusal][] }
export type RemoveMode = "trash" | "permanent";
export interface Outcome { path: string; error: string | null; refusal: Refusal | null; size: number }
export type Service = "spotlight" | "time_machine" | "photos" | "icloud" | "kernel" | "security" | "file_events" | "software_update" | "media_analysis";
export interface DiskProcess { title: string; name: string; pid: number; processes: number; service: Service | null; read_bps: number; write_bps: number; files: string[] }
export interface FileEvent { time: string; process: string; op: "read" | "write"; source: "disk" | "cache"; bytes: number; path: string; service: Service | null }
export interface TraceStatus { running: boolean; left: number; events: FileEvent[]; error: string | null; end: "cancelled" | "time_up" | "stopped" | null }
