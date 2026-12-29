# Plan and state

The full brief is MASTER_PROMPT.md. Order and details of the work: IMPLEMENTATION_LOG.md.

| Phase | State | Commit |
|---|---|---|
| 0 Audit, backup, branch | done | d13c29c |
| 1 Engine proof (PDFium) | done | dafa5d1 and later |
| 2–3 Base and viewer | done | up to 68e0097 |
| 4 Notes and page editing | done | up to 68e0097 |
| 5 Conversion Studio | done | 3ce8036 |
| 6 Text recognition, protection, signatures, comparison | done; certificate signing and linearized output not built | 0a173bc, 9a6fefa, 5c88da8 |
| 7 Library | done | 88a849c |
| 8 Speed | done; two kinds of file and program start miss 200 ms | e1282cc |
| 9 Windows checks, feasibility of other systems | done for Windows; others only assessed | with phase 10 |
| 10 Installer, licences, security, report | done as release candidate | this commit |

## Possible next steps
Try real documents; print on paper; decide about a signing certificate for the installer; replace the old Flutter app in `main`.
