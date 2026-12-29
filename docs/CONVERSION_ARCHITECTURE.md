# Conversion

- `crates/conversion-core`: format table (`targets`), converters, result check. It knows nothing about the app; the `Host`
  trait supplies the PDF engine, page layout, LibreOffice location, a temporary folder, output and progress.
- `src-tauri/src/convert.rs`: queue with two workers, cancel, retry, history (SQLite, last 500).
- `src-tauri/src/webprint.rs`: lays out HTML as PDF in a hidden WebView2 window.
- `frontend/src/convert`: the Conversion Studio screen and its state, which survives switching to a document.

## Rules
- Originals are only read. A result gets a free name ("notes (2).pdf"), is written to a temporary file and then renamed.
- PDF, DOCX and XLSX results are opened again before they are written; a failed check writes nothing.
- A failed or stopped job deletes only the files it made itself.
- File types come from the content; the extension decides only where contents look alike.
- Passwords stay in memory with the job and are never stored or logged.

## Untrusted files
- ZIP-based formats: limits on part size and count. A panic in a converter fails the job, not the app.
- Page layout window: scripts off, content policy `default-src 'none'` with embedded pictures only, navigation blocked, and
  all app commands refused for any window other than the main one.
- LibreOffice: separate process on a copy named `in.<ext>`; own profile per worker with macros, active content and link
  updates off; 5 minute limit; 3 GB memory limit; a Windows job object ends it and its helpers on stop, timeout or app exit.
  It is not sandboxed beyond that: it runs with the user's rights, and its network access is not blocked by the system.

## LibreOffice is optional
It is found in the folder chosen in Settings or in Program Files, never downloaded or installed by the app. Formats that
need it are not offered without it. A new profile took about 14 s for the first file, later files 5 to 6 s (single
measurements on this PC). For development: `scripts/get-libreoffice.ps1` unpacks it into `.dev`.
