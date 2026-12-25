import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:window_manager/window_manager.dart';

/// For tool/smoke.py, which names a file in YFPH_SMOKE_ASK and writes a word into it. Every window answers with what it
/// draws and how many colours that has, because a Mac shows its screen to no other program. At "shake" the window changes its size
/// again and again first, which once ended programs on Macs.
void answerSmoke(String window) {
  final ask = Platform.environment['YFPH_SMOKE_ASK'];
  if (ask == null) return;
  var last = '', busy = false;
  Timer.periodic(const Duration(milliseconds: 300), (_) async {
    if (busy) return;
    busy = true;
    final f = File(ask), word = f.existsSync() ? f.readAsStringSync().trim() : '';
    if (word.isNotEmpty && word != last) {
      last = word;
      String said;
      try {
        if (word.startsWith('shake') && window == 'main') await _shake();
        said = '${await _draw('$ask.$word.$window.png').timeout(const Duration(seconds: 10))}';
      } on Object catch (e) {
        said = '$e';
      }
      File('$ask.$word.$window.new')
        ..writeAsStringSync(said)
        ..renameSync('$ask.$word.$window.txt');
    }
    busy = false;
  });
}

Future<void> _shake() async {
  final w = WindowManager.instance.getCurrent() ?? WindowManager.instance.getAll().firstOrNull;
  if (w == null) throw StateError('no window');
  final b = w.bounds;
  for (var i = 0; i < 40; i++) {
    w.setSize(
      ui.Size(b.width + (i.isEven ? 60 : 0), b.height + (i.isEven ? 30 : 0)).toNative(),
      false,
    );
    await Future<void>.delayed(Duration(milliseconds: i % 8 == 7 ? 400 : 60));
  }
  await Future<void>.delayed(const Duration(milliseconds: 500));
}

/// Gives how many colours it has. One means that nothing was drawn.
Future<int> _draw(String to) async {
  final view = WidgetsBinding.instance.renderViews.first;
  // ignore: invalid_use_of_protected_member
  final layer = view.layer! as OffsetLayer;
  final image = await layer.toImage(Offset.zero & view.size * view.flutterView.devicePixelRatio);
  final raw = (await image.toByteData())!.buffer.asUint32List();
  final png = (await image.toByteData(format: ui.ImageByteFormat.png))!;
  image.dispose();
  File(to).writeAsBytesSync(png.buffer.asUint8List());
  return {for (var i = 0; i < raw.length; i += 7) raw[i]}.length;
}
