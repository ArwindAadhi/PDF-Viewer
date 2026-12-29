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
| XFA forms | PASS with synthetic forms and samples of the PDFium project | See "XFA forms" below. Official forms and reopening in Adobe Reader NOT TESTED |
| Signing with a smart card or USB token, trust in Adobe Reader | NOT TESTED | Uses the Windows key interfaces, so the key stays on the card; no device and no Adobe Reader here |
| PDF/A | PARTIAL | Basic rules only; the app says that this proves nothing |
| Accessibility | PARTIAL | Signs such as tags, language, headings, missing descriptions |
| Integrity | PASS, app | Missing objects, damaged streams, every page drawn once |
| Smaller copies | PASS, app | Pictures reduced to the resolution at which they are shown, equal data stored once. Scan: 12.6 to 3.0 MB. CMYK and 1-bit pictures are left alone |
| Differences between two PDFs | PASS, app | Pages are matched, changed words marked; pages with equal words are compared as pictures |
| Repeated pages | PASS, app | Same picture and same text. Two scans of one sheet are not recognised as equal |
| Fast web view (linearized) copy | PASS, app | qpdf 12.4.4 (Apache-2.0) as a separate program with limited time and memory, 8 MB, part of the app. Its own check of the tables runs on every copy. Passwords stay and reach qpdf through a pipe, never a command line. A signed document loses its signature in the copy, so the app asks first |

## XFA forms
Measured with the PDFium build 8230 with V8 and XFA of the same source as the normal engine: 32.7 MB (13.6 MB packed), about
10 ms to load, 10 to 70 ms to open a form, 30 to 350 ms for the first page, 20 to 45 MB of memory. All 17 sample forms opened.

- The engine contains a script machine, and XFA code had many security flaws in the past. So it is loaded only for these forms,
  in a process of its own inside a Windows AppContainer without any right, with one process and 1 GB of memory at most. A test
  confirms that reading and writing files, the network and starting programs all fail there.
- PDFium's own saving damages forms: it adds a line break before every text and loses formatted labels. So only the filled-in
  data is taken from it, corrected, and put into the original file. Tests compare the pictures before and after: no difference.
- PDFium does not save forms that are stored in one piece. They are divided in memory before they are opened.
- A form that hangs is ended after 20 seconds; one that keeps asking questions gets no more windows after ten.
- Signed forms can be filled in but not saved. Extra rights that Adobe granted for a file are removed when saving.
- Input methods for other languages use an invisible text box; tested only with direct typing, not with a real input method.
