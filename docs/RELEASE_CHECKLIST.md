# Release checklist

| Step | State for 1.0.0-rc.1 |
|---|---|
| Version in `tauri.conf.json`, `Cargo.toml`, `package.json` | done |
| `python scripts/licenses.py` | done |
| `cargo audit`, `npm audit`, `cargo deny check licenses` | done |
| Newest PDFium in `src-tauri/native` | check before every release |
| Tests of QA_RESULTS | done |
| `npx tauri build` | done, 10.5 MB |
| `scripts/test-installer.ps1 <installer>` | done |
| Checksum beside the installer | done, `release/SHA256SUMS.txt` |
| Sign the installer | open: needs a paid certificate; until then SmartScreen warns |
| Print on paper, read real documents | open, for the owner |
| Push, tag, merge into `main`, publish | open, only when the owner asks |
