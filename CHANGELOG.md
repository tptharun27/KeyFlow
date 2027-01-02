# KeyFlow Changelog

## [3.0.1](https://github.com/tptharun27/KeyFlow/releases/tag/v3.0.1) - Full-screen editors

- Fixed Code mode exiting browser full screen by dismissing completion suggestions without Esc. The fix runs on Windows and works with the v3.0.0 Android controller.
- Added full-screen regression tests for Ace and Monaco with suggestions open and bracket cleanup on and off.

## [3.0.0](https://github.com/tptharun27/KeyFlow/releases/tag/v3.0.0) - Windows and Android

- Scan the Windows QR code in the new Android companion. Compare the six digits and approve the connection once per session. No certificate setup is required.
- Start, pause, resume and stop jobs from your phone. Saved names help identify devices when reconnecting.
- Switch between light and dark themes, collapse the sidebar and follow pairing and typing progress.
- Check for newer stable GitHub releases in Settings on both platforms. Install v3 manually when upgrading from v2.

## [2.1.2] - Trusted phones (retired prerelease)

- Name or remove trusted phones in Settings. Use the QR code to reconnect without another PIN.
- Renamed the Windows app and installer to KeyFlow.

## [2.1.1] - Code mode bug fix

- Dismiss completion suggestions before Enter, including when bracket cleanup is off. This fixes missing Python field declarations when an editor accepts a suggestion instead of inserting a new line.
- Restore paced cleanup for automatic indentation and trailing brackets. Bracket cleanup defaults to on for Code mode and also runs on the final line without adding a newline. Use an empty editor because cleanup can remove text after the caret.
- Expand tabs to four paced spaces, preserve blank rows and keep progress tied to the source text.
- Add browser regression coverage in Ace and Monaco and check the desktop approval warning.

## [2.1.0] - Security patch

- Kept the desktop editor local by default. Optional phone access requires a trusted HTTPS certificate.
- Added expiring single-use pairing PINs, short-lived sessions, rate limits and desktop review of each controller request.
- Kept drafts and snippets in memory, tightened input and origin checks and added release dependency checks.
- See [the security review](SECURITY-REVIEW.md) for test coverage, upgrade steps and remaining risks.

## [2.0.0] - Major update

- Rebuilt KeyFlow for Windows x64 in Rust with a WebView2 dashboard, a responsive controller and a per-user installer.
- Removed product activation. Added a desktop editor, snippets, live speed changes and focus checks.
- Historical snapshot only. The original Rust sources were overwritten before version control. This commit preserves the controller assets recovered from the 2.0.0 executable, the dependency lockfile and shared build resources. The full Rust source starts at 2.1.0.
- Avoid running 2.0.0. Its LAN controller predates the HTTPS and desktop approval changes.

## [1.2.0] - 2026-10-11

### 🚀 Major Features & Complete Revamp
- **Code-Aware Auto-Indent Engine v2.0:**
  - Dismisses IDE autocomplete/IntelliSense popups and cleans up auto-closed trailing brackets/parens (`Shift+End` -> `Space` -> `Backspace`) before pressing `Enter`, preventing `Enter` from being consumed by autocomplete suggestions.
  - Resets `next_t` timing budget after every newline so the engine never sprints or drops characters at the start of a new line.
  - Paces leading indentation spaces (`>=12ms` per space) independently of high typing speeds so IDEs like VS Code never drop indentation even at Turbo speeds.
  - Streamlined to strictly **3 modes**: `Code`, `Shift+Enter`, and `Enter`.
- **Full-Featured Resizable Desktop App:**
  - Replaced the small static window with a resizable (`960x650`, min `800x560`) two-column desktop dashboard.
  - Added a top Menu Bar (`File`, `View`, `Settings`, `Build Info`) with dropdown menus, Always-on-Top toggle, PIN regeneration, URL/PIN clipboard copy, and a detailed **Build & System Information** dialog.
  - Added a live **Typing Monitor** card showing real-time progress, active mode, speed (CPS/WPM), PC-side Pause/Stop controls, and a timestamped **Activity & Telemetry Log**.
  - Bulletproof System Tray (`pystray`) integration with fallback icon generation so minimizing to tray works in all environments.
- **Mobile Web UI Revamp:**
  - Fixed segmented mode control CSS for 3 modes (`repeat(3, 1fr)`), fixed `localStorage` mode validation crash, added an indent/tab cleaner tool (`Clean`), and added live host state display.

---

## [1.1.0] - 2026-10-10

### 🚀 Major Features & QoL Updates
- **Complete Rebranding:** Renamed the entire project from "Autotyper" to **KeyFlow**.
- **Project Packaging:** Added standard Python project structure (`pyproject.toml`, `README.md`).
- **Persistent PIN:** Implemented persistent PIN logic saving to `~/.keyflow_pin`. Phone browser sessions no longer expire on PC script restart.
- **Auto-Port Fallback:** KeyFlow now automatically detects if default port `8765` is busy and sequentially searches for a free port, preventing startup crashes.
- **Web UI Focus Improvement:** The mobile web UI now auto-focuses the text area immediately after the "Clear" or "Undo" buttons are pressed, keeping the virtual keyboard open for faster pasting.
- **Modern Desktop UI:** Replaced the terminal CMD black screen with a dark-themed **CustomTkinter** desktop window displaying the QR code, link, and PIN.
- **Standalone Installer (`KeyFlowSetup.exe`):** Bundled the Python script, Flask server, dependencies, and UI into a single `.exe` using PyInstaller and Inno Setup 6.
- **System Tray Integration:** App window safely minimizes to the Windows System Tray rather than exiting.
- **Activation Security:** Added a built-in Activation Key system verified using `SHA-256` hashing.
