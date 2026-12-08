export interface SshProfile {
  id: string;
  name: string;
  hostname: string;
  port: number;
  user: string;
  identity_file: string;
  source: "ssh_config" | "custom";
}

export interface SshKeyEntry {
  name: string;
  path: string;
}

export interface SshDiscovery {
  profiles: SshProfile[];
  keys: SshKeyEntry[];
  ssh_dir: string;
}

export interface RemoteEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  modified: number | null;
}

export interface RemoteListResult {
  current_path: string;
  entries: RemoteEntry[];
}

export type TransferDirection = "upload" | "download";
export type ConflictPolicy = "overwrite" | "skip";

export type TerminalLogLevel =
  | "uploaded"
  | "downloaded"
  | "skipped"
  | "error"
  | "info"
  | "ok";

export interface TerminalLine {
  id: number;
  timestamp: string;
  level: TerminalLogLevel;
  file?: string;
  message: string;
}

export interface TransferLogEntry {
  file: string;
  action: "uploaded" | "downloaded" | "skipped" | "error" | "info";
  bytes: number;
  message: string;
}

export interface TransferProgressEvent {
  transfer_id: string;
  status: "connecting" | "scanning" | "running" | "completed" | "cancelled" | "error";
  current_file: string;
  current_file_bytes: number;
  current_file_total: number;
  transferred_bytes: number;
  total_bytes: number;
  files_done: number;
  files_total: number;
  speed_bps: number;
  eta_seconds: number | null;
  log_entry: TransferLogEntry | null;
  error: string | null;
}
