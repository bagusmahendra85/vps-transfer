<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import "../app.css";
  import ProfileModal from "$lib/components/ProfileModal.svelte";
  import RemoteBrowserModal from "$lib/components/RemoteBrowserModal.svelte";
  import TerminalPane from "$lib/components/TerminalPane.svelte";
  import Titlebar, { type ThemeMode } from "$lib/components/Titlebar.svelte";
  import type {
    ConflictPolicy,
    SshDiscovery,
    SshKeyEntry,
    SshProfile,
    TerminalLine,
    TerminalLogLevel,
    TransferDirection,
    TransferProgressEvent,
  } from "$lib/types";

  let themeMode = $state<ThemeMode>("system");
  let profiles = $state<SshProfile[]>([]);
  let keys = $state<SshKeyEntry[]>([]);
  let selectedProfileId = $state("");
  let passphrase = $state("");
  let showPassphrase = $state(false);

  let vpsPath = $state("~");
  let localPath = $state("");
  let conflictPolicy = $state<ConflictPolicy>("overwrite");

  let testingConn = $state(false);
  let testResult = $state<{ ok: boolean; msg: string } | null>(null);

  let profileModalOpen = $state(false);
  let editingProfile = $state<SshProfile | null>(null);
  let remoteBrowserOpen = $state(false);

  let activeTransferId = $state<string | null>(null);
  let transferMode = $state<TransferDirection>("upload");
  let activeDirection = $state<TransferDirection>("upload");
  let progress = $state<TransferProgressEvent | null>(null);
  let terminalLines = $state<TerminalLine[]>([]);
  let nextLogId = 1;

  let splitPct = $state(50);
  let isDraggingSplit = $state(false);
  let workspaceEl: HTMLDivElement | undefined = $state();

  function nowTimestamp(): string {
    const d = new Date();
    return d.toTimeString().slice(0, 8);
  }

  const MAX_TERMINAL_LINES = 2000;

  function appendLog(level: TerminalLogLevel, message: string, file?: string) {
    const next = [
      ...terminalLines,
      {
        id: nextLogId++,
        timestamp: nowTimestamp(),
        level,
        file,
        message,
      },
    ];
    terminalLines =
      next.length > MAX_TERMINAL_LINES
        ? next.slice(next.length - MAX_TERMINAL_LINES)
        : next;
  }

  function clampSplit(pct: number): number {
    return Math.min(70, Math.max(30, pct));
  }

  function startSplitDrag(e: PointerEvent) {
    isDraggingSplit = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onSplitDrag(e: PointerEvent) {
    if (!isDraggingSplit || !workspaceEl) return;
    const rect = workspaceEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = ((e.clientX - rect.left) / rect.width) * 100;
    splitPct = clampSplit(pct);
  }

  function endSplitDrag() {
    if (!isDraggingSplit) return;
    isDraggingSplit = false;
    localStorage.setItem("vps-transfer-split-pct", String(Math.round(splitPct)));
  }

  function onSplitKeyDown(e: KeyboardEvent) {
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      splitPct = clampSplit(splitPct - 2);
      localStorage.setItem("vps-transfer-split-pct", String(Math.round(splitPct)));
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      splitPct = clampSplit(splitPct + 2);
      localStorage.setItem("vps-transfer-split-pct", String(Math.round(splitPct)));
    } else if (e.key === "Enter" || e.key === "Home") {
      e.preventDefault();
      splitPct = 50;
      localStorage.setItem("vps-transfer-split-pct", "50");
    }
  }

  const selectedProfile = $derived(
    profiles.find((p) => p.id === selectedProfileId) ?? null
  );

  const sshConfigProfiles = $derived(
    profiles.filter((p) => p.source === "ssh_config")
  );
  const customProfiles = $derived(
    profiles.filter((p) => p.source === "custom")
  );

  const isTransferring = $derived(
    progress?.status === "connecting" ||
      progress?.status === "scanning" ||
      progress?.status === "running"
  );

  function applyTheme(mode: ThemeMode) {
    themeMode = mode;
    localStorage.setItem("vps-transfer-theme", mode);
    const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
    const resolved = mode === "system" ? (prefersDark ? "dark" : "light") : mode;
    document.documentElement.setAttribute("data-theme", resolved);
  }

  async function refreshDiscovery(selectId?: string) {
    try {
      const res = await invoke<SshDiscovery>("load_ssh_discovery");
      profiles = res.profiles;
      keys = res.keys;
      if (selectId && res.profiles.some((p) => p.id === selectId)) {
        selectedProfileId = selectId;
      } else if (!selectedProfileId && res.profiles.length > 0) {
        selectedProfileId = res.profiles[0].id;
      } else if (
        selectedProfileId &&
        !res.profiles.some((p) => p.id === selectedProfileId)
      ) {
        selectedProfileId = res.profiles[0]?.id ?? "";
      }
      appendLog(
        "info",
        `Discovered ${res.profiles.length} SSH profile(s) and ${res.keys.length} key(s)`
      );
    } catch (err) {
      const msg = `SSH discovery failed: ${err}`;
      testResult = { ok: false, msg };
      appendLog("error", msg);
    }
  }

  onMount(() => {
    const savedTheme = (localStorage.getItem("vps-transfer-theme") as ThemeMode) || "system";
    applyTheme(savedTheme);

    const savedSplit = Number(localStorage.getItem("vps-transfer-split-pct"));
    if (!Number.isNaN(savedSplit) && savedSplit >= 30 && savedSplit <= 70) {
      splitPct = savedSplit;
    }

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onMqChange = () => {
      if (themeMode === "system") applyTheme("system");
    };
    mq.addEventListener("change", onMqChange);

    refreshDiscovery();

    let unlisten: UnlistenFn | undefined;
    listen<TransferProgressEvent>("transfer-progress", (event) => {
      const payload = event.payload;
      if (activeTransferId && payload.transfer_id !== activeTransferId) return;
      const prevStatus = progress?.status;
      progress = payload;
      if (payload.log_entry) {
        appendLog(
          payload.log_entry.action,
          payload.log_entry.message,
          payload.log_entry.file || undefined
        );
      }
      if (prevStatus !== payload.status) {
        if (payload.status === "completed") {
          appendLog("ok", `Transfer completed (${payload.files_done}/${payload.files_total} files)`);
        } else if (payload.status === "cancelled") {
          appendLog("skipped", "Transfer cancelled by user");
        } else if (payload.status === "error" && payload.error) {
          appendLog("error", payload.error);
        }
      }
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      mq.removeEventListener("change", onMqChange);
      if (unlisten) unlisten();
    };
  });

  async function handleSaveProfile(profile: SshProfile) {
    const updated = await invoke<SshProfile[]>("save_custom_profile", { profile });
    profiles = updated;
    const match =
      updated.find(
        (p) =>
          p.source === "custom" &&
          p.hostname === profile.hostname &&
          p.name === profile.name
      ) ?? updated[updated.length - 1];
    if (match) selectedProfileId = match.id;
    testResult = null;
  }

  async function handleDeleteCustomProfile() {
    if (!selectedProfile || selectedProfile.source !== "custom") return;
    profiles = await invoke<SshProfile[]>("delete_custom_profile", {
      id: selectedProfile.id,
    });
    selectedProfileId = profiles[0]?.id ?? "";
    testResult = null;
  }

  async function handleTestConnection() {
    if (!selectedProfile) return;
    testingConn = true;
    testResult = null;
    appendLog(
      "info",
      `Testing SSH connection to ${selectedProfile.user}@${selectedProfile.hostname}:${selectedProfile.port}...`
    );
    try {
      const home = await invoke<string>("test_ssh_connection", {
        profile: selectedProfile,
        passphrase: passphrase || null,
      });
      testResult = { ok: true, msg: `Connected (${home})` };
      appendLog("ok", `SSH connected — remote home: ${home}`);
      if (!vpsPath.trim() || vpsPath === "~") {
        vpsPath = home;
      }
    } catch (err) {
      const msg = String(err);
      if (msg.includes("KEY_PASSPHRASE_REQUIRED")) {
        showPassphrase = true;
      }
      const cleanMsg = msg.replace("KEY_PASSPHRASE_REQUIRED: ", "");
      testResult = { ok: false, msg: cleanMsg };
      appendLog("error", `SSH test failed: ${cleanMsg}`);
    } finally {
      testingConn = false;
    }
  }

  async function pickLocal(directory: boolean) {
    const selected = await open({
      multiple: false,
      directory,
      title: directory ? "Select Local Folder" : "Select Local File",
    });
    if (typeof selected === "string") {
      localPath = selected;
    }
  }

  async function startTransfer(direction: TransferDirection) {
    if (!selectedProfile) {
      testResult = { ok: false, msg: "Select or create an SSH profile first." };
      return;
    }
    if (!vpsPath.trim() || !localPath.trim()) {
      testResult = { ok: false, msg: "Both VPS path and Local path are required." };
      return;
    }

    const tid = `tx-${Date.now()}`;
    activeTransferId = tid;
    activeDirection = direction;
    appendLog(
      "info",
      `Starting ${direction}: ${
        direction === "upload"
          ? `${localPath.trim()} -> ${vpsPath.trim()}`
          : `${vpsPath.trim()} -> ${localPath.trim()}`
      } (${conflictPolicy})`
    );
    progress = {
      transfer_id: tid,
      status: "connecting",
      current_file: "",
      current_file_bytes: 0,
      current_file_total: 0,
      transferred_bytes: 0,
      total_bytes: 0,
      files_done: 0,
      files_total: 0,
      speed_bps: 0,
      eta_seconds: null,
      log_entry: null,
      error: null,
    };

    try {
      await invoke("start_transfer", {
        req: {
          transfer_id: tid,
          profile: selectedProfile,
          passphrase: passphrase || null,
          local_path: localPath.trim(),
          remote_path: vpsPath.trim(),
          direction,
          conflict_policy: conflictPolicy,
        },
      });
    } catch (err) {
      const msg = String(err);
      if (msg.includes("KEY_PASSPHRASE_REQUIRED")) {
        showPassphrase = true;
      }
    }
  }

  async function cancelActiveTransfer() {
    if (!activeTransferId) return;
    await invoke("cancel_transfer", { transferId: activeTransferId });
  }
</script>

<main
  class="shell"
  oncontextmenu={(e) => {
    const t = e.target as HTMLElement | null;
    if (t && !t.closest("input, textarea, .term-body")) {
      e.preventDefault();
    }
  }}
>
  <Titlebar {themeMode} onThemeChange={applyTheme} />

  <div class="workspace" class:is-resizing={isDraggingSplit} bind:this={workspaceEl}>
    <div class="control-pane" style="width: {splitPct}%">
      <section class="card">
    <div class="section-head">
      <div class="section-title">
        <span class="step">01</span>
        <h2>SSH Connection</h2>
      </div>
      <div class="section-actions">
        <button
          type="button"
          class="btn-ghost btn-sm"
          onclick={() => refreshDiscovery(selectedProfileId)}
          title="Reload ~/.ssh/config and keys"
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 16h5v5"/></svg>
          Refresh
        </button>
        <button
          type="button"
          class="btn-secondary btn-sm"
          onclick={() => {
            editingProfile = null;
            profileModalOpen = true;
          }}
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>
          New Profile
        </button>
      </div>
    </div>

    <div class="ssh-row">
      <select
        id="ssh-selector"
        aria-label="SSH Connection Profile"
        bind:value={selectedProfileId}
        onchange={() => (testResult = null)}
      >
        {#if profiles.length === 0}
          <option value="">No SSH profiles found — click New Profile</option>
        {/if}
        {#if sshConfigProfiles.length > 0}
          <optgroup label="~/.ssh/config">
            {#each sshConfigProfiles as p}
              <option value={p.id}>{p.name} ({p.user}@{p.hostname}:{p.port})</option>
            {/each}
          </optgroup>
        {/if}
        {#if customProfiles.length > 0}
          <optgroup label="Saved Profiles">
            {#each customProfiles as p}
              <option value={p.id}>{p.name} ({p.user}@{p.hostname}:{p.port})</option>
            {/each}
          </optgroup>
        {/if}
      </select>

      {#if selectedProfile?.source === "custom"}
        <button
          type="button"
          class="icon-btn"
          title="Edit profile"
          aria-label="Edit profile"
          onclick={() => {
            editingProfile = selectedProfile;
            profileModalOpen = true;
          }}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>
        </button>
        <button
          type="button"
          class="icon-btn"
          title="Delete profile"
          aria-label="Delete profile"
          onclick={handleDeleteCustomProfile}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></svg>
        </button>
      {/if}

      <button
        type="button"
        class="btn-secondary"
        onclick={handleTestConnection}
        disabled={!selectedProfile || testingConn}
      >
        {testingConn ? "Testing..." : "Test"}
      </button>
    </div>

    {#if selectedProfile}
      <div class="meta-strip">
        <span class="meta-item mono">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="8" x="2" y="2" rx="2" ry="2"/><rect width="20" height="8" x="2" y="14" rx="2" ry="2"/><line x1="6" x2="6.01" y1="6" y2="6"/><line x1="6" x2="6.01" y1="18" y2="18"/></svg>
          {selectedProfile.user}@{selectedProfile.hostname}:{selectedProfile.port}
        </span>
        <span class="meta-item mono" title={selectedProfile.identity_file}>
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m21 2-2 2m-7.61 7.61a5.5 5.5 0 1 1-7.778 7.778 5.5 5.5 0 0 1 7.777-7.777zm0 0L15.5 7.5m0 0 3 3L22 7l-3-3m-3.5 3.5L19 4"/></svg>
          {selectedProfile.identity_file.split(/[\\/]/).pop() || "No key"}
        </span>
        <button
          type="button"
          class="link-btn"
          onclick={() => (showPassphrase = !showPassphrase)}
        >
          {showPassphrase ? "Hide passphrase" : "Key passphrase?"}
        </button>
      </div>
    {/if}

    {#if showPassphrase}
      <div class="passphrase-row">
        <label for="key-pass">Key Passphrase</label>
        <input
          id="key-pass"
          type="password"
          placeholder="Optional — only if your private key is encrypted"
          bind:value={passphrase}
        />
      </div>
    {/if}

    {#if testResult}
      <div class="conn-banner" class:is-ok={testResult.ok} class:is-err={!testResult.ok} role="status">
        {testResult.msg}
      </div>
    {/if}
  </section>

  <section class="card">
    <div class="section-head">
      <div class="section-title">
        <span class="step">02</span>
        <h2>Paths & Transfer</h2>
      </div>

      <div class="policy-switch" role="group" aria-label="Conflict policy">
        <button
          type="button"
          class="policy-btn"
          class:active={conflictPolicy === "overwrite"}
          onclick={() => (conflictPolicy = "overwrite")}
        >
          Overwrite
        </button>
        <button
          type="button"
          class="policy-btn"
          class:active={conflictPolicy === "skip"}
          onclick={() => (conflictPolicy = "skip")}
        >
          Skip existing
        </button>
      </div>
    </div>

    <div class="mode-switch" role="group" aria-label="Transfer direction">
      <button
        type="button"
        class="mode-btn"
        class:active={transferMode === "upload"}
        aria-pressed={transferMode === "upload"}
        disabled={isTransferring}
        onclick={() => (transferMode = "upload")}
      >
        <svg class="mode-icon" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" x2="12" y1="3" y2="15"/></svg>
        <span class="mode-copy">
          <span class="mode-title">Upload</span>
          <span class="mode-sub">Local → VPS</span>
        </span>
      </button>

      <button
        type="button"
        class="mode-btn"
        class:active={transferMode === "download"}
        aria-pressed={transferMode === "download"}
        disabled={isTransferring}
        onclick={() => (transferMode = "download")}
      >
        <svg class="mode-icon" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/></svg>
        <span class="mode-copy">
          <span class="mode-title">Download</span>
          <span class="mode-sub">VPS → Local</span>
        </span>
      </button>
    </div>

    {#snippet localPathField(role: "source" | "destination")}
      <div class="path-field">
        <div class="field-head">
          <label for="local-path">Local Machine</label>
          <span class="role-badge" class:is-src={role === "source"}>
            {role === "source" ? "Source" : "Destination"}
          </span>
        </div>
        <div class="input-row">
          <input
            id="local-path"
            type="text"
            class="mono"
            placeholder={role === "source"
              ? "C:\\Users\\...\\file-or-folder"
              : "C:\\Users\\...\\destination-folder"}
            bind:value={localPath}
          />
          {#if role === "source"}
            <button type="button" class="btn-secondary" onclick={() => pickLocal(false)}>
              File
            </button>
          {/if}
          <button type="button" class="btn-secondary" onclick={() => pickLocal(true)}>
            Folder
          </button>
        </div>
      </div>
    {/snippet}

    {#snippet vpsPathField(role: "source" | "destination")}
      <div class="path-field">
        <div class="field-head">
          <label for="vps-path">VPS Path</label>
          <span class="role-badge" class:is-src={role === "source"}>
            {role === "source" ? "Source" : "Destination"}
          </span>
        </div>
        <div class="input-row">
          <input
            id="vps-path"
            type="text"
            class="mono"
            placeholder={role === "source"
              ? "/var/www/app/file or ~/backups"
              : "/var/www/app or ~/uploads"}
            bind:value={vpsPath}
          />
          <button
            type="button"
            class="btn-secondary"
            disabled={!selectedProfile}
            onclick={() => (remoteBrowserOpen = true)}
          >
            Browse VPS
          </button>
        </div>
      </div>
    {/snippet}

    <div class="paths-grid">
      {#if transferMode === "upload"}
        {@render localPathField("source")}
      {:else}
        {@render vpsPathField("source")}
      {/if}

      <div class="flow-connector" aria-hidden="true">
        <span class="flow-line"></span>
        <span class="flow-badge">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14"/><path d="m19 12-7 7-7-7"/></svg>
        </span>
        <span class="flow-line"></span>
      </div>

      {#if transferMode === "upload"}
        {@render vpsPathField("destination")}
      {:else}
        {@render localPathField("destination")}
      {/if}
    </div>

    <div class="transfer-actions">
      <button
        type="button"
        class="btn-primary action-btn"
        disabled={isTransferring || !selectedProfile}
        onclick={() => startTransfer(transferMode)}
      >
        {#if transferMode === "upload"}
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" x2="12" y1="3" y2="15"/></svg>
        {:else}
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/></svg>
        {/if}
        {#if isTransferring}
          {activeDirection === "upload" ? "Uploading..." : "Downloading..."}
        {:else if transferMode === "upload"}
          Start Upload (Local → VPS)
        {:else}
          Start Download (VPS → Local)
        {/if}
      </button>
    </div>
      </section>
    </div>

    <button
      type="button"
      class="split-divider"
      aria-label="Resize control and terminal panes (Left/Right arrows to adjust, Enter to reset)"
      onpointerdown={startSplitDrag}
      onpointermove={onSplitDrag}
      onpointerup={endSplitDrag}
      onpointercancel={endSplitDrag}
      ondblclick={() => {
        splitPct = 50;
        localStorage.setItem("vps-transfer-split-pct", "50");
      }}
      onkeydown={onSplitKeyDown}
    >
      <span class="divider-grip" aria-hidden="true"></span>
    </button>

    <div class="terminal-col">
      <TerminalPane
        profile={selectedProfile}
        {progress}
        lines={terminalLines}
        direction={activeDirection}
        onCancel={cancelActiveTransfer}
        onDismissHud={() => {
          progress = null;
          activeTransferId = null;
        }}
        onClearLogs={() => {
          terminalLines = [];
        }}
      />
    </div>
  </div>
</main>

<ProfileModal
  openModal={profileModalOpen}
  {keys}
  {editingProfile}
  onSave={handleSaveProfile}
  onClose={() => (profileModalOpen = false)}
/>

<RemoteBrowserModal
  openModal={remoteBrowserOpen}
  profile={selectedProfile}
  {passphrase}
  initialPath={vpsPath}
  onSelect={(p) => (vpsPath = p)}
  onClose={() => (remoteBrowserOpen = false)}
/>

<style>
  .shell {
    height: 100vh;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
    overflow: hidden;
    border: 1px solid var(--border);
  }

  .workspace {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: stretch;
  }

  .workspace.is-resizing {
    user-select: none;
    cursor: col-resize;
  }

  .control-pane {
    flex-shrink: 0;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0;
    background: var(--bg);
  }

  .split-divider {
    width: 7px;
    margin: 0 -3px;
    height: auto;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    flex-shrink: 0;
    cursor: col-resize;
    display: flex;
    align-items: stretch;
    justify-content: center;
    z-index: 2;
  }

  .divider-grip {
    width: 1px;
    height: 100%;
    background: var(--border);
    transition: background-color 120ms ease, width 120ms ease;
  }

  .split-divider:hover .divider-grip,
  .split-divider:focus-visible .divider-grip,
  .workspace.is-resizing .divider-grip {
    background: var(--primary);
    width: 2px;
  }

  .terminal-col {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .card {
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .card:last-child {
    border-bottom: 0;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .section-title {
    display: flex;
    align-items: center;
    gap: 9px;
  }

  .step {
    font-size: 11px;
    font-weight: 600;
    color: var(--primary);
    background: color-mix(in srgb, var(--primary) 12%, transparent);
    padding: 2px 7px;
    border-radius: 5px;
    letter-spacing: 0.04em;
  }

  .section-title h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .section-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .btn-sm {
    height: 30px;
    padding: 0 10px;
    font-size: 12px;
  }

  .ssh-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .ssh-row select {
    flex: 1;
    min-width: 0;
  }

  .meta-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px;
    font-size: 12px;
    color: var(--muted-fg);
  }

  .meta-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    max-width: 280px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link-btn {
    height: auto;
    padding: 0;
    background: transparent;
    color: var(--primary);
    font-size: 12px;
    margin-left: auto;
  }

  .link-btn:hover {
    text-decoration: underline;
  }

  .passphrase-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .passphrase-row label {
    font-size: 12px;
    color: var(--muted-fg);
    white-space: nowrap;
  }

  .conn-banner {
    padding: 9px 12px;
    border-radius: 8px;
    font-size: 12.5px;
  }

  .conn-banner.is-ok {
    color: var(--success);
    background: color-mix(in srgb, var(--success) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--success) 25%, transparent);
  }

  .conn-banner.is-err {
    color: var(--destructive);
    background: color-mix(in srgb, var(--destructive) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--destructive) 25%, transparent);
  }

  .policy-switch {
    display: inline-flex;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 2px;
    gap: 2px;
  }

  .policy-btn {
    height: 26px;
    padding: 0 10px;
    font-size: 12px;
    border-radius: 6px;
    background: transparent;
    color: var(--muted-fg);
  }

  .policy-btn.active {
    background: var(--muted);
    color: var(--fg);
  }

  .mode-switch {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
    padding: 3px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 9px;
  }

  .mode-btn {
    height: auto;
    padding: 7px 10px;
    border-radius: 6px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted-fg);
    justify-content: flex-start;
    gap: 9px;
    text-align: left;
  }

  .mode-btn:hover:not(:disabled):not(.active) {
    background: color-mix(in srgb, var(--muted) 65%, transparent);
    color: var(--fg);
  }

  .mode-btn.active {
    background: color-mix(in srgb, var(--primary) 12%, var(--muted));
    color: var(--fg);
    border-color: color-mix(in srgb, var(--primary) 40%, var(--border));
  }

  .mode-icon {
    flex-shrink: 0;
  }

  .mode-btn.active .mode-icon {
    color: var(--primary);
  }

  .mode-copy {
    display: flex;
    flex-direction: column;
    line-height: 1.25;
  }

  .mode-title {
    font-size: 12.5px;
    font-weight: 600;
  }

  .mode-sub {
    font-size: 11px;
    color: var(--muted-fg);
    font-weight: 400;
  }

  .paths-grid {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .path-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .path-field label {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted-fg);
  }

  .role-badge {
    font-size: 10.5px;
    font-weight: 600;
    padding: 1px 7px;
    border-radius: 999px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    background: var(--muted);
    color: var(--muted-fg);
    border: 1px solid var(--border);
  }

  .role-badge.is-src {
    color: var(--primary);
    background: color-mix(in srgb, var(--primary) 12%, transparent);
    border-color: color-mix(in srgb, var(--primary) 30%, transparent);
  }

  .flow-connector {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 2px 0;
  }

  .flow-line {
    flex: 1;
    height: 1px;
    background: var(--border);
  }

  .flow-badge {
    width: 22px;
    height: 22px;
    border-radius: 999px;
    background: var(--surface);
    border: 1px solid var(--border);
    color: var(--muted-fg);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .input-row {
    display: flex;
    gap: 8px;
  }

  .input-row input {
    flex: 1;
    min-width: 0;
  }

  .transfer-actions {
    padding-top: 2px;
  }

  .action-btn {
    width: 100%;
    height: 40px;
    font-weight: 600;
  }
</style>
