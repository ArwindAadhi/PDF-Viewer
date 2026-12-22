import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

/// Pure-Dart deterministic PDF fixture generator for OfflinePDF tests and
/// benchmarks. Generates valid, non-trivial local PDF files without external
/// dependencies or network calls.
class PdfFixtureGenerator {
  static const List<int> _pdfPadding = <int>[
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41,
    0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80,
    0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
  ];

  /// Generates all 8 benchmark fixtures into [outputDir] unless already present
  /// (or when [overwrite] is true).
  static Future<Map<String, File>> generateAll(
    Directory outputDir, {
    bool overwrite = false,
  }) async {
    await outputDir.create(recursive: true);

    final fixtures = <String, File>{};

    fixtures['ordinary'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}01_ordinary.pdf'),
      overwrite: overwrite,
      writer: (file) => writeTextPdf(file, pageCount: 12, includeOutline: true),
    );

    fixtures['large_1000plus'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}02_large_1200p.pdf'),
      overwrite: overwrite,
      writer: (file) => writeTextPdf(
        file,
        pageCount: 1200,
        includeOutline: true,
        outlineStride: 100,
      ),
    );

    fixtures['huge_100mb'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}03_huge_110mb.pdf'),
      overwrite: overwrite,
      writer: (file) => writeHugePdf(file, targetBytes: 112 * 1024 * 1024),
    );

    fixtures['scanned_image_only'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}04_scanned_image_only.pdf'),
      overwrite: overwrite,
      writer: (file) => writeScannedImagePdf(file, pageCount: 20),
    );

    fixtures['linearized'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}05_linearized.pdf'),
      overwrite: overwrite,
      writer: (file) => writeLinearizedLikePdf(file, pageCount: 40),
    );

    fixtures['non_linearized'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}06_non_linearized.pdf'),
      overwrite: overwrite,
      writer: (file) => writeNonLinearizedPdf(file, pageCount: 40),
    );

    fixtures['password_protected'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}07_password_protected.pdf'),
      overwrite: overwrite,
      writer: (file) => writeEncryptedPdf(
        file,
        userPassword: 'offline123',
        pageCount: 5,
      ),
    );

    fixtures['damaged_xref'] = await _ensureFile(
      File('${outputDir.path}${Platform.pathSeparator}08_damaged_xref.pdf'),
      overwrite: overwrite,
      writer: (file) => writeDamagedXrefPdf(file, pageCount: 8),
    );

    return fixtures;
  }

  static Future<File> _ensureFile(
    File file, {
    required bool overwrite,
    required Future<void> Function(File file) writer,
  }) async {
    if (overwrite || !await file.exists() || (await file.length()) == 0) {
      await writer(file);
    }
    return file;
  }

  /// Writes a standard multi-page text/vector PDF with optional outline bookmarks.
  static Future<void> writeTextPdf(
    File file, {
    required int pageCount,
    bool includeOutline = false,
    int outlineStride = 1,
  }) async {
    final builder = _PdfBuilder();
    final catalogId = builder.reserveId();
    final pagesId = builder.reserveId();
    final fontId = builder.reserveId();
    final outlineId = includeOutline ? builder.reserveId() : null;

    builder.setObject(
      fontId,
      '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    );

    final pageIds = <int>[];
    for (var i = 1; i <= pageCount; i++) {
      final pageId = builder.reserveId();
      final contentId = builder.reserveId();
      pageIds.add(pageId);

      final stream = _buildSamplePageStream(i, pageCount);
      builder.setStreamObject(contentId, '', latin1.encode(stream));
      builder.setObject(
        pageId,
        '<< /Type /Page /Parent $pagesId 0 R '
        '/MediaBox [0 0 612 792] '
        '/Resources << /Font << /F1 $fontId 0 R >> >> '
        '/Contents $contentId 0 R >>',
      );
    }

    if (includeOutline && outlineId != null) {
      final outlineItemIds = <int>[];
      final targetPages = <int>[];
      for (var p = 1; p <= pageCount; p += outlineStride) {
        outlineItemIds.add(builder.reserveId());
        targetPages.add(p);
      }
      for (var idx = 0; idx < outlineItemIds.length; idx++) {
        final itemId = outlineItemIds[idx];
        final prev = idx > 0 ? '/Prev ${outlineItemIds[idx - 1]} 0 R ' : '';
        final next = idx + 1 < outlineItemIds.length
            ? '/Next ${outlineItemIds[idx + 1]} 0 R '
            : '';
        final targetPageObj = pageIds[targetPages[idx] - 1];
        builder.setObject(
          itemId,
          '<< /Title (Section Page ${targetPages[idx]}) '
          '/Parent $outlineId 0 R $prev$next'
          '/Dest [$targetPageObj 0 R /Fit] >>',
        );
      }
      builder.setObject(
        outlineId,
        '<< /Type /Outlines /First ${outlineItemIds.first} 0 R '
        '/Last ${outlineItemIds.last} 0 R /Count ${outlineItemIds.length} >>',
      );
    }

    final kids = pageIds.map((id) => '$id 0 R').join(' ');
    builder.setObject(
      pagesId,
      '<< /Type /Pages /Count $pageCount /Kids [$kids] >>',
    );
    final outlineEntry = outlineId != null ? ' /Outlines $outlineId 0 R' : '';
    builder.setObject(
      catalogId,
      '<< /Type /Catalog /Pages $pagesId 0 R$outlineEntry >>',
    );

    await builder.writeToFile(file, rootId: catalogId);
  }

  /// Writes a >100 MB PDF with uncompressed raster page payloads streamed
  /// sequentially so generating it takes < 2 seconds and minimal RAM.
  static Future<void> writeHugePdf(
    File file, {
    required int targetBytes,
  }) async {
    const pagesCount = 60;
    const imgW = 1024;
    const imgH = 640; // ~1.96 MB raw RGB per page => ~118 MB total
    final row = Uint8List(imgW * 3);
    for (var x = 0; x < imgW; x++) {
      row[x * 3] = (x * 7) & 0xFF;
      row[x * 3 + 1] = (x * 13) & 0xFF;
      row[x * 3 + 2] = 180;
    }
    final imagePayload = Uint8List(imgW * imgH * 3);
    for (var y = 0; y < imgH; y++) {
      imagePayload.setRange(y * row.length, (y + 1) * row.length, row);
    }

    final raf = await file.open(mode: FileMode.write);
    try {
      final offsets = <int, int>{};
      var pos = 0;

      Future<void> writeBytes(List<int> bytes) async {
        await raf.writeFrom(bytes);
        pos += bytes.length;
      }

      Future<void> writeAscii(String s) => writeBytes(latin1.encode(s));

      await writeAscii('%PDF-1.4\n%\xE2\xE3\xCF\xD3\n');

      // Obj 1: Catalog, Obj 2: Pages, Obj 3: Font
      // Page i: pageObj, contentObj, imageObj (3 objects per page)
      const catalogId = 1;
      const pagesId = 2;
      const fontId = 3;

      offsets[fontId] = pos;
      await writeAscii(
        '$fontId 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n',
      );

      final pageIds = <int>[];
      var nextId = 4;
      for (var p = 1; p <= pagesCount; p++) {
        final pageId = nextId++;
        final contentId = nextId++;
        final imageId = nextId++;
        pageIds.add(pageId);

        offsets[imageId] = pos;
        await writeAscii(
          '$imageId 0 obj\n'
          '<< /Type /XObject /Subtype /Image /Width $imgW /Height $imgH '
          '/ColorSpace /DeviceRGB /BitsPerComponent 8 /Length ${imagePayload.length} >>\n'
          'stream\n',
        );
        await writeBytes(imagePayload);
        await writeAscii('\nendstream\nendobj\n');

        final content =
            'q 540 0 0 338 36 390 cm /Im1 Do Q\n'
            'BT /F1 18 Tf 36 740 Td (Large Benchmark Page $p / $pagesCount) Tj ET\n';
        offsets[contentId] = pos;
        await writeAscii(
          '$contentId 0 obj\n<< /Length ${content.length} >>\nstream\n$content\nendstream\nendobj\n',
        );

        offsets[pageId] = pos;
        await writeAscii(
          '$pageId 0 obj\n'
          '<< /Type /Page /Parent $pagesId 0 R /MediaBox [0 0 612 792] '
          '/Resources << /Font << /F1 $fontId 0 R >> /XObject << /Im1 $imageId 0 R >> >> '
          '/Contents $contentId 0 R >>\nendobj\n',
        );
      }

      // Add a single padding object if targetBytes wasn't reached yet.
      if (pos < targetBytes) {
        final padId = nextId++;
        final padLen = targetBytes - pos;
        offsets[padId] = pos;
        await writeAscii(
          '$padId 0 obj\n<< /Length $padLen >>\nstream\n',
        );
        final chunk = Uint8List(math.min(padLen, 1024 * 1024))..fillRange(0, math.min(padLen, 1024 * 1024), 0x20);
        var remaining = padLen;
        while (remaining > 0) {
          final n = math.min(remaining, chunk.length);
          await writeBytes(n == chunk.length ? chunk : chunk.sublist(0, n));
          remaining -= n;
        }
        await writeAscii('\nendstream\nendobj\n');
      }

      offsets[pagesId] = pos;
      final kids = pageIds.map((id) => '$id 0 R').join(' ');
      await writeAscii(
        '$pagesId 0 obj\n<< /Type /Pages /Count $pagesCount /Kids [$kids] >>\nendobj\n',
      );

      offsets[catalogId] = pos;
      await writeAscii(
        '$catalogId 0 obj\n<< /Type /Catalog /Pages $pagesId 0 R >>\nendobj\n',
      );

      final xrefStart = pos;
      final totalObjects = nextId;
      await writeAscii('xref\n0 $totalObjects\n0000000000 65535 f \n');
      for (var id = 1; id < totalObjects; id++) {
        final off = offsets[id] ?? 0;
        await writeAscii('${off.toString().padLeft(10, '0')} 00000 n \n');
      }
      await writeAscii(
        'trailer\n<< /Size $totalObjects /Root $catalogId 0 R >>\n'
        'startxref\n$xrefStart\n%%EOF\n',
      );
    } finally {
      await raf.close();
    }
  }

  /// Writes an image-only scanned-style PDF using FlateDecode RGB XObjects.
  static Future<void> writeScannedImagePdf(
    File file, {
    required int pageCount,
  }) async {
    const imgW = 1200;
    const imgH = 1600;
    final raw = Uint8List(imgW * imgH * 3);
    for (var y = 0; y < imgH; y++) {
      final isLine = (y % 48) < 4;
      final base = y * imgW * 3;
      for (var x = 0; x < imgW; x++) {
        final v = (isLine && x > 100 && x < imgW - 100)
            ? 35
            : (242 - ((x ^ y) & 0x0F));
        raw[base + x * 3] = v;
        raw[base + x * 3 + 1] = v;
        raw[base + x * 3 + 2] = v;
      }
    }
    final compressed = zlib.encode(raw);

    final builder = _PdfBuilder();
    final catalogId = builder.reserveId();
    final pagesId = builder.reserveId();
    final sharedImgId = builder.reserveId();

    builder.setStreamObject(
      sharedImgId,
      '/Type /XObject /Subtype /Image /Width $imgW /Height $imgH '
      '/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode',
      compressed,
    );

    final pageIds = <int>[];
    for (var p = 1; p <= pageCount; p++) {
      final pageId = builder.reserveId();
      final contentId = builder.reserveId();
      pageIds.add(pageId);
      final stream = 'q 595 0 0 842 0 0 cm /Im1 Do Q\n';
      builder.setStreamObject(contentId, '', latin1.encode(stream));
      builder.setObject(
        pageId,
        '<< /Type /Page /Parent $pagesId 0 R /MediaBox [0 0 595 842] '
        '/Resources << /XObject << /Im1 $sharedImgId 0 R >> >> '
        '/Contents $contentId 0 R >>',
      );
    }

    builder.setObject(
      pagesId,
      '<< /Type /Pages /Count $pageCount '
      '/Kids [${pageIds.map((id) => '$id 0 R').join(' ')}] >>',
    );
    builder.setObject(
      catalogId,
      '<< /Type /Catalog /Pages $pagesId 0 R >>',
    );
    await builder.writeToFile(file, rootId: catalogId);
  }

  /// Writes a PDF with page 1 objects placed at the very front and a
  /// `/Linearized 1` dictionary.
  static Future<void> writeLinearizedLikePdf(
    File file, {
    required int pageCount,
  }) async {
    final builder = _PdfBuilder();
    final linId = builder.reserveId();
    final catalogId = builder.reserveId();
    final pagesId = builder.reserveId();
    final fontId = builder.reserveId();
    final firstPageId = builder.reserveId();
    final firstContentId = builder.reserveId();

    builder.setObject(
      linId,
      '<< /Linearized 1 /L 0 /O $firstPageId /E 4096 /N $pageCount /T 0 >>',
    );
    builder.setObject(
      fontId,
      '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    );
    builder.setStreamObject(
      firstContentId,
      '',
      latin1.encode(_buildSamplePageStream(1, pageCount)),
    );
    builder.setObject(
      firstPageId,
      '<< /Type /Page /Parent $pagesId 0 R /MediaBox [0 0 612 792] '
      '/Resources << /Font << /F1 $fontId 0 R >> >> '
      '/Contents $firstContentId 0 R >>',
    );

    final pageIds = <int>[firstPageId];
    for (var i = 2; i <= pageCount; i++) {
      final pageId = builder.reserveId();
      final contentId = builder.reserveId();
      pageIds.add(pageId);
      builder.setStreamObject(
        contentId,
        '',
        latin1.encode(_buildSamplePageStream(i, pageCount)),
      );
      builder.setObject(
        pageId,
        '<< /Type /Page /Parent $pagesId 0 R /MediaBox [0 0 612 792] '
        '/Resources << /Font << /F1 $fontId 0 R >> >> '
        '/Contents $contentId 0 R >>',
      );
    }

    builder.setObject(
      pagesId,
      '<< /Type /Pages /Count $pageCount '
      '/Kids [${pageIds.map((id) => '$id 0 R').join(' ')}] >>',
    );
    builder.setObject(
      catalogId,
      '<< /Type /Catalog /Pages $pagesId 0 R >>',
    );
    await builder.writeToFile(file, rootId: catalogId);
  }

  /// Writes a non-linearized PDF where page 1 and catalog sit after bulk pages.
  static Future<void> writeNonLinearizedPdf(
    File file, {
    required int pageCount,
  }) async {
    final builder = _PdfBuilder();
    final fontId = builder.reserveId();
    builder.setObject(
      fontId,
      '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    );

    final pageIds = List<int>.generate(pageCount, (_) => builder.reserveId());
    final pagesId = builder.reserveId();
    final catalogId = builder.reserveId();

    // Write pages backwards so page 1 sits near the end before the xref.
    for (var i = pageCount; i >= 1; i--) {
      final contentId = builder.reserveId();
      builder.setStreamObject(
        contentId,
        '',
        latin1.encode(_buildSamplePageStream(i, pageCount)),
      );
      builder.setObject(
        pageIds[i - 1],
        '<< /Type /Page /Parent $pagesId 0 R /MediaBox [0 0 612 792] '
        '/Resources << /Font << /F1 $fontId 0 R >> >> '
        '/Contents $contentId 0 R >>',
      );
    }

    builder.setObject(
      pagesId,
      '<< /Type /Pages /Count $pageCount '
      '/Kids [${pageIds.map((id) => '$id 0 R').join(' ')}] >>',
    );
    builder.setObject(
      catalogId,
      '<< /Type /Catalog /Pages $pagesId 0 R >>',
    );
    await builder.writeToFile(file, rootId: catalogId);
  }

  /// Writes a standard RC4-40 (/V 1 /R 2) encrypted PDF unlockable with [userPassword].
  static Future<void> writeEncryptedPdf(
    File file, {
    required String userPassword,
    String ownerPassword = 'owner_secret_password',
    required int pageCount,
  }) async {
    final fileId = Uint8List.fromList(
      List<int>.generate(16, (i) => (i * 17 + 42) & 0xFF),
    );
    final oValue = _computeOwnerKey(ownerPassword, userPassword);
    const permissions = -4; // 0xFFFFFFFC (print & copy allowed)
    final encKey = _computeFileEncryptionKey(
      userPassword: userPassword,
      oValue: oValue,
      permissions: permissions,
      fileId: fileId,
    );
    final uValue = _rc4(encKey, Uint8List.fromList(_pdfPadding));

    final builder = _PdfBuilder();
    final catalogId = builder.reserveId();
    final pagesId = builder.reserveId();
    final fontId = builder.reserveId();
    final encryptId = builder.reserveId();

    builder.setObject(
      fontId,
      '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    );

    final pageIds = <int>[];
    for (var i = 1; i <= pageCount; i++) {
      final pageId = builder.reserveId();
      final contentId = builder.reserveId();
      pageIds.add(pageId);

      final objKey = _objectRc4Key(encKey, contentId, 0);
      final encryptedStream = _rc4(
        objKey,
        Uint8List.fromList(latin1.encode(_buildSamplePageStream(i, pageCount))),
      );
      builder.setStreamObject(contentId, '', encryptedStream);
      builder.setObject(
        pageId,
        '<< /Type /Page /Parent $pagesId 0 R /MediaBox [0 0 612 792] '
        '/Resources << /Font << /F1 $fontId 0 R >> >> '
        '/Contents $contentId 0 R >>',
      );
    }

    builder.setObject(
      pagesId,
      '<< /Type /Pages /Count $pageCount '
      '/Kids [${pageIds.map((id) => '$id 0 R').join(' ')}] >>',
    );
    builder.setObject(
      catalogId,
      '<< /Type /Catalog /Pages $pagesId 0 R >>',
    );
    builder.setObject(
      encryptId,
      '<< /Filter /Standard /V 1 /R 2 /Length 40 '
      '/O <${_toHex(oValue)}> /U <${_toHex(uValue)}> /P $permissions >>',
    );

    await builder.writeToFile(
      file,
      rootId: catalogId,
      encryptId: encryptId,
      fileIdHex: _toHex(fileId),
    );
  }

  /// Writes a PDF whose xref offsets and startxref are intentionally corrupted
  /// to exercise PDFium's cross-reference recovery path.
  static Future<void> writeDamagedXrefPdf(
    File file, {
    required int pageCount,
  }) async {
    await writeTextPdf(file, pageCount: pageCount);
    final raw = await file.readAsBytes();
    final text = latin1.decode(raw);
    final xrefIdx = text.lastIndexOf('xref');
    if (xrefIdx > 0) {
      final damaged = text
          .replaceAll('00000 n ', '00099 n ')
          .replaceFirst(RegExp(r'startxref\s+\d+'), 'startxref\n12');
      await file.writeAsBytes(latin1.encode(damaged), flush: true);
    }
  }

  static String _buildSamplePageStream(int pageNumber, int totalPages) {
    return 'BT\n'
        '/F1 20 Tf\n'
        '72 720 Td\n'
        '(OfflinePDF Benchmark Page $pageNumber of $totalPages) Tj\n'
        '0 -32 Td\n'
        '/F1 12 Tf\n'
        '(Fast first-page rendering with bounded memory and offline PDFium.) Tj\n'
        '0 -20 Td\n'
        '(Line 2: Deterministic local verification text for selection and layout.) Tj\n'
        'ET\n'
        '0.2 0.4 0.8 rg 72 600 468 4 re f\n';
  }

  static Uint8List _padPassword(String password) {
    final bytes = latin1.encode(password);
    final out = Uint8List(32);
    final take = math.min(32, bytes.length);
    out.setRange(0, take, bytes);
    if (take < 32) {
      out.setRange(take, 32, _pdfPadding);
    }
    return out;
  }

  static Uint8List _computeOwnerKey(String ownerPassword, String userPassword) {
    final paddedOwner = _padPassword(
      ownerPassword.isEmpty ? userPassword : ownerPassword,
    );
    final digest = _md5(paddedOwner).sublist(0, 5);
    return _rc4(Uint8List.fromList(digest), _padPassword(userPassword));
  }

  static Uint8List _computeFileEncryptionKey({
    required String userPassword,
    required Uint8List oValue,
    required int permissions,
    required Uint8List fileId,
  }) {
    final buf = BytesBuilder()
      ..add(_padPassword(userPassword))
      ..add(oValue)
      ..addByte(permissions & 0xFF)
      ..addByte((permissions >> 8) & 0xFF)
      ..addByte((permissions >> 16) & 0xFF)
      ..addByte((permissions >> 24) & 0xFF)
      ..add(fileId);
    return Uint8List.fromList(_md5(buf.toBytes()).sublist(0, 5));
  }

  static Uint8List _objectRc4Key(Uint8List fileKey, int objNum, int genNum) {
    final buf = BytesBuilder()
      ..add(fileKey)
      ..addByte(objNum & 0xFF)
      ..addByte((objNum >> 8) & 0xFF)
      ..addByte((objNum >> 16) & 0xFF)
      ..addByte(genNum & 0xFF)
      ..addByte((genNum >> 8) & 0xFF);
    final digest = _md5(buf.toBytes());
    return Uint8List.fromList(digest.sublist(0, math.min(16, fileKey.length + 5)));
  }

  static Uint8List _rc4(Uint8List key, Uint8List data) {
    final s = List<int>.generate(256, (i) => i);
    var j = 0;
    for (var i = 0; i < 256; i++) {
      j = (j + s[i] + key[i % key.length]) & 0xFF;
      final tmp = s[i];
      s[i] = s[j];
      s[j] = tmp;
    }
    final out = Uint8List(data.length);
    var i = 0;
    j = 0;
    for (var k = 0; k < data.length; k++) {
      i = (i + 1) & 0xFF;
      j = (j + s[i]) & 0xFF;
      final tmp = s[i];
      s[i] = s[j];
      s[j] = tmp;
      out[k] = data[k] ^ s[(s[i] + s[j]) & 0xFF];
    }
    return out;
  }

  static String _toHex(Uint8List bytes) => bytes
      .map((b) => b.toRadixString(16).padLeft(2, '0'))
      .join();

  /// Minimal pure-Dart RFC 1321 MD5 implementation (zero external deps).
  static Uint8List _md5(Uint8List input) {
    const s = <int>[
      7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
      5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
      4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
      6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const k = <int>[
      0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee,
      0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
      0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be,
      0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
      0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa,
      0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
      0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
      0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
      0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c,
      0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
      0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05,
      0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
      0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039,
      0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
      0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1,
      0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    final bitLen = input.length * 8;
    final padLen = ((56 - (input.length + 1) % 64) + 64) % 64;
    final msg = Uint8List(input.length + 1 + padLen + 8);
    msg.setRange(0, input.length, input);
    msg[input.length] = 0x80;
    final bd = ByteData.view(msg.buffer);
    bd.setUint64(msg.length - 8, bitLen, Endian.little);

    var a0 = 0x67452301;
    var b0 = 0xefcdab89;
    var c0 = 0x98badcfe;
    var d0 = 0x10325476;

    for (var offset = 0; offset < msg.length; offset += 64) {
      final m = List<int>.generate(
        16,
        (i) => bd.getUint32(offset + i * 4, Endian.little),
      );
      var a = a0;
      var b = b0;
      var c = c0;
      var d = d0;

      for (var i = 0; i < 64; i++) {
        int f;
        int g;
        if (i < 16) {
          f = (b & c) | ((~b) & d);
          g = i;
        } else if (i < 32) {
          f = (d & b) | ((~d) & c);
          g = (5 * i + 1) % 16;
        } else if (i < 48) {
          f = b ^ c ^ d;
          g = (3 * i + 5) % 16;
        } else {
          f = c ^ (b | (~d));
          g = (7 * i) % 16;
        }
        f = (f + a + k[i] + m[g]) & 0xFFFFFFFF;
        a = d;
        d = c;
        c = b;
        final rot = s[i];
        final rotated = ((f << rot) | (f >>> (32 - rot))) & 0xFFFFFFFF;
        b = (b + rotated) & 0xFFFFFFFF;
      }
      a0 = (a0 + a) & 0xFFFFFFFF;
      b0 = (b0 + b) & 0xFFFFFFFF;
      c0 = (c0 + c) & 0xFFFFFFFF;
      d0 = (d0 + d) & 0xFFFFFFFF;
    }

    final out = Uint8List(16);
    final outBd = ByteData.view(out.buffer);
    outBd.setUint32(0, a0, Endian.little);
    outBd.setUint32(4, b0, Endian.little);
    outBd.setUint32(8, c0, Endian.little);
    outBd.setUint32(12, d0, Endian.little);
    return out;
  }
}

class _PdfBuilder {
  int _nextId = 1;
  final Map<int, List<int>> _objects = <int, List<int>>{};

  int reserveId() => _nextId++;

  void setObject(int id, String body) {
    _objects[id] = latin1.encode('$id 0 obj\n$body\nendobj\n');
  }

  void setStreamObject(int id, String dictEntries, List<int> data) {
    final bb = BytesBuilder();
    final extra = dictEntries.isEmpty ? '' : '$dictEntries ';
    bb.add(
      latin1.encode(
        '$id 0 obj\n<< $extra/Length ${data.length} >>\nstream\n',
      ),
    );
    bb.add(data);
    bb.add(latin1.encode('\nendstream\nendobj\n'));
    _objects[id] = bb.toBytes();
  }

  Future<void> writeToFile(
    File file, {
    required int rootId,
    int? encryptId,
    String? fileIdHex,
  }) async {
    final out = BytesBuilder();
    out.add(latin1.encode('%PDF-1.4\n'));
    out.add(<int>[0x25, 0xE2, 0xE3, 0xCF, 0xD3, 0x0A]);

    final offsets = <int, int>{};
    final ids = _objects.keys.toList()..sort();
    for (final id in ids) {
      offsets[id] = out.length;
      out.add(_objects[id]!);
    }

    final xrefOffset = out.length;
    out.add(latin1.encode('xref\n0 $_nextId\n0000000000 65535 f \n'));
    for (var id = 1; id < _nextId; id++) {
      final off = offsets[id] ?? 0;
      out.add(latin1.encode('${off.toString().padLeft(10, '0')} 00000 n \n'));
    }

    final enc = encryptId != null ? ' /Encrypt $encryptId 0 R' : '';
    final fid = fileIdHex != null ? ' /ID [<$fileIdHex> <$fileIdHex>]' : '';
    out.add(
      latin1.encode(
        'trailer\n<< /Size $_nextId /Root $rootId 0 R$enc$fid >>\n'
        'startxref\n$xrefOffset\n%%EOF\n',
      ),
    );

    await file.writeAsBytes(out.toBytes(), flush: true);
  }
}
