import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:yfph/core/log.dart';

/// Small things only the phone's own system knows. The other side of the channel is
/// `PhoneChannel.kt` on Android and `PhoneChannel.swift` on iPhone.
class PhoneSystem {
  PhoneSystem({MethodChannel? methods, EventChannel? events})
    : _methods = methods ?? const MethodChannel('yfph/phone'),
      _events = events ?? const EventChannel('yfph/phone/events');

  static final PhoneSystem instance = PhoneSystem();

  final MethodChannel _methods;
  final EventChannel _events;
  StreamSubscription<Object?>? _sub;
  final _news = StreamController<(String, Object?)>.broadcast();

  /// Wired, USB or Bluetooth headphones are in use.
  final ValueNotifier<bool> headphones = ValueNotifier(false);

  /// The system says that the phone is getting hot.
  final ValueNotifier<bool> hot = ValueNotifier(false);

  /// A phone call, or another app that took the microphone.
  final ValueNotifier<bool> inCall = ValueNotifier(false);

  /// Everything else that happens: volume keys, notifications, calls.
  Stream<Object?> on(String kind) => _news.stream.where((e) => e.$1 == kind).map((e) => e.$2);

  void listen() {
    _sub ??= _events.receiveBroadcastStream().listen((e) {
      if (e is! Map) return;
      final kind = e['k'];
      final v = e['v'];
      switch (kind) {
        case 'headphones':
          headphones.value = v == true;
        case 'hot':
          hot.value = v == true;
        case 'call':
          inCall.value = v == true;
        case final String k:
          _news.add((k, v));
      }
    }, onError: (Object _) {});
  }

  /// Asks the phone for something. Null when this phone cannot do it.
  Future<T?> call<T>(String method, [Object? args]) async {
    try {
      return await _methods.invokeMethod<T>(method, args);
    } on MissingPluginException {
      return null;
    } on PlatformException catch (e) {
      YfLog.warn('phone', '$method: ${e.code}');
      return null;
    }
  }
}
