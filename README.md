<img src="assets/keyflow-v3.png" width="84" alt="KeyFlow logo">

# KeyFlow

Type into the active Windows editor from your PC or Android phone. Pair once per session, then start, pause, resume and stop typing from your phone.

**KeyFlow 3.0.1** for Windows x64 and Android 9+ · Designed and developed by **Tharun Pranav** ([@tptharun27](https://github.com/tptharun27))

**[Download for Windows](https://github.com/tptharun27/KeyFlow/releases/download/v3.0.1/KeyFlow-3.0.1-Windows-x64-Setup.exe)** · **[Download for Android](https://github.com/tptharun27/KeyFlow/releases/download/v3.0.1/KeyFlow-3.0.1-Android.apk)** · [Both apps in one ZIP](https://github.com/tptharun27/KeyFlow/releases/download/v3.0.1/KeyFlow-3.0.1.zip) · [Release notes and checksums](https://github.com/tptharun27/KeyFlow/releases/tag/v3.0.1)

The Windows app works on its own. The Android companion adds a QR scanner, editor and remote typing controls. Both apps support light and dark themes, collapsible navigation and on-demand update checks.

<p>
  <img src="docs/Windows.png" width="68%" alt="Windows dashboard in light mode with typing controls and device pairing">
  <img src="docs/Android-connect.png" width="23%" alt="Android pairing screen in dark mode with Scan QR code and Choose QR image">
</p>

## Pair your phone

1. Install `KeyFlow-3.0.1-Windows-x64-Setup.exe` on your PC and `KeyFlow-3.0.1-Android.apk` on your phone. Connect both devices to the same trusted private Wi-Fi. On the PC, open an empty destination editor, place your cursor, then open KeyFlow and choose **Pair a phone**.
2. Open **KeyFlow** on Android. Tap **Scan QR code**, allow camera access and point at the PC. You can also choose a QR image. Keep the image private and delete it after pairing.
3. Check the six digits on both screens and click **Pair** on your PC within one minute. Decline any unexpected request.
4. KeyFlow minimizes. Check that your editor is active, then tap **Start typing** on your phone. Set **Start delay** to **0 s** for immediate typing. You can run multiple jobs without another prompt.

Under **Settings → Saved phones**, give the phone a name to recognize it next time. Names are labels only. Each connection requires a new approval, including previously trusted phones. After upgrading from v2.1.2 you may need to save your phone name again. Only one controller can be active.

## Install or upgrade

1. Use Windows 10 x64 build 17763 or later, or Windows 11 x64. Quit earlier copies from the system tray. Save any drafts or snippets you want to keep.
2. The Windows installer has no Authenticode certificate. In the download folder, compare the output of `Get-FileHash .\KeyFlow-3.0.1-Windows-x64-Setup.exe -Algorithm SHA256` with the [Windows checksum](https://github.com/tptharun27/KeyFlow/releases/download/v3.0.1/KeyFlow-3.0.1-Windows-x64-Setup.exe.sha256).
3. Run Setup and launch **KeyFlow** from Start. Setup installs for your Windows account and downloads Microsoft Edge WebView2 if it is missing.

See [Getting started](installer/Getting%20started.txt) for pairing and uninstall instructions.

### Update either app

Open **Settings → Software updates → Check now**. KeyFlow checks the latest stable release on [GitHub](https://github.com/tptharun27/KeyFlow/releases). If a newer version exists, disconnect your controller, choose **Download & install** and follow the system prompts. Android may ask you to allow installs from KeyFlow. Return to KeyFlow and tap the install button again after granting access. You can turn that permission off afterwards.

**Upgrading from v2?** Install v3.0.1 manually once. Starting with v3, each app offers newer stable releases from GitHub. If you already have v3.0.1, the app reports that you’re up to date until a newer stable version is published.

## First typing job

1. Open a blank document in the destination app. Avoid terminals, password fields and forms that submit on Enter.
2. In KeyFlow, choose **Open editor**. Enter your text, set characters per second and allow enough time to switch windows.
3. Choose a line break mode and select **Start typing**. Click inside your document before the countdown ends.
4. **F8** stops typing. **F9** pauses or resumes it. Return to the original window before resuming. Switching to a different destination stops the job.

| Mode | Best for | What happens at a line break |
| --- | --- | --- |
| Code | Empty code editors with auto-indent | Dismisses suggestions, presses Enter and resets the editor's indentation before typing yours. |
| Shift+Enter | Apps that use Shift+Enter for a new line | Sends Shift+Enter. Check the app's send shortcut first. |
| Enter | Plain text | Sends Enter without code cleanup. |

### Code mode

In Windows v3.0.1, Code mode dismisses completion suggestions without pressing Esc. This keeps browser editors in full screen. After entering full screen, click inside an empty editor before starting. If you already use the v3.0.0 Android app, only the Windows installation needs this fix.

Tabs expand to four spaces. Whitespace-only rows stay blank. The last line gets bracket cleanup even without a final newline.

**Start in an empty editor with no selection.** The default **Clear auto-closed brackets** option uses Shift+End on lines with opening delimiters. This can erase any text to the right of the caret. If your editor has pairing turned off, turn cleanup off too. Code mode uses a temporary space followed by Backspace to close suggestions and Shift+Home to reset indentation. In editors that remap those keys, disable automatic indentation and pairing and try Enter mode instead.

Test a few lines before a long job. Editor extensions, keyboard shortcuts and input latency can affect the result. Check the output before running code.

## Browser and phone control

- On the same PC, choose **Open local browser** and enter the one-time PIN shown on the dashboard.
- Phone access starts off. Keep the QR private. It includes the session key and refreshes every three minutes while idle. Choose **New QR** to replace it immediately.
- The Android app bundles its interface. Controller messages use ChaCha20-Poly1305 with the key from the QR code. As a fallback, you can open the QR link in a phone browser. The browser page loads over HTTP and a hostile network can change it before it loads. Avoid public networks, shared networks you cannot trust, port forwarding and sensitive data.
- Pairing grants the controller permission to type in the active window. Disconnect when finished. Disconnecting stops the controller's job. Drafts and snippets last only for the session.

The [v2.1.0 security review](SECURITY-REVIEW.md) describes an earlier version. It does not cover this pairing method.

## Build and test

Use PowerShell 7 with the original publisher profile on the signing PC. Both builds use keys in `%LOCALAPPDATA%\KeyFlowPublisher`. Keep the keys and password material out of Git and release assets. Windows protects the secrets for the signing account. Preserve access to that profile. A new key will break the update path for existing installations.

For Android, install JDK 17+, Android SDK platform 36 and build-tools 36.0.0. Set `ANDROID_HOME` and put the JDK tools on PATH. Run `.\android\build.ps1` to compile, sign and verify the APK. The script checks the SHA-256 of ZXing before use.


For Windows, use Windows x64, Python 3, a Rust toolchain supporting edition 2024 with the `x86_64-pc-windows-gnu` host, and MinGW-w64 with GCC, windres and ar on PATH. The release script fetches packaging tools, checks dependencies, runs unit tests and builds the installer and checksum in `dist\`.

```powershell
. .\installer\release.ps1
.\installer\test-package.ps1
```

The packaging test requires WebView2. It installs, repairs and removes a test copy. Run the optional integration tests from the same shell with Edge, Python Playwright, OpenCV, NumPy and npm installed.

```powershell
npm.cmd install --prefix target/editor-check --ignore-scripts --no-audit --no-fund ace-builds@1.43.3 monaco-editor@0.52.2
cargo test --release --locked browser_and_phone -- --ignored --nocapture
cargo test --release --locked code_editors -- --ignored --nocapture
```

The editor regression test replays the Rust worker's planned actions in isolated Ace and Monaco instances in Edge. It checks Python field declarations with completion popups, tabs, blank lines and nested delimiters. It does not send system-wide keyboard input.

For a combined test, build the APK first, set `$env:KEYFLOW_TEST_APK='1'` and run the browser test above. It exercises the bundled web assets, Java QR decoder and HTTP client against the Windows test server with a simulated Android message port. Camera, permissions, system installation and background behavior still need device testing.

## Publishing updates

For each stable tag such as `v3.0.1`, attach the matching Windows setup EXE, its detached `.exe.sig` file and the signed Android APK as individual release assets. Use the exact filenames produced by the builds. Include the SHA-256 files for manual verification. Increment the Android version code for every release and mark the release as **Latest** after verifying the uploads. Both clients check the GitHub asset digest. Windows also verifies the setup signature with the embedded publisher key. Android checks the package name, version and signing certificate before opening the system installer.
