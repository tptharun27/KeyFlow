# KeyFlow Free 2.1.0 security review

**Update before sharing.** The fixes are in KeyFlow-Free-2.1.0-Windows-x64-Setup.exe. They do not protect a running copy of 2.0.0. Save any needed text from the old version, choose Quit KeyFlow in the tray, then install 2.1.0. Stop using the older installer. Review the migration notes in [Getting started](installer/Getting%20started.txt).

## Scope and security decisions

The scope was the Rust Windows application, its embedded browser controller, the local network service, WebView2 integration, dependency graph and Windows packaging. The review covered source and defensive regression tests. It did not include penetration testing, recovery of source from the original Python build, an independent compliance assessment, or examination of personal browser profiles. This folder has no Git history to scan.

KeyFlow can type into the active Windows application. The protected assets are control of that keyboard, the user's text, pairing credentials, TLS keys and release files. The trust boundaries are the Windows account, WebView, browser, local network, and build and installation tools. Other programs running as the same Windows user and the destination app are outside the protection provided here.

| # | Check | Finding and disposition |
|---|---|---|
| 1 | Hardcoded secrets and API keys | No embedded production key found in reviewed sources or the targeted pattern scan. Removed the fixed PIN environment override. Pairing material is generated in memory. |
| 2 | Authentication and authorization | Replaced the reusable PIN with a single-use PIN valid for three minutes. A successful exchange issues an in-memory 256-bit bearer credential bound to the client IP. |
| 3 | Broken access control | Separated desktop and controller privileges. Each browser job requires PC review and approval of that exact request within 60 seconds. Browser sessions cannot operate desktop-owned jobs. |
| 4 | API endpoints | Narrowed methods, checked authority and browser origin, required a custom header and JSON, rejected query parameters and rechecked authorization after body reads. No cross-origin grants. |
| 5 | Data storage | Removed automatic saving of PINs, drafts and snippets. Settings can persist. Plaintext in previous browser profiles is outside the update and needs separate cleanup. |
| 6 | Encryption | TLS uses rustls and the ring provider with standard protocol defaults. No custom cryptography. The provider emits a deprecation warning because it lacks post-quantum support. The app does not generate or distribute private keys. |
| 7 | Network and TLS | Replaced default network-wide HTTP with loopback HTTP. Optional phone access uses a separate HTTPS listener on a private IPv4 interface. It requires a matching certificate and key. The phone browser must validate the host and trust chain. No plaintext phone fallback. |
| 8 | Android manifest | Not applicable. There is no Android package. |
| 9 | Exported components | No Android activities, providers, receivers or services. Windows network and IPC surfaces are addressed separately. |
| 10 | Intents and deep links | No registered application link handler. QR codes contain only an address. Removed query and fragment PIN login. |
| 11 | WebView | InPrivate mode, developer tools disabled, downloads and new windows denied, navigation limited to the exact loopback page. Added restricted content, frame, origin, referrer, cache and permissions headers. |
| 12 | Input and injection | Typed schemas reject unknown fields, invalid modes, ranges, unsupported control characters and directional overrides. Bound text length to 200,000 characters. Render text through DOM text properties. Enter may execute commands in the receiving application, so review the preview and choose an empty editor. |
| 13 | Session management | One controller at a time. Expiry after 10 inactive minutes or 30 total. Polling does not extend idle time. Rotation, disconnect and access changes revoke the session and cancel its pending or active jobs. |
| 14 | Permissions | Installer uses the current account. No new administrator access, firewall rule, certificate-store change, service or startup task. F8 and F9 are registered while jobs run. |
| 15 | Logs | The application log is memory-only and limited to 100 events. Job previews, submitted text, bearer credentials and PINs are excluded. Counts and modes remain visible to the desktop. |
| 16 | Dependency vulnerabilities | Upgraded Tao from 0.35.3 to 0.37.3. Cargo Audit 0.23.0 reported zero entries in the vulnerability category. Two remaining lockfile warnings affect packages excluded from the Windows runtime and build graph. See evidence below. |
| 17 | APK reverse engineering | No APK to assess. Treat shipped Windows binaries and JavaScript as readable. |
| 18 | Obfuscation | Release symbols stripped. Authorization is enforced server-side. No process masking or obfuscation used as a security boundary. |
| 19 | Debug and release | Locked optimized release, no WebView developer tools, no runtime test credential. Browser fixtures are compiled only under Rust test configuration. |
| 20 | Backup and leakage | New drafts and snippets remain in session memory. Clearing KeyFlow cannot erase prior profile backups, clipboard history, page files, crash dumps or data received by another app. |
| 21 | File system | Per-user install and profile locations. TLS input files are limited to regular files up to 64 KiB. The operator must secure the private key and its containing directories with Windows permissions. |
| 22 | Rate limiting | Five failed pairing attempts invalidate the code. Per-process budgets cap requests per peer, starts and controller commands. Desktop revocation remains available independently of controller limits. |
| 23 | Prompt injection | No model or prompt execution. Submitted text is treated as data and previewed before browser-initiated typing. |
| 24 | AI model access | No AI endpoint, model or SDK. |
| 25 | Chat history | No chat service. Draft and snippet privacy is covered under items 5 and 20. |
| 26 | Markdown | No Markdown or arbitrary HTML renderer. Preview and activity text use text-only DOM operations. |
| 27 | Clipboard | PIN copy action removed. Only the connection URL can be copied by the app. Pasting requires an explicit user action. KeyFlow does not clear or control Windows clipboard history. |
| 28 | Third-party SDK | Microsoft WebView2 loader signature and exact SDK file match checked. The bootstrapper signature is checked at packaging. Installed runtime updates remain the responsibility of Microsoft Edge Update or the device administrator. |
| 29 | Tampering | SHA-256 sidecar generated and checked. The release has no publisher signature. A checksum sent alongside the binary cannot authenticate its publisher. A trusted signing certificate is still needed. |
| 30 | Supply chain | Cargo.lock, locked builds and tests, RustSec gate, pinned audit tool, compiler and SDK checks, loader comparison and staged-release hash check. The build machine and registry cache must remain trusted. |
| 31 | Error handling | Validation failures use bounded application errors. No stack traces returned to browsers. Startup reports runtime problems without exposing underlying exception details. Resource exhaustion and process failure cannot be ruled out. |
| 32 | Custom endpoints | No arbitrary remote backend. Optional host.txt accepts a DNS name only. Local API actions are fixed and the network generation is checked against active server state. |
| 33 | Denial of service | Separate connection pools for local and HTTPS traffic, 32 concurrent connections per listener, timeouts, bounded headers and bodies, capped peer records, one pending request and one job. No sustained load test or availability guarantee. |
| 34 | IPC | WebView messages require the exact source URI and an allowlisted action. IPC accepts no arbitrary file, shell or destination URL. Local administrator API calls also require an independent process credential. |
| 35 | OWASP MASVS | This release is Windows software with a mobile browser client. MASVS certification is not claimed. Applicable storage, network, authentication and privacy controls were reviewed individually. |

