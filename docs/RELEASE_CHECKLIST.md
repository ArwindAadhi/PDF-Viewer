# Release checklist

| Step | State for 1.0.0-rc.3 (Windows) |
|---|---|
| Version in `tauri.conf.json`, `Cargo.toml`, `package.json` | done |
| `python scripts/licenses.py` | done |
| `cargo audit`, `npm audit`, `cargo deny check licenses` | done |
| Newest PDFium in `src-tauri/native` | check before every release |
| Tests of QA_RESULTS | done |
| `npx tauri build` | done, 22.1 MiB (23.2 MB) |
| `scripts/test-installer.ps1 <installer>` | done |
| Checksum beside the installer | done, `release/SHA256SUMS.txt` |
| Sign the installer | open: needs a paid certificate; until then SmartScreen warns |
| `scripts/android-build.sh`, copy to `release/` | rc.2 only; try it on a phone: open |
| Mac: start `mac.yml` with a tag `mac-build-*` | done with `mac-build-2`, passed, 5 minutes. Costs Actions allowance; check the use first |
| Print on paper, read real documents | open, for the owner |
| Push `rust-rebuild` | done up to rc.2; the commits of rc.3 are local and need a new approval |
| Merge into `main`, publish | open, only when the owner asks |
