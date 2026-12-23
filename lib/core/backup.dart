import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

/// Standard ZIP archive reader/writer for `.yfph` backup files (S10).
///
/// Strictly excludes private key and trust files (`identity.key`, `trust.json`, `engine.json`)
/// so backups can safely move presets, decks, layouts, and custom pictures between devices.
class YfphBackup {
  static const _forbiddenNames = {'identity.key', 'trust.json', 'engine.json', 'log.txt'};

  /// Returns true if [relativePath] is safe to include in a `.yfph` backup.
  static bool isAllowedPath(String relativePath) {
    final norm = relativePath.replaceAll('\\', '/');
    if (norm.startsWith('/') || norm.contains('..')) return false;
    final base = norm.split('/').last.toLowerCase();
    if (_forbiddenNames.contains(base) || base.endsWith('.key')) return false;
    return norm.endsWith('.json') || norm.startsWith('pictures/');
  }

  /// Creates a valid standard ZIP (`.yfph`) from [entries] (`relativePath -> bytes`),
  /// automatically filtering out any keys or trusted-device files.
  static Uint8List encodeZip(Map<String, Uint8List> entries) {
    final out = BytesBuilder(copy: false);
    final central = BytesBuilder(copy: false);
    var fileCount = 0;

    final sortedKeys = entries.keys.where(isAllowedPath).toList()..sort();
    for (final name in sortedKeys) {
      final raw = entries[name]!;
      final nameBytes = utf8.encode(name);
      final crc = _crc32(raw);
      final compressed = Uint8List.fromList(ZLibEncoder(raw: true).convert(raw));
      final useDeflate = compressed.length < raw.length;
      final method = useDeflate ? 8 : 0;
      final payload = useDeflate ? compressed : raw;
      final localOffset = out.length;

      // Local file header (30 bytes + filename)
      final lfh = ByteData(30)
        ..setUint32(0, 0x04034B50, Endian.little)
        ..setUint16(4, 20, Endian.little) // version needed 2.0
        ..setUint16(6, 0x0800, Endian.little) // UTF-8 filename flag
        ..setUint16(8, method, Endian.little)
        ..setUint16(10, 0, Endian.little)
        ..setUint16(12, 0, Endian.little)
        ..setUint32(14, crc, Endian.little)
        ..setUint32(18, payload.length, Endian.little)
        ..setUint32(22, raw.length, Endian.little)
        ..setUint16(26, nameBytes.length, Endian.little)
        ..setUint16(28, 0, Endian.little);
      out.add(lfh.buffer.asUint8List());
      out.add(nameBytes);
      out.add(payload);

      // Central directory header (46 bytes + filename)
      final cdh = ByteData(46)
        ..setUint32(0, 0x02014B50, Endian.little)
        ..setUint16(4, 20, Endian.little)
        ..setUint16(6, 20, Endian.little)
        ..setUint16(8, 0x0800, Endian.little)
        ..setUint16(10, method, Endian.little)
        ..setUint16(12, 0, Endian.little)
        ..setUint16(14, 0, Endian.little)
        ..setUint32(16, crc, Endian.little)
        ..setUint32(20, payload.length, Endian.little)
        ..setUint32(24, raw.length, Endian.little)
        ..setUint16(28, nameBytes.length, Endian.little)
        ..setUint16(30, 0, Endian.little)
        ..setUint16(32, 0, Endian.little)
        ..setUint16(34, 0, Endian.little)
        ..setUint16(36, 0, Endian.little)
        ..setUint32(38, 0, Endian.little)
        ..setUint32(42, localOffset, Endian.little);
      central.add(cdh.buffer.asUint8List());
      central.add(nameBytes);
      fileCount++;
    }

    final centralBytes = central.toBytes();
    final centralOffset = out.length;
    out.add(centralBytes);

    // End of central directory record (22 bytes)
    final eocd = ByteData(22)
      ..setUint32(0, 0x06054B50, Endian.little)
      ..setUint16(4, 0, Endian.little)
      ..setUint16(6, 0, Endian.little)
      ..setUint16(8, fileCount, Endian.little)
      ..setUint16(10, fileCount, Endian.little)
      ..setUint32(12, centralBytes.length, Endian.little)
      ..setUint32(16, centralOffset, Endian.little)
      ..setUint16(20, 0, Endian.little);
    out.add(eocd.buffer.asUint8List());
    return out.toBytes();
  }

  /// Decodes a standard ZIP (`.yfph`) archive, ignoring any disallowed paths or secrets.
  static Map<String, Uint8List> decodeZip(Uint8List bytes) {
    final result = <String, Uint8List>{};
    final view = ByteData.sublistView(bytes);
    var offset = 0;
    while (offset + 30 <= bytes.length) {
      final sig = view.getUint32(offset, Endian.little);
      if (sig != 0x04034B50) break;
      final method = view.getUint16(offset + 8, Endian.little);
      final expectedCrc = view.getUint32(offset + 14, Endian.little);
      final compSize = view.getUint32(offset + 18, Endian.little);
      final nameLen = view.getUint16(offset + 26, Endian.little);
      final extraLen = view.getUint16(offset + 28, Endian.little);
      final dataStart = offset + 30 + nameLen + extraLen;
      final dataEnd = dataStart + compSize;
      if (dataEnd > bytes.length) break;

      final name = utf8.decode(bytes.sublist(offset + 30, offset + 30 + nameLen));
      final compData = bytes.sublist(dataStart, dataEnd);
      offset = dataEnd;

      if (!isAllowedPath(name)) continue;
      final Uint8List raw;
      if (method == 0) {
        raw = compData;
      } else if (method == 8) {
        raw = Uint8List.fromList(ZLibDecoder(raw: true).convert(compData));
      } else {
        continue;
      }
      if (_crc32(raw) != expectedCrc) continue;
      result[name] = raw;
    }
    return result;
  }

  static final List<int> _crcTable = List<int>.generate(256, (i) {
    var c = i;
    for (var j = 0; j < 8; j++) {
      c = (c & 1) != 0 ? (0xEDB88320 ^ (c >>> 1)) : (c >>> 1);
    }
    return c;
  });

  static int _crc32(Uint8List data) {
    var crc = 0xFFFFFFFF;
    for (final b in data) {
      crc = _crcTable[(crc ^ b) & 0xFF] ^ (crc >>> 8);
    }
    return (crc ^ 0xFFFFFFFF) & 0xFFFFFFFF;
  }
}
