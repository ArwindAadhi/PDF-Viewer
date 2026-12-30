# Plan and state

The full brief is MASTER_PROMPT.md. Order and details of the work: IMPLEMENTATION_LOG.md.

| Phase | State | Commit |
|---|---|---|
| 0 Audit, backup, branch | done | d13c29c |
| 1 Engine proof (PDFium) | done | dafa5d1 and later |
| 2–3 Base and viewer | done | up to 68e0097 |
| 4 Notes and page editing | done | up to 68e0097 |
| 5 Conversion Studio | done | 3ce8036 |
| 6 Text recognition, protection, signatures, comparison | done; certificate signing and linearized output added in rc.2 | 0a173bc, 9a6fefa, 5c88da8 |
| 7 Library | done | 88a849c |
| 8 Speed | done; two kinds of file and program start miss 200 ms | e1282cc |
| 9 Windows checks, feasibility of other systems | done for Windows; others only assessed | with phase 10 |
| 10 Installer, licences, security, report | done as release candidate | 70eb2fb |
| After 10: fast web view, certificate signing, XFA forms | done | cda6c9b, ff25525, f5419ab |
| After 10: changing text in a PDF | done on Windows, rc.3 | 4520ecd |
| After 10: Android | package built; not tried on a phone | 93adc8b |
| After 10: Mac | built and passed on GitHub (`mac-build-2`) | 281b70d |

## Possible next steps
Try the Android package on a phone; try real documents; print on paper; decide about a signing certificate for the installer; replace the old Flutter app in `main`.
