// The Disk view's side of the backend: the app's commands, or a mock in a plain browser.

import { inApp } from "../api.ts";
import { MockDisk } from "./mock.ts";
import type {
  DiskProcess, DuplicateStatus, Entry, FileFilter, FileHit, FolderView, Growth, Outcome, Plan, RemoveMode, ScanStatus, Suggestion, TraceStatus,
} from "./types.ts";

export interface DiskBackend {
  scanStart(root: string): Promise<void>;
  scanCancel(): Promise<void>;
  scanStatus(): Promise<ScanStatus>;
  chooseFolder(): Promise<string | null>;
  folder(id: number, expand: boolean): Promise<FolderView>;
  search(text: string): Promise<Entry[]>;
  locked(paths: string[]): Promise<string[]>;
  find(path: string): Promise<number | null>;
  files(filter: FileFilter): Promise<FileHit[]>;
  cleanup(): Promise<Suggestion[]>;
  duplicatesStart(): Promise<void>;
  duplicatesCancel(): Promise<void>;
  duplicatesStatus(): Promise<DuplicateStatus>;
  growth(): Promise<Growth | null>;
  historyClear(): Promise<void>;
  plan(paths: string[]): Promise<Plan>;
  execute(token: string, mode: RemoveMode): Promise<Outcome[]>;
  reveal(path: string): Promise<void>;
  quickLook(path: string): Promise<void>;
  openTrash(): Promise<void>;
  openFullAccess(): Promise<void>;
  activity(): Promise<DiskProcess[]>;
  traceStart(language: string): Promise<void>;
  traceStop(): Promise<void>;
  traceRead(): Promise<TraceStatus>;
}

async function tauriDisk(): Promise<DiskBackend> {
  const { invoke } = await import("@tauri-apps/api/core");
  return {
    scanStart: (root) => invoke("disk_scan_start", { root }),
    scanCancel: () => invoke("disk_scan_cancel"),
    scanStatus: () => invoke("disk_scan_status"),
    chooseFolder: () => invoke("disk_choose_folder"),
    folder: (id, expand) => invoke("disk_folder", { id, expand }),
    search: (text) => invoke("disk_search", { text }),
    locked: (paths) => invoke("disk_locked", { paths }),
    find: (path) => invoke("disk_find", { path }),
    files: (filter) => invoke("disk_files", { filter }),
    cleanup: () => invoke("disk_cleanup"),
    duplicatesStart: () => invoke("disk_duplicates_start"),
    duplicatesCancel: () => invoke("disk_duplicates_cancel"),
    duplicatesStatus: () => invoke("disk_duplicates_status"),
    growth: () => invoke("disk_growth"),
    historyClear: () => invoke("disk_history_clear"),
    plan: (paths) => invoke("disk_plan", { paths }),
    execute: (token, mode) => invoke("disk_execute", { token, mode }),
    reveal: (path) => invoke("disk_reveal", { path }),
    quickLook: (path) => invoke("disk_quick_look", { path }),
    openTrash: () => invoke("disk_open_trash"),
    openFullAccess: () => invoke("disk_open_full_access"),
    activity: () => invoke("disk_activity"),
    traceStart: (language) => invoke("disk_trace_start", { language }),
    traceStop: () => invoke("disk_trace_stop"),
    traceRead: () => invoke("disk_trace_read"),
  };
}

let backend: Promise<DiskBackend> | null = null;

export function getDisk(): Promise<DiskBackend> {
  backend ??= inApp ? tauriDisk() : Promise.resolve(new MockDisk());
  return backend;
}
