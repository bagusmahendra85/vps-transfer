<script lang="ts">
  import { formatBytes, formatEta, formatSpeed } from "../format";
  import type {
    SshProfile,
    TerminalLine,
    TerminalLogLevel,
    TransferDirection,
    TransferProgressEvent,
  } from "../types";

  interface Props {
    profile: SshProfile | null;
    progress: TransferProgressEvent | null;
    lines: TerminalLine[];
    direction: TransferDirection;
    onCancel: () => void;
    onDismissHud: () => void;
    onClearLogs: () => void;
  }

  let {
    profile,
    progress,
    lines,
    direction,
    onCancel,
    onDismissHud,
    onClearLogs,
  }: Props = $props();

  let logContainer: HTMLDivElement | undefined = $state();
  let autoScroll = $state(true);
  let copied = $state(false);

  const isActive = $derived(
    progress?.status === "connecting" ||
      progress?.status === "scanning" ||
      progress?.status === "running"
  );

  const overallPct = $derived(
    progress && progress.total_bytes > 0
      ? Math.min(100, Math.round((progress.transferred_bytes / progress.total_bytes) * 100))
      : progress?.status === "completed"
        ? 100
        : 0
  );

  const filePct = $derived(
    progress && progress.current_file_total > 0
      ? Math.min(
          100,
          Math.round((progress.current_file_bytes / progress.current_file_total) * 100)
        )
      : 0
  );

  const promptHost = $derived(
    profile ? `${profile.user}@${profile.hostname}` : "vps-transfer"
  );

  const tagLabels: Record<TerminalLogLevel, string> = {
    uploaded: "UPLOAD",
    downloaded: "DOWNLD",
    skipped: "SKIP  ",
    error: "ERR   ",
    info: "INFO  ",
    ok: "OK    ",
  };

  $effect(() => {
    if (autoScroll && lines.length >= 0 && logContainer) {
      logContainer.scrollTop = logContainer.scrollHeight;
    }
  });

  async function copyLogs() {
    if (lines.length === 0) return;
    const text = lines
      .map((l) => {
        const tag = `[${tagLabels[l.level].trim()}]`;
        return l.file
          ? `${l.timestamp} ${tag} ${l.file} — ${l.message}`
          : `${l.timestamp} ${tag} ${l.message}`;
      })
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // Clipboard API may be unavailable in restricted contexts
    }
  }
</script>

