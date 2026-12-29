# Release checklist

| Step | State for 1.0.0-rc.2 |
|---|---|
| Version in `tauri.conf.json`, `Cargo.toml`, `package.json` | done |
| `python scripts/licenses.py` | done |
| `cargo audit`, `npm audit`, `cargo deny check licenses` | done |
| Newest PDFium in `src-tauri/native` | check before every release |
| Tests of QA_RESULTS | done |
| `npx tauri build` | done, 22.9 MB |
| `scripts/test-installer.ps1 <installer>` | done |
| Checksum beside the installer | done, `release/SHA256SUMS.txt` |
| Sign the installer | open: needs a paid certificate; until then SmartScreen warns |
| `scripts/android-build.sh`, copy to `release/` | done; try it on a phone: open |
| Mac: start `mac.yml` with a tag `mac-build-*` | first run took 4 minutes and failed at opening a PDF; run again with the fix. Costs Actions allowance; check the use first |
| Print on paper, read real documents | open, for the owner |
| Push `rust-rebuild` | approved by the owner on 2026-12-29 |
| Merge into `main`, publish | open, only when the owner asks |
