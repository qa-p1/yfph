import 'dart:io';

/// Enforces the architectural import boundaries from docs/architecture.md and
/// forbids `print(...)` outside `lib/core/log.dart`.
void main(List<String> args) {
  final root = Directory(args.isEmpty ? Directory.current.path : args.first);
  final libDir = Directory('${root.path}/lib');
  if (!libDir.existsSync()) {
    exitCode = 0;
    return;
  }

  final violations = <String>[];
  final files =
      libDir
          .listSync(recursive: true)
          .whereType<File>()
          .where((f) => f.path.endsWith('.dart'))
          .toList()
        ..sort((a, b) => a.path.compareTo(b.path));

  for (final file in files) {
    final rel = _normalize(file.path.substring(root.path.length + 1));
    if (rel.contains('frb_generated')) continue;

    final layer = _layerOf(rel);
    final lines = file.readAsLinesSync();
    for (var i = 0; i < lines.length; i++) {
      final lineNo = i + 1;
      final line = lines[i];
      final trimmed = line.trim();

      if (trimmed.startsWith('import ') || trimmed.startsWith('export ')) {
        final target = _extractUri(trimmed);
        if (target != null) {
          final resolved = _resolveLibPath(rel, target);
          if (resolved != null) {
            final err = _checkImport(layer, resolved);
            if (err != null) {
              violations.add('$rel:$lineNo: $err ($target)');
            }
          }
        }
      }

      if (rel != 'lib/core/log.dart') {
        final code = _stripCommentsAndStrings(line);
        if (RegExp(r'(^|[^.\w$])print\s*\(').hasMatch(code)) {
          violations.add('$rel:$lineNo: avoid print(); use lib/core/log.dart instead');
        }
      }
    }
  }

  if (violations.isNotEmpty) {
    for (final v in violations) {
      stderr.writeln(v);
    }
    exitCode = 1;
  }
}

String _normalize(String path) => path.replaceAll(r'\', '/');

String _layerOf(String rel) {
  final parts = rel.split('/');
  if (parts.length >= 3 && parts[0] == 'lib') {
    return parts[1];
  }
  return 'root';
}

String? _extractUri(String line) {
  final match = RegExp(r'''['"]([^'"]+)['"]''').firstMatch(line);
  return match?.group(1);
}

String? _resolveLibPath(String fromRel, String uri) {
  if (uri.startsWith('dart:')) return null;
  if (uri.startsWith('package:yfph/')) {
    return 'lib/${uri.substring('package:yfph/'.length)}';
  }
  if (uri.startsWith('package:')) return null;
  final fromDir = _normalize(File(fromRel).parent.path);
  final combined = Uri.parse('file:///$fromDir/').resolve(uri).path;
  final clean = combined.startsWith('/') ? combined.substring(1) : combined;
  return clean.startsWith('lib/') ? clean : null;
}

String? _checkImport(String fromLayer, String targetLibPath) {
  final toLayer = _layerOf(targetLibPath);
  if (fromLayer == toLayer) return null;

  switch (fromLayer) {
    case 'phone':
      if (toLayer == 'desk') {
        return 'phone may not import desk';
      }
      return null;
    case 'desk':
      if (toLayer == 'phone') {
        return 'desk may not import phone';
      }
      return null;
    case 'ui':
      if (targetLibPath != 'lib/core/models.dart') {
        return 'ui may only import lib/core/models.dart from app code';
      }
      return null;
    case 'core':
      if (toLayer == 'phone' || toLayer == 'desk' || toLayer == 'ui' || toLayer == 'app') {
        return 'core may not import $toLayer';
      }
      return null;
    case 'media':
      if (toLayer == 'phone' || toLayer == 'desk' || toLayer == 'app') {
        return 'media may not import $toLayer';
      }
      return null;
    default:
      return null;
  }
}

String _stripCommentsAndStrings(String line) {
  final out = StringBuffer();
  var i = 0;
  String? quote;
  while (i < line.length) {
    final c = line[i];
    if (quote != null) {
      if (c == r'\' && i + 1 < line.length) {
        i += 2;
        continue;
      }
      if (c == quote) quote = null;
      i++;
      continue;
    }
    if (c == '/' && i + 1 < line.length && line[i + 1] == '/') {
      break;
    }
    if (c == "'" || c == '"') {
      quote = c;
      i++;
      continue;
    }
    out.write(c);
    i++;
  }
  return out.toString();
}