<section class="terminal-pane" aria-label="Terminal log stream">
  <header class="term-header">
    <div class="term-title">
      <span class="term-dot" class:is-live={isActive} aria-hidden="true"></span>
      <svg
        width="14"
        height="14"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <polyline points="4 17 10 11 4 5" />
        <line x1="12" x2="20" y1="19" y2="19" />
      </svg>
      <span class="term-name mono">sftp-stream</span>
      <span class="term-target mono" title={promptHost}>{promptHost}</span>
    </div>

    <div class="term-tools">
      <button
        type="button"
        class="term-btn"
        class:active={autoScroll}
        onclick={() => (autoScroll = !autoScroll)}
        title={autoScroll ? "Auto-scroll enabled" : "Auto-scroll paused"}
        aria-pressed={autoScroll}
      >
        <svg
          width="13"
          height="13"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <path d="M12 5v14" />
          <path d="m19 12-7 7-7-7" />
        </svg>
        <span>Follow</span>
      </button>

      <button
        type="button"
        class="term-btn"
        onclick={copyLogs}
        disabled={lines.length === 0}
        title="Copy terminal output"
        aria-label="Copy terminal output"
      >
        <svg
          width="13"
          height="13"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <rect width="14" height="14" x="8" y="8" rx="2" ry="2" />
          <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
        </svg>
        <span>{copied ? "Copied" : "Copy"}</span>
      </button>

      <button
        type="button"
        class="term-btn"
        onclick={onClearLogs}
        disabled={lines.length === 0}
        title="Clear terminal output"
        aria-label="Clear terminal output"
      >
        <svg
          width="13"
          height="13"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <path d="M3 6h18" />
          <path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" />
          <path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" />
        </svg>
        <span>Clear</span>
      </button>
    </div>
  </header>

  {#if progress}
    <div class="term-hud" aria-live="polite" aria-label="Transfer progress">
      <div class="hud-top">
        <div class="hud-status">
          <span class="status-pill status-{progress.status}">
            {progress.status === "running"
              ? direction === "upload"
                ? "Uploading"
                : "Downloading"
              : progress.status.charAt(0).toUpperCase() + progress.status.slice(1)}
          </span>
          <span class="hud-bytes mono">
            {formatBytes(progress.transferred_bytes)} / {formatBytes(progress.total_bytes)}
          </span>
        </div>

        <div class="hud-metrics mono">
          <span>{progress.files_done}/{progress.files_total} files</span>
          <span class="sep">·</span>
          <span>{formatSpeed(progress.speed_bps)}</span>
          <span class="sep">·</span>
          <span>ETA {formatEta(progress.eta_seconds)}</span>
        </div>

        <div class="hud-actions">
          {#if isActive}
            <button type="button" class="hud-cancel" onclick={onCancel}>Cancel</button>
          {:else}
            <button
              type="button"
              class="hud-dismiss"
              onclick={onDismissHud}
              title="Dismiss progress bar"
              aria-label="Dismiss progress bar"
            >
              Hide
            </button>
          {/if}
        </div>
      </div>

      <div class="hud-bars">
        <div class="bar-row">
          <div
            class="track"
            role="progressbar"
            aria-valuenow={overallPct}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-label="Overall transfer progress"
          >
            <div class="fill fill-{progress.status}" style="width: {overallPct}%"></div>
          </div>
          <span class="pct mono">{overallPct}%</span>
        </div>

        {#if progress.current_file}
          <div class="bar-row bar-row-sub">
            <span class="cur-file mono" title={progress.current_file}>
              {progress.current_file}
            </span>
            <div class="track track-sm">
              <div class="fill fill-sub" style="width: {filePct}%"></div>
            </div>
            <span class="pct pct-sm mono">{filePct}%</span>
          </div>
        {/if}
      </div>

      {#if progress.error}
        <div class="hud-error mono" role="alert">{progress.error}</div>
      {/if}
    </div>
  {/if}

  <div class="term-body mono" bind:this={logContainer}>
    {#if lines.length === 0}
      <div class="term-standby">
        <span class="dim">Ready. Test SSH connection or start an upload/download to stream logs.</span>
      </div>
    {:else}
      {#each lines as line (line.id)}
        <div class="term-line">
          <span class="ts">{line.timestamp}</span>
          <span class="tag tag-{line.level}">[{tagLabels[line.level]}]</span>
          {#if line.file}
            <span class="file" title={line.file}>{line.file}</span>
            <span class="msg">— {line.message}</span>
          {:else}
            <span class="msg-main">{line.message}</span>
          {/if}
        </div>
      {/each}
    {/if}

    <div class="term-prompt" aria-hidden="true">
      <span class="prompt-user">{promptHost}</span><span class="prompt-sep">:</span><span class="prompt-path">~</span><span class="prompt-dollar">$</span>
      {#if isActive}
        <span class="prompt-cmd">sftp --{direction} --stream</span>
      {/if}
      <span class="cursor" class:is-busy={isActive}></span>
    </div>
  </div>
</section>

<style>
  .terminal-pane {
    --t-bg: #0b0f17;
    --t-surface: #111827;
    --t-surface-2: #161f30;
    --t-border: #1e293b;
    --t-fg: #e2e8f0;
    --t-muted: #94a3b8;
    --t-dim: #64748b;
    --t-green: #22c55e;
    --t-cyan: #38bdf8;
    --t-amber: #f59e0b;
    --t-red: #f87171;
    --t-blue: #60a5fa;

    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--t-bg);
    color: var(--t-fg);
    border: 0;
    border-radius: 0;
    overflow: hidden;
  }

  .term-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px;
    background: var(--t-surface);
    border-bottom: 1px solid var(--t-border);
    flex-shrink: 0;
  }

  .term-title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    color: var(--t-muted);
  }

  .term-dot {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: var(--t-dim);
    flex-shrink: 0;
  }

  .term-dot.is-live {
    background: var(--t-green);
    box-shadow: 0 0 8px color-mix(in srgb, var(--t-green) 70%, transparent);
    animation: pulse 1.4s ease-in-out infinite;
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.45; }
  }

  .term-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--t-fg);
    white-space: nowrap;
  }

  .term-target {
    font-size: 11.5px;
    color: var(--t-muted);
    background: var(--t-surface-2);
    border: 1px solid var(--t-border);
    padding: 1px 7px;
    border-radius: 5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 220px;
  }

  .term-tools {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .term-btn {
    height: 26px;
    padding: 0 8px;
    font-size: 11.5px;
    font-weight: 500;
    border-radius: 6px;
    background: transparent;
    color: var(--t-muted);
    border: 1px solid transparent;
    gap: 5px;
  }

  .term-btn:hover:not(:disabled) {
    background: var(--t-surface-2);
    color: var(--t-fg);
    border-color: var(--t-border);
  }

  .term-btn.active {
    background: color-mix(in srgb, var(--t-cyan) 14%, transparent);
    color: var(--t-cyan);
    border-color: color-mix(in srgb, var(--t-cyan) 30%, transparent);
  }

  .term-btn:focus-visible {
    outline: 2px solid var(--t-cyan);
    outline-offset: 1px;
  }

  .term-hud {
    background: var(--t-surface);
    border-bottom: 1px solid var(--t-border);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex-shrink: 0;
  }

  .hud-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .hud-status {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .status-pill {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 999px;
    letter-spacing: 0.02em;
    background: var(--t-surface-2);
    color: var(--t-fg);
  }

  .status-running,
  .status-connecting,
  .status-scanning {
    background: color-mix(in srgb, var(--t-blue) 18%, transparent);
    color: var(--t-blue);
  }

  .status-completed {
    background: color-mix(in srgb, var(--t-green) 18%, transparent);
    color: var(--t-green);
  }

  .status-cancelled {
    background: color-mix(in srgb, var(--t-amber) 18%, transparent);
    color: var(--t-amber);
  }

  .status-error {
    background: color-mix(in srgb, var(--t-red) 18%, transparent);
    color: var(--t-red);
  }

  .hud-bytes {
    font-size: 12px;
    color: var(--t-fg);
  }

  .hud-metrics {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--t-muted);
  }

  .sep {
    color: var(--t-dim);
  }

  .hud-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .hud-cancel {
    height: 24px;
    padding: 0 9px;
    font-size: 11.5px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--t-red) 16%, transparent);
    color: var(--t-red);
    border: 1px solid color-mix(in srgb, var(--t-red) 35%, transparent);
  }

  .hud-cancel:hover {
    background: var(--t-red);
    color: #0b0f17;
  }

  .hud-dismiss {
    height: 24px;
    padding: 0 8px;
    font-size: 11.5px;
    border-radius: 6px;
    background: transparent;
    color: var(--t-muted);
  }

  .hud-dismiss:hover {
    background: var(--t-surface-2);
    color: var(--t-fg);
  }

  .hud-bars {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .bar-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .bar-row-sub {
    gap: 8px;
  }

  .cur-file {
    max-width: 48%;
    font-size: 11px;
    color: var(--t-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .track {
    flex: 1;
    height: 6px;
    background: var(--t-surface-2);
    border-radius: 999px;
    overflow: hidden;
  }

  .track-sm {
    height: 4px;
  }

  .fill {
    height: 100%;
    background: var(--t-blue);
    border-radius: 999px;
    transition: width 120ms linear;
  }

  .fill-completed {
    background: var(--t-green);
  }

  .fill-error {
    background: var(--t-red);
  }

  .fill-cancelled {
    background: var(--t-amber);
  }

  .fill-sub {
    background: var(--t-cyan);
  }

  .pct {
    font-size: 11.5px;
    color: var(--t-fg);
    min-width: 34px;
    text-align: right;
  }

  .pct-sm {
    font-size: 11px;
    color: var(--t-muted);
  }

  .hud-error {
    padding: 7px 10px;
    border-radius: 6px;
    font-size: 11.5px;
    color: var(--t-red);
    background: color-mix(in srgb, var(--t-red) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--t-red) 30%, transparent);
  }

  .term-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px 14px;
    font-size: 12.5px;
    line-height: 1.6;
    display: flex;
    flex-direction: column;
    gap: 3px;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }

  .term-standby {
    margin-bottom: 6px;
  }

  .dim {
    color: var(--t-dim);
  }

  .term-line {
    display: flex;
    align-items: baseline;
    gap: 8px;
    word-break: break-word;
  }

  .ts {
    color: var(--t-dim);
    font-size: 11.5px;
    flex-shrink: 0;
    user-select: none;
  }

  .tag {
    font-size: 11.5px;
    font-weight: 600;
    flex-shrink: 0;
    white-space: pre;
    user-select: none;
  }

  .tag-uploaded,
  .tag-downloaded,
  .tag-ok {
    color: var(--t-green);
  }

  .tag-skipped {
    color: var(--t-amber);
  }

  .tag-error {
    color: var(--t-red);
  }

  .tag-info {
    color: var(--t-cyan);
  }

  .file {
    color: var(--t-fg);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .msg {
    color: var(--t-muted);
    flex-shrink: 0;
  }

  .msg-main {
    color: var(--t-fg);
    flex: 1;
    min-width: 0;
  }

  .term-prompt {
    display: flex;
    align-items: center;
    gap: 0;
    margin-top: 6px;
    font-size: 12.5px;
    user-select: none;
  }

  .prompt-user {
    color: var(--t-green);
    font-weight: 600;
  }

  .prompt-sep {
    color: var(--t-dim);
  }

  .prompt-path {
    color: var(--t-blue);
    font-weight: 600;
  }

  .prompt-dollar {
    color: var(--t-muted);
    margin-right: 7px;
  }

  .prompt-cmd {
    color: var(--t-fg);
    margin-right: 6px;
  }

  .cursor {
    display: inline-block;
    width: 7px;
    height: 14px;
    background: var(--t-green);
    vertical-align: middle;
    animation: blink 1.1s steps(2, start) infinite;
  }

  .cursor.is-busy {
    background: var(--t-cyan);
  }

  @keyframes blink {
    to {
      visibility: hidden;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .term-dot.is-live,
    .cursor {
      animation: none;
    }
    .fill {
      transition: none;
    }
  }
</style>
