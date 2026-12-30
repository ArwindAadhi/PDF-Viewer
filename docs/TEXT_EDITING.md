# Changing text that is already in a PDF

Code: `crates/document-editor/src/retext`, commands `text_*` in `src-tauri/src/edit.rs`, interface `frontend/src/reader/TextLayer.tsx`.

## How it works
1. `scan.rs` reads the drawing commands of the page, including forms used inside it, and knows place, font and colour of each letter.
2. `layout.rs` puts letters together to lines and paragraphs. Drawn lines, cell borders and gaps separate them. Words divided at the
   end of a line are joined with a soft hyphen.
3. `change.rs` rewrites only the commands of the changed text and puts what follows back in its place. Nothing is covered up: the old
   words leave the file, also from the hidden wording for screen readers. A form shared by pages is copied first.
4. `find.rs` chooses the font for each word: the one in the PDF if it has all letters, then the same font installed in Windows, then the
   closest by measurements, which the app names. Fonts that forbid embedding are not used. If no font has a letter, the change is refused.
5. While typing, the page is drawn from a temporary copy. When typing ends, it becomes one step of undo and part of the recovery data.

PDFium's own text functions were not enough: they do not wrap, do not add letters to the fonts in a PDF, and rewrite the whole page.

## Limits
- Refused with a message: text from right to left, vertical text, text without information about its letters, text drawn twice on top of
  itself or used as a cut-out, invisible text of scans, files whose owner forbids changes.
- Lines under words are separate drawings and do not grow with the text.
- Paragraphs are recognised from positions. If that is not certain, each line stands for itself and does not wrap.
- Justified paragraphs of only two lines are not stretched again.
- Changing a signed document removes its signatures, after a warning.
- Hidden on phones. The engine is shared, but it was only tried on Windows.
