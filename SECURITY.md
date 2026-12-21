# Security policy

## Reporting a vulnerability

Please do not open a public issue for security-sensitive reports. Contact the
maintainers privately (for example through the repository's private security
advisory feature) with:

- a description of the issue and its impact,
- steps to reproduce,
- affected version/commit,
- any relevant logs with secrets removed.

You should receive an acknowledgement within a reasonable time. Please allow
time for a fix before public disclosure.

## Scope

CleanNet runs a loopback HTTP proxy and sets it as the current user's system
proxy (Windows, macOS or GNOME) while protection is on. Security-sensitive areas
include:

- proxy request parsing, CONNECT handling and HTTPS decryption,
- the local root certificate: generation, storage, trust-store install and removal,
- the local API for the browser extension (`127.0.0.1:<port>/cleannet/v1/`),
- code injected into pages (element hiding, scriptlets, userscripts, the
  CleanNet Assistant button) and its Content-Security-Policy handling,
- system proxy backup/restore and crash recovery,
- filter list, custom filter and userscript downloads,
- Parental control enforcement and its password,
- the desktop interface (settings files, file dialogs, tray commands),
- the browser extension.

## Design boundaries

- The proxy listens only on `127.0.0.1` and the listener is closed when
  protection stops.
- Any process running as the same user can use the loopback proxy while
  protection is on. System proxies have no way to require credentials from
  ordinary browser traffic, so do not treat the proxy as an authenticated
  service.
- HTTPS is tunnelled without decryption unless the user turns on HTTPS
  filtering and installs CleanNet's certificate. That certificate authority is
  generated on the user's machine; its private key is stored in the CleanNet
  data folder and is never uploaded. A report showing that the key can be read
  or used by another user account is in scope.
- Injected page code is admitted by the page's own Content-Security-Policy
  only by hash or nonce.
- The Parental control password is stored as a salted hash. It protects
  CleanNet's settings, not the computer: someone with administrator rights
  can always remove the proxy.
- No browsing content or credentials are uploaded.
- Third-party userscripts are not bundled. They are downloaded from their
  publishers only when the user turns them on, and then run on filtered pages.
