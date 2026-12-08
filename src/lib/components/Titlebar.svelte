<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";

  export type ThemeMode = "system" | "light" | "dark";

  interface Props {
    themeMode: ThemeMode;
    onThemeChange: (mode: ThemeMode) => void;
  }

  let { themeMode, onThemeChange }: Props = $props();

  let isMaximized = $state(false);
  let appWindow: ReturnType<typeof getCurrentWindow> | null = null;

  onMount(() => {
    let unlisten: (() => void) | undefined;

    try {
      appWindow = getCurrentWindow();
      appWindow.isMaximized().then((v) => {
        isMaximized = v;
      });
      appWindow
        .onResized(async () => {
          if (appWindow) {
            isMaximized = await appWindow.isMaximized();
          }
        })
        .then((fn) => {
          unlisten = fn;
        });
    } catch {
      // Running outside Tauri webview (e.g. browser preview)
    }

    return () => {
      if (unlisten) unlisten();
    };
  });

  async function minimizeWindow() {
    await appWindow?.minimize();
  }

  async function toggleMaximizeWindow() {
    await appWindow?.toggleMaximize();
    if (appWindow) {
      isMaximized = await appWindow.isMaximized();
    }
  }

  async function closeWindow() {
    await appWindow?.close();
  }
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="tb-left" data-tauri-drag-region>
    <img
      class="tb-logo"
      src="/titlebar-icon.png"
      alt=""
      width="20"
      height="20"
      draggable="false"
      aria-hidden="true"
      data-tauri-drag-region
    />
    <span class="tb-title" data-tauri-drag-region>VPS Transfer</span>
    <span class="tb-badge mono" data-tauri-drag-region>SFTP</span>
  </div>

  <div class="tb-spacer" data-tauri-drag-region></div>

  <div class="tb-right">
    <div class="theme-switch" role="group" aria-label="Theme mode">
      <button
        type="button"
        class="theme-btn"
        class:active={themeMode === "system"}
        onclick={() => onThemeChange("system")}
        title="System theme"
        aria-label="System theme"
      >
        <svg
          width="12"
          height="12"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <rect width="20" height="14" x="2" y="3" rx="2" />
          <line x1="8" x2="16" y1="21" y2="21" />
          <line x1="12" x2="12" y1="17" y2="21" />
        </svg>
        <span>Auto</span>
      </button>
      <button
        type="button"
        class="theme-btn"
        class:active={themeMode === "light"}
        onclick={() => onThemeChange("light")}
        title="Light theme"
        aria-label="Light theme"
      >
        <svg
          width="12"
          height="12"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <circle cx="12" cy="12" r="4" />
          <path d="M12 2v2" />
          <path d="M12 20v2" />
          <path d="m4.93 4.93 1.41 1.41" />
          <path d="m17.66 17.66 1.41 1.41" />
          <path d="M2 12h2" />
          <path d="M20 12h2" />
          <path d="m6.34 17.66-1.41 1.41" />
          <path d="m19.07 4.93-1.41 1.41" />
        </svg>
        <span>Light</span>
      </button>
      <button
        type="button"
        class="theme-btn"
        class:active={themeMode === "dark"}
        onclick={() => onThemeChange("dark")}
        title="Dark theme"
        aria-label="Dark theme"
      >
        <svg
          width="12"
          height="12"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" />
        </svg>
        <span>Dark</span>
      </button>
    </div>

    <div class="tb-divider" aria-hidden="true"></div>

    <div class="win-controls" role="group" aria-label="Window controls">
      <button
        type="button"
        class="win-btn"
        onclick={minimizeWindow}
        title="Minimize"
        aria-label="Minimize window"
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <line x1="1" y1="5" x2="9" y2="5" stroke="currentColor" stroke-width="1.1" />
        </svg>
      </button>

      <button
        type="button"
        class="win-btn"
        onclick={toggleMaximizeWindow}
        title={isMaximized ? "Restore Down" : "Maximize"}
        aria-label={isMaximized ? "Restore window" : "Maximize window"}
      >
        {#if isMaximized}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <rect x="1.5" y="3" width="5.5" height="5.5" stroke="currentColor" stroke-width="1.05" />
            <path d="M3.2 3V1.5H8.5V6.8H7" stroke="currentColor" stroke-width="1.05" />
          </svg>
        {:else}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <rect x="1.5" y="1.5" width="7" height="7" stroke="currentColor" stroke-width="1.05" />
          </svg>
        {/if}
      </button>

      <button
        type="button"
        class="win-btn win-close"
        onclick={closeWindow}
        title="Close"
        aria-label="Close window"
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <line x1="1.5" y1="1.5" x2="8.5" y2="8.5" stroke="currentColor" stroke-width="1.15" />
          <line x1="8.5" y1="1.5" x2="1.5" y2="8.5" stroke="currentColor" stroke-width="1.15" />
        </svg>
      </button>
    </div>
  </div>
</header>

<style>
  .titlebar {
    height: 38px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    background: var(--surface);
    border-bottom: 1px solid var(--border);
    padding-left: 12px;
    user-select: none;
    -webkit-user-select: none;
  }

  .tb-left {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .tb-logo {
    width: 20px;
    height: 20px;
    display: block;
    flex-shrink: 0;
    pointer-events: none;
  }

  .tb-title {
    font-size: 12.5px;
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--fg);
  }

  .tb-badge {
    font-size: 10px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--muted);
    color: var(--muted-fg);
    border: 1px solid var(--border);
  }

  .tb-spacer {
    flex: 1;
    height: 100%;
  }

  .tb-right {
    display: flex;
    align-items: center;
    height: 100%;
    flex-shrink: 0;
  }

  .theme-switch {
    display: inline-flex;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 7px;
    padding: 2px;
    gap: 1px;
    margin-right: 10px;
  }

  .theme-btn {
    height: 22px;
    padding: 0 7px;
    font-size: 11px;
    border-radius: 5px;
    background: transparent;
    color: var(--muted-fg);
    gap: 4px;
  }

  .theme-btn:hover:not(.active) {
    color: var(--fg);
  }

  .theme-btn.active {
    background: var(--muted);
    color: var(--fg);
  }

  .tb-divider {
    width: 1px;
    height: 18px;
    background: var(--border);
  }

  .win-controls {
    display: flex;
    align-items: stretch;
    height: 100%;
  }

  .win-btn {
    width: 46px;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--muted-fg);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: background-color 100ms ease, color 100ms ease;
  }

  .win-btn:hover {
    background: var(--muted);
    color: var(--fg);
  }

  .win-btn:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: -2px;
  }

  .win-close:hover {
    background: #e81123;
    color: #ffffff;
  }
</style>
