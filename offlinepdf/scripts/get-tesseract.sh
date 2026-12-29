#!/usr/bin/env bash
# Unpacks Tesseract and some language data into .dev/engines for tests. Nothing is installed or run. Needs 7-Zip.
set -e
cd "$(dirname "$0")/../.." && D=.dev/engines
mkdir -p $D/tesseract-download $D/tesseract
F=$D/tesseract-download/setup.exe
[ -f $F ] || curl -fsSL -o $F https://github.com/tesseract-ocr/tesseract/releases/download/5.5.0/tesseract-ocr-w64-setup-5.5.0.20241111.exe
"/c/Program Files/7-Zip/7z.exe" x -y -o$D/tesseract $F > /dev/null
for l in eng osd deu; do
  [ -f $D/tesseract/tessdata/$l.traineddata ] || curl -fsSL -o $D/tesseract/tessdata/$l.traineddata https://github.com/tesseract-ocr/tessdata_fast/raw/main/$l.traineddata
done
# The fast data makes many mistakes in Tamil; the larger "best" data does not.
[ "$(stat -c %s $D/tesseract/tessdata/tam.traineddata 2>/dev/null || echo 0)" -gt 5000000 ] || curl -fsSL -o $D/tesseract/tessdata/tam.traineddata https://github.com/tesseract-ocr/tessdata_best/raw/main/tam.traineddata
sha256sum $F; ls -la $D/tesseract/tessdata/*.traineddata; du -sh $D/tesseract
