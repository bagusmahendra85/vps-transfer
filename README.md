# VPS Transfer

VPS Transfer is a desktop SFTP file transfer app for Windows, macOS, and Linux built with Tauri v2, SvelteKit, and `russh`. It puts your SSH profile controls on the left and a live, dark terminal stream on the right, so you can upload or download files and folders over SSH without opening an external terminal.

## Download

Prebuilt installers for Windows, macOS, and Linux are published on the [GitHub Releases page](https://github.com/bagusmahendra85/vps-transfer/releases/latest):

| Platform | Architecture | Installer / Package |
|---|---|---|
| Windows | x64 | `.exe` (NSIS setup) or `.msi` |
| macOS | Apple Silicon (`aarch64`) & Intel (`x86_64`) | `.dmg` |
| Linux | x64 | `.AppImage`, `.deb`, or `.rpm` |

The installers are currently unsigned, so Windows SmartScreen (**More info -> Run anyway**) or macOS Gatekeeper (**System Settings -> Privacy & Security -> Open Anyway**) may prompt you on the first launch.

## What It Includes

- **SSH config discovery and custom profiles**: Reads hosts from `~/.ssh/config` and private keys from `~/.ssh/`, or lets you save custom profiles locally.
- **Upload and download modes**: Switch between `Upload (Local -> VPS)` and `Download (VPS -> Local)` with a consistent top-to-bottom Source -> Destination layout.
- **Remote directory browser**: Browse directories directly on the VPS to pick a target or source path.
- **Conflict handling**: Choose whether transfers overwrite existing files or skip them.
- **Live terminal stream**: Shows timestamped logs for SSH discovery, connection tests, and file transfers alongside a progress HUD (overall progress, current file progress, file count, speed, ETA, and cancel control), plus Follow, Copy, and Clear buttons.
- **Resizable split pane**: Drag the divider between the control pane and terminal pane (`30%` to `70%`), or double-click / press `Enter` on it to reset to 50/50.

## Prerequisites

Before cloning and running the app, make sure these tools are installed on Windows:

1. **Node.js** (v20 or v22 LTS recommended, includes `npm`).
2. **Rust toolchain** (`rustup`, `cargo`, and `rustc` stable) via [rustup.rs](https://rustup.rs/).
3. **Microsoft C++ Build Tools** (Desktop development with C++ workload) and **WebView2 Runtime** (pre-installed on Windows 10/11).
4. **An SSH key pair and a `known_hosts` entry** for each VPS you plan to connect to.

## Installation and Local Setup

1. Clone the repository and enter the project folder:

```powershell
git clone https://github.com/bagusmahendra85/vps-transfer.git
cd vps-transfer
```

2. Install the frontend dependencies:

```powershell
npm install
```

3. Run the app in development mode (starts Vite on `127.0.0.1:1420` and compiles the Rust backend):

```powershell
npm run tauri dev
```

On the first run, Cargo compiles all Rust dependencies, which takes a couple of minutes. Subsequent starts are much faster.

## Building a Standalone App and Installer

To compile a release executable and Windows installer packages:

```powershell
npm run tauri build
```

When the build finishes, Tauri outputs:

- Standalone binary: `src-tauri\target\release\vps-transfer.exe`
- Windows installers (MSI and NSIS): `src-tauri\target\release\bundle\`

## First-Time SSH Setup

VPS Transfer only authenticates with SSH private keys and strictly verifies server host keys against `~/.ssh/known_hosts`. Password-only SSH login and unknown host keys are intentionally blocked.

1. **Check or create an SSH key pair** in `C:\Users\<YourUser>\.ssh\`:

```powershell
ssh-keygen -t ed25519 -C "your-label"
```

2. **Copy your public key** (for example `id_ed25519.pub`) to `~/.ssh/authorized_keys` on your VPS.
3. **Verify and record the VPS host key** in `~/.ssh/known_hosts` before connecting:

```powershell
ssh-keyscan -p 22 your-vps-host | Out-File -Append -Encoding ascii "$env:USERPROFILE\.ssh\known_hosts"
```

Compare the fingerprint in `known_hosts` (`ssh-keygen -lf "$env:USERPROFILE\.ssh\known_hosts"`) with the fingerprint shown by your VPS provider or server console.

## How to Use VPS Transfer

### 1. Select or Create an SSH Profile

- Open **01 SSH Connection**. Any valid hosts in `~/.ssh/config` appear automatically alongside private keys found in `~/.ssh/`.
- Click **Refresh** if you just edited `~/.ssh/config` or added a new key.
- Click **New Profile** to save a custom host, port, username, and private key file. Saved custom profiles can be edited or deleted anytime from the profile bar.
- If your private key is encrypted with a passphrase, click **Key passphrase?** and type it in. The passphrase stays in memory while the app is open and is never written to disk.
- Click **Test** to verify the SSH handshake and SFTP subsystem. If the test succeeds, the terminal pane logs your remote home directory and fills in `VPS Path` if it is still `~`.

### 2. Choose Transfer Mode and Paths

Under **02 Paths & Transfer**:

1. Pick your conflict policy in the top-right toggle: **Overwrite** or **Skip existing**.
2. Choose the direction in the mode switcher:
   - **Upload (`Local -> VPS`)**: **Local Machine** sits at the top as `Source` (with **File** and **Folder** pickers) and **VPS Path** sits below as `Destination`.
   - **Download (`VPS -> Local`)**: **VPS Path** sits at the top as `Source` and **Local Machine** sits below as `Destination` (with a **Folder** picker).
3. Click **Browse VPS** to inspect directories on the server and select a remote file or folder path, or type the path directly.
4. Click **Start Upload** or **Start Download** to begin streaming.

### 3. Monitor and Control the Stream

- Progress appears in the sticky HUD at the top of the right-hand terminal pane, showing status, transferred bytes, file count, speed, and ETA.
- Click **Cancel** in the HUD to abort an active transfer.
- Use **Follow** to toggle auto-scroll, **Copy** to copy the terminal output to your clipboard, or **Clear** to reset the log view.

## Security

VPS Transfer enforces strict `~/.ssh/known_hosts` verification, rejects unsafe SFTP filenames and symlinks during transfers, and locks down the Tauri WebView with a strict Content Security Policy. See [SECURITY.md](SECURITY.md) for details and instructions on reporting vulnerabilities privately.

## Troubleshooting

- **Host key verification failed**: The server is missing from `~/.ssh/known_hosts`, or its key changed. Verify the fingerprint with your server provider and update `~/.ssh/known_hosts`.
- **Private key is encrypted or passphrase is incorrect**: Click **Key passphrase?** under section 01 and enter the passphrase for your selected private key.
- **Connection timed out after 20s**: Check the hostname, port, VPS firewall rules, and whether SSH (`sshd`) is listening on that port.
- **Authentication rejected**: Confirm the matching `.pub` key is inside `~/.ssh/authorized_keys` on the server and that the SSH user matches.

## License

Released under the [MIT License](LICENSE).
