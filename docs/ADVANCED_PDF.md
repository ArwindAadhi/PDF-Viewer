# Advanced PDF features

Status of Part 11. PASS means tested automatically; "app" means also used in the running app (`tests/ui/inspect.mjs`).

| Feature | Status | How, and limits |
|---|---|---|
| Open with a password, wrong password corrected | PASS, app | PDFium |
| Set password and limits, remove them | PASS, app | AES-256 through lopdf. Limits need an owner password. A reader without that right is refused |
| Permission inspection | PASS, app | Document properties |
| Attached files: list and save | PASS, app | Names are cleaned so that they cannot choose a folder |
| Fonts, layers, scripts, links | PASS, app | Scripts and launch commands are counted, never run |
| Digital signature check | PASS (Rust), app for an invalid one | Windows CryptoAPI, no network: withdrawn certificates are not detected. `adbe.pkcs7.detached` and `ETSI.CAdES.detached` only; time stamps are named but not checked |
| Signing with a certificate | NOT IMPLEMENTED | Drawn signatures are pictures and are described so |
| PDF/A | PARTIAL | Basic rules only; the app says that this proves nothing |
| Accessibility | PARTIAL | Signs such as tags, language, headings, missing descriptions |
| Integrity | PASS, app | Missing objects, damaged streams, every page drawn once |
| Smaller copies | PASS, app | Pictures reduced to the resolution at which they are shown, equal data stored once. Scan: 12.6 to 3.0 MB. CMYK and 1-bit pictures are left alone |
| Differences between two PDFs | PASS, app | Pages are matched, changed words marked; pages with equal words are compared as pictures |
| Repeated pages | PASS, app | Same picture and same text. Two scans of one sheet are not recognised as equal |
| Fast web view (linearized) output | NOT IMPLEMENTED | lopdf cannot write it. Such files open normally |