## Verification and boundaries

- Nine Rust tests passed. A separate browser and HTTPS integration test passed, giving ten tests in total. It used a disposable certificate, explicit test-only trust and IP validation, without changing the Windows trust store. The Edge browser test exercised pairing, safe preview, decline, snippet clearing, responsive widths and disconnect. No live text was sent to external applications during this review.
- The compiled app opened in desktop-only mode and rejected an unauthenticated status request. A physical phone on a separate network was not tested.
- The installed 2.0.0 session was preserved. Installation, repair, shortcut creation, file hashes, WebView2 detection and uninstall passed using a temporary product identity with the same payload. In-place upgrade of the running installation and first-time download of WebView2 were not exercised.
- The RustSec snapshot contained 1,701 advisories at revision `a55cc7fefab101e5223852f9110e3f61692a139b`. The remaining warnings concern [glib](https://rustsec.org/advisories/RUSTSEC-2024-0429.html) and [proc-macro-error](https://rustsec.org/advisories/RUSTSEC-2024-0370.html). Neither appeared in the Windows x64 GNU dependency tree including build dependencies. Recheck on every release and before adding another platform.
- Security guidance used includes [OWASP session management](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html), [browser storage](https://cheatsheetseries.owasp.org/cheatsheets/HTML5_Security_Cheat_Sheet.html), [transport security](https://cheatsheetseries.owasp.org/cheatsheets/Transport_Layer_Security_Cheat_Sheet.html), [Microsoft WebView2 security](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security) and [OWASP MASVS scope](https://mas.owasp.org/MASVS/).

## Release verification

The setup file is `KeyFlow-Free-2.1.0-Windows-x64-Setup.exe`. Its SHA-256 digest is `E3B7C05A338983C89502C7BFD5CCBDF509F3816E8917B10C6D859F111DC6C151`.

Build with `installer/release.ps1` on the configured Windows GNU toolchain. Run `cargo test --release --locked browser_and_tls -- --ignored --nocapture` using the same build environment with Python, cryptography, Playwright and Edge available. Run `installer/test-package.ps1` for packaging checks.
