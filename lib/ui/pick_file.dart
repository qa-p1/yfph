import 'dart:async';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

/// A file the person chose, whole. Null when they chose none.
Future<({String name, Uint8List bytes})?> pickFile({
  List<String>? kinds,
  bool photo = false,
}) async {
  final f = await FilePicker.pickFile(
    type: photo
        ? FileType.image
        : kinds == null
        ? FileType.any
        : FileType.custom,
    allowedExtensions: kinds,
  );
  if (f == null) return null;
  return (name: f.name, bytes: await f.readAsBytes());
}

/// A photo or film, read piece by piece because it can be large.
typedef BigFile = ({String name, int size, Stream<List<int>> Function() read});

/// Photos and films that the person chose, in their order.
Future<List<BigFile>> pickPictures() async {
  final all = await FilePicker.pickFiles(type: FileType.media);
  return [
    for (final f in all) (name: f.name, size: await f.length() ?? 0, read: f.readAsByteStream),
  ];
}

/// Hands a file over: phones share it to any app, computers ask where to save it. False when the
/// person changed their mind.
Future<bool> saveBytes(BuildContext context, String name, Uint8List bytes, {String? mime}) async {
  if (defaultTargetPlatform case TargetPlatform.android || TargetPlatform.iOS) {
    // An iPad shows the sheet at the place that was tapped.
    final box = context.findRenderObject() as RenderBox?;
    final got = await SharePlus.instance.share(
      ShareParams(
        files: [XFile.fromData(bytes, mimeType: mime ?? 'application/octet-stream', name: name)],
        fileNameOverrides: [name],
        sharePositionOrigin: box == null ? null : box.localToGlobal(Offset.zero) & box.size,
      ),
    );
    return got.status != ShareResultStatus.dismissed;
  }
  return await FilePicker.saveFile(fileName: name, bytes: bytes) != null;
}
