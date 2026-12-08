<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { formatBytes } from "../format";
  import type { RemoteEntry, RemoteListResult, SshProfile } from "../types";

  interface Props {
    openModal: boolean;
    profile: SshProfile | null;
    passphrase: string;
    initialPath: string;
    onSelect: (path: string) => void;
    onClose: () => void;
  }

  let { openModal, profile, passphrase, initialPath, onSelect, onClose }: Props = $props();

  let currentPath = $state("/");
  let pathInput = $state("/");
  let entries = $state<RemoteEntry[]>([]);
  let selectedPath = $state<string | null>(null);
  let loading = $state(false);
  let errorMsg = $state("");

  $effect(() => {
    if (openModal && profile) {
      selectedPath = null;
      loadDir(initialPath || "~");
    }
  });

  async function loadDir(targetPath: string) {
    if (!profile) return;
    loading = true;
    errorMsg = "";
    try {
      const res = await invoke<RemoteListResult>("list_remote_dir", {
        profile,
        passphrase: passphrase || null,
        path: targetPath,
      });
      currentPath = res.current_path;
      pathInput = res.current_path;
      entries = res.entries;
      selectedPath = null;
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  function goUp() {
    if (currentPath === "/" || !currentPath) return;
    const parts = currentPath.replace(/\/+$/, "").split("/");
    parts.pop();
    const parent = parts.length <= 1 ? "/" : parts.join("/");
    loadDir(parent);
  }

  function handlePathSubmit(e: Event) {
    e.preventDefault();
    loadDir(pathInput);
  }

  function confirmSelection() {
    onSelect(selectedPath ?? currentPath);
    onClose();
  }
</script>

{#if openModal}
  <div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onClose()}>
    <div class="browser-card" role="dialog" aria-modal="true" aria-labelledby="remote-browser-title">
      <div class="modal-header">
        <div>
          <h2 id="remote-browser-title">Browse VPS Directory</h2>
          {#if profile}
            <span class="subtitle mono">{profile.user}@{profile.hostname}:{profile.port}</span>
          {/if}
        </div>
        <button type="button" class="icon-btn" onclick={onClose} aria-label="Close modal">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>
        </button>
      </div>

      <form class="nav-bar" onsubmit={handlePathSubmit}>
        <button type="button" class="btn-secondary" onclick={goUp} disabled={loading || currentPath === "/"} title="Parent directory">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m18 15-6-6-6 6"/></svg>
          Up
        </button>
        <input type="text" class="mono" bind:value={pathInput} aria-label="Remote path" />
        <button type="submit" class="btn-secondary" disabled={loading}>Go</button>
      </form>

      <div class="list-wrap">
        {#if loading}
          <div class="empty-state">Loading directory...</div>
        {:else if errorMsg}
          <div class="error-state" role="alert">{errorMsg}</div>
        {:else if entries.length === 0}
          <div class="empty-state">Directory is empty.</div>
        {:else}
          <ul class="entry-list" role="listbox" aria-label="Remote files and folders">
            {#each entries as entry}
              <li>
                <button
                  type="button"
                  class="entry-row"
                  class:selected={selectedPath === entry.path}
                  onclick={() => (selectedPath = entry.path)}
                  ondblclick={() => {
                    if (entry.is_dir) {
                      loadDir(entry.path);
                    } else {
                      onSelect(entry.path);
                      onClose();
                    }
                  }}
                >
                  <span class="entry-icon" class:is-dir={entry.is_dir}>
                    {#if entry.is_dir}
                      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>
                    {:else}
                      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/></svg>
                    {/if}
                  </span>
                  <span class="entry-name">{entry.name}</span>
                  <span class="entry-size mono">{entry.is_dir ? "DIR" : formatBytes(entry.size)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <div class="modal-footer">
        <span class="hint mono">{selectedPath ?? currentPath}</span>
        <div class="actions">
          <button type="button" class="btn-ghost" onclick={onClose}>Cancel</button>
          <button type="button" class="btn-primary" onclick={confirmSelection}>
            {selectedPath ? "Select Item" : "Use Current Folder"}
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(9, 13, 22, 0.55);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    z-index: 50;
  }

  .browser-card {
    width: 100%;
    max-width: 620px;
    max-height: 82vh;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 20px 45px rgba(0, 0, 0, 0.25);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border);
  }

  .modal-header h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }

  .subtitle {
    font-size: 11.5px;
    color: var(--muted-fg);
  }

  .nav-bar {
    display: flex;
    gap: 8px;
    padding: 12px 18px;
    border-bottom: 1px solid var(--border);
    background: var(--muted);
  }

  .nav-bar input {
    flex: 1;
    min-width: 0;
  }

  .list-wrap {
    flex: 1;
    min-height: 260px;
    overflow-y: auto;
    padding: 8px;
  }

  .entry-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .entry-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 7px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg);
    text-align: left;
    font-size: 13px;
    cursor: pointer;
    transition: background-color 140ms ease, border-color 140ms ease;
  }

  .entry-row:hover {
    background: var(--muted);
  }

  .entry-row.selected {
    background: color-mix(in srgb, var(--primary) 12%, transparent);
    border-color: color-mix(in srgb, var(--primary) 40%, transparent);
  }

  .entry-icon {
    display: inline-flex;
    color: var(--accent);
    flex-shrink: 0;
  }

  .entry-icon.is-dir {
    color: var(--primary);
  }

  .entry-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .entry-size {
    font-size: 11.5px;
    color: var(--muted-fg);
    flex-shrink: 0;
  }

  .empty-state,
  .error-state {
    padding: 36px 20px;
    text-align: center;
    font-size: 13px;
    color: var(--muted-fg);
  }

  .error-state {
    color: var(--destructive);
    text-align: left;
    white-space: pre-wrap;
  }

  .modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 18px;
    border-top: 1px solid var(--border);
    background: var(--muted);
  }

  .hint {
    font-size: 11.5px;
    color: var(--muted-fg);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
  }

  .actions {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }
</style>
