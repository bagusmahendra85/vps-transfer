<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import type { SshKeyEntry, SshProfile } from "../types";

  interface Props {
    openModal: boolean;
    keys: SshKeyEntry[];
    editingProfile: SshProfile | null;
    onSave: (profile: SshProfile) => Promise<void>;
    onClose: () => void;
  }

  let { openModal, keys, editingProfile, onSave, onClose }: Props = $props();

  let name = $state("");
  let hostname = $state("");
  let port = $state(22);
  let user = $state("root");
  let identityFile = $state("");
  let saving = $state(false);
  let errorMsg = $state("");

  $effect(() => {
    if (openModal) {
      errorMsg = "";
      if (editingProfile) {
        name = editingProfile.name;
        hostname = editingProfile.hostname;
        port = editingProfile.port;
        user = editingProfile.user;
        identityFile = editingProfile.identity_file;
      } else {
        name = "";
        hostname = "";
        port = 22;
        user = "root";
        identityFile = keys[0]?.path ?? "";
      }
    }
  });

  async function browseKeyFile() {
    const selected = await open({
      multiple: false,
      directory: false,
      title: "Select SSH Private Key",
    });
    if (typeof selected === "string") {
      identityFile = selected;
    }
  }

  async function handleSubmit(e: Event) {
    e.preventDefault();
    if (!hostname.trim() || !user.trim() || !identityFile.trim()) {
      errorMsg = "Hostname, user, and private key are required.";
      return;
    }
    saving = true;
    errorMsg = "";
    try {
      await onSave({
        id: editingProfile?.id ?? "",
        name: name.trim() || hostname.trim(),
        hostname: hostname.trim(),
        port: Number(port) || 22,
        user: user.trim(),
        identity_file: identityFile.trim(),
        source: "custom",
      });
      onClose();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      saving = false;
    }
  }
</script>

{#if openModal}
  <div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onClose()}>
    <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="profile-modal-title">
      <div class="modal-header">
        <h2 id="profile-modal-title">{editingProfile ? "Edit VPS Profile" : "New VPS Profile"}</h2>
        <button type="button" class="icon-btn" onclick={onClose} aria-label="Close modal">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>
        </button>
      </div>

      <form class="modal-form" onsubmit={handleSubmit}>
        <div class="field">
          <label for="prof-name">Profile Name</label>
          <input id="prof-name" type="text" placeholder="e.g. prod-api" bind:value={name} />
        </div>

        <div class="grid-2">
          <div class="field">
            <label for="prof-host">Host / IP *</label>
            <input id="prof-host" type="text" placeholder="203.0.113.10" bind:value={hostname} required />
          </div>
          <div class="field">
            <label for="prof-port">Port</label>
            <input id="prof-port" type="number" min="1" max="65535" bind:value={port} />
          </div>
        </div>

        <div class="field">
          <label for="prof-user">SSH User *</label>
          <input id="prof-user" type="text" placeholder="root" bind:value={user} required />
        </div>

        <div class="field">
          <label for="prof-key">Private Key File *</label>
          {#if keys.length > 0}
            <select
              aria-label="Select detected SSH key"
              onchange={(e) => {
                const val = (e.currentTarget as HTMLSelectElement).value;
                if (val) identityFile = val;
              }}
              value={keys.some((k) => k.path === identityFile) ? identityFile : ""}
            >
              <option value="">— Choose from ~/.ssh/ or enter below —</option>
              {#each keys as k}
                <option value={k.path}>{k.name}</option>
              {/each}
            </select>
          {/if}
          <div class="input-row">
            <input
              id="prof-key"
              type="text"
              class="mono"
              placeholder="C:\Users\...\id_ed25519"
              bind:value={identityFile}
              required
            />
            <button type="button" class="btn-secondary" onclick={browseKeyFile}>Browse</button>
          </div>
        </div>

        {#if errorMsg}
          <p class="error-banner" role="alert">{errorMsg}</p>
        {/if}

        <div class="modal-footer">
          <button type="button" class="btn-ghost" onclick={onClose}>Cancel</button>
          <button type="submit" class="btn-primary" disabled={saving}>
            {saving ? "Saving..." : "Save Profile"}
          </button>
        </div>
      </form>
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

  .modal-card {
    width: 100%;
    max-width: 460px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: 0 20px 45px rgba(0, 0, 0, 0.25);
    overflow: hidden;
  }

  .modal-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 20px;
    border-bottom: 1px solid var(--border);
  }

  .modal-header h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .modal-form {
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .grid-2 {
    display: grid;
    grid-template-columns: 1fr 100px;
    gap: 12px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field label {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted-fg);
  }

  .input-row {
    display: flex;
    gap: 8px;
  }

  .input-row input {
    flex: 1;
    min-width: 0;
  }

  .error-banner {
    margin: 0;
    padding: 10px 12px;
    font-size: 12.5px;
    color: var(--destructive);
    background: color-mix(in srgb, var(--destructive) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--destructive) 25%, transparent);
    border-radius: 8px;
  }

  .modal-footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 6px;
  }
</style>
