<img src="assets/mark.png" width="84" alt="KeyFlow logo">

# KeyFlow

KeyFlow types text into the active Windows editor at a speed you choose. Write on your PC or send a draft from a paired browser and approve it on the desktop.

**[Latest stable release](https://github.com/tptharun27/KeyFlow/releases/latest)** · [v2.1.2 installer and checksum](https://github.com/tptharun27/KeyFlow/releases/tag/v2.1.2) · [Version history](CHANGELOG.md)

### New in v2.1.2 · Trusted phones

1. Enable phone access using the [HTTPS setup guide](installer/Getting%20started.txt). Scan the QR code in your phone browser and enter the single-use PIN.
2. On your PC, open **Settings → Trusted phones**. Match the browser ID on both screens, give the phone a name and click **Trust this phone**.
3. Next time, scan the QR code in that browser and choose **Reconnect as trusted phone**. You still approve each typing request on your PC.

Trust belongs to the browser profile at that HTTPS address. If you change browser, clear site data or change the address, pair again. Save up to 12 phones and connect one at a time. **Remove** revokes trust and stops any job from that phone. **Disconnect** ends only the current session.

## Install or upgrade

1. Use Windows 10 x64 build 17763 or later, or Windows 11 x64. Quit earlier copies from the system tray. Save any drafts or snippets you want to keep.
2. Download the **Setup.exe** asset. The installer is unsigned. For v2.1.2, compare the output of `Get-FileHash .\KeyFlow-2.1.2-Windows-x64-Setup.exe -Algorithm SHA256` with the checksum on the release page.
3. Run Setup and launch **KeyFlow** from Start. Setup installs for your Windows account and downloads Microsoft Edge WebView2 if it is missing.

Upgrade from 2.0.0 before using a phone. Version 2.1.0 introduced HTTPS and approval on the PC. Old HTTP bookmarks no longer work. See [Getting started](installer/Getting%20started.txt) for migration, certificate setup and uninstall instructions.

## First typing job

1. Open a blank document in the destination app. Avoid terminals, password fields and forms that submit on Enter.
2. In KeyFlow, choose **Open controller**. Enter your text, set characters per second and allow enough time to switch windows.
3. Choose a line break mode and select **Start typing**. Click inside your document before the countdown ends.
4. **F8** stops typing. **F9** pauses or resumes it. Return to the original window before resuming. Switching to a different destination stops the job.

| Mode | Best for | What happens at a line break |
| --- | --- | --- |
| Code | Empty code editors with auto-indent | Dismisses suggestions, presses Enter and resets the editor's indentation before typing yours. |
| Shift+Enter | Apps that use Shift+Enter for a new line | Sends Shift+Enter. Check the app's send shortcut first. |
| Enter | Plain text | Sends Enter without code cleanup. |

### Code mode

KeyFlow now closes completion suggestions before Enter so a suggestion cannot take the place of a line break in the tested editors. Tabs expand to four spaces. Whitespace-only rows stay blank. The last line gets bracket cleanup even without a final newline.

**Start in an empty editor with no selection.** The default **Clear auto-closed brackets** option uses Shift+End on lines with opening delimiters. This can erase any text to the right of the caret. If your editor has pairing turned off, turn cleanup off too. Code mode still uses Escape and Shift+Home. In editors that remap those keys, disable automatic indentation and pairing and try Enter mode instead.

Test a few lines before a long job. Editor extensions, keyboard shortcuts and input latency can affect the result. Check the output before running code.

## Browser and phone control

- On the same PC, choose **Open local browser** and enter the one-time PIN shown on the dashboard.
- Phone access is off by default. Follow the [HTTPS setup instructions](installer/Getting%20started.txt) to supply a certificate trusted by your phone, enable phone access in Settings, then scan the dashboard QR code on your private Wi-Fi. Never share the private key or ignore a certificate warning.
- Review the full draft on the PC before accepting a request. Decline unexpected jobs. Disconnect when finished. Drafts and snippets last only for the session.

The [v2.1.0 security review](SECURITY-REVIEW.md) covers the Windows app, controller, storage and installer.

## Build and test

Use Windows x64, PowerShell, Python 3, a Rust toolchain supporting edition 2024 with the `x86_64-pc-windows-gnu` host, and MinGW-w64 with GCC, windres and ar on PATH. The release script fetches packaging tools, checks dependencies, runs unit tests and builds the installer and checksum in `dist\`.

```powershell
. .\installer\release.ps1
.\installer\test-package.ps1
```

The packaging test requires WebView2. It installs, repairs and removes a test copy. Run the optional integration tests from the same shell with Edge, Python Playwright, cryptography and npm installed.

```powershell
npm.cmd install --prefix target/editor-check --ignore-scripts --no-audit --no-fund ace-builds@1.43.3 monaco-editor@0.52.2
cargo test --release --locked browser_and_tls -- --ignored --nocapture
cargo test --release --locked code_editors -- --ignored --nocapture
```

The editor regression test replays the Rust worker's planned actions in isolated Ace and Monaco instances in Edge. It checks Python field declarations with completion popups, tabs, blank lines and nested delimiters. It does not send system-wide keyboard input.
