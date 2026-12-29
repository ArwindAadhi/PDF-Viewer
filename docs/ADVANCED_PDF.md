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
| Signing with a certificate | PASS with synthetic certificates | From a .pfx/.p12 file or the Windows certificate store; invisible, in a drawn box or in an existing field. PAdES baseline B (`ETSI.CAdES.detached`) made by Windows cryptography; always a new file, added at the end so earlier signatures stay valid. Checked with OpenSSL, qpdf and our own checker. A self-made certificate is possible, and the app says that others will not trust it. No time-stamp service: the time is the clock of the PC |
| Signing with a smart card or USB token, trust in Adobe Reader | NOT TESTED | Uses the Windows key interfaces, so the key stays on the card; no device and no Adobe Reader here |
| PDF/A | PARTIAL | Basic rules only; the app says that this proves nothing |
| Accessibility | PARTIAL | Signs such as tags, language, headings, missing descriptions |
| Integrity | PASS, app | Missing objects, damaged streams, every page drawn once |
| Smaller copies | PASS, app | Pictures reduced to the resolution at which they are shown, equal data stored once. Scan: 12.6 to 3.0 MB. CMYK and 1-bit pictures are left alone |
| Differences between two PDFs | PASS, app | Pages are matched, changed words marked; pages with equal words are compared as pictures |
| Repeated pages | PASS, app | Same picture and same text. Two scans of one sheet are not recognised as equal |
| Fast web view (linearized) copy | PASS, app | qpdf 12.4.4 (Apache-2.0) as a separate program with limited time and memory, 8 MB, part of the app. Its own check of the tables runs on every copy. Passwords stay and reach qpdf through a pipe, never a command line. A signed document loses its signature in the copy, so the app asks first |
