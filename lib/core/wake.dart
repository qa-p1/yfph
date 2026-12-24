import 'dart:io';

import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/log.dart';

/// Wakes a sleeping computer over the home network ("Wake-on-LAN").
///
/// The phone remembers the network cards of each computer while it is connected, because a sleeping
/// computer cannot be asked.
class Wake {
  Wake.of(this._core);

  final CoreApi _core;

  static String _key(String id) => 'wake.$id';

  /// Learns the network cards of the computer that is connected now.
  void learn(String id, Object? macs, List<String> addresses) {
    final m = [
      for (final e in macs is List ? macs : const <Object?>[])
        if (e is String && bytesOf(e) != null) e,
    ];
    if (m.isEmpty) return;
    final now = {'macs': m, 'at': addresses};
    if ('${_core.now.settings[_key(id)]}' == '$now') return;
    _core.run(SaveSettings({_key(id): now})).ignore();
  }

  static List<int>? bytesOf(String mac) {
    final b = [for (final h in mac.split(RegExp('[:-]'))) int.tryParse(h, radix: 16) ?? -1];
    return b.length == 6 && b.every((x) => x >= 0 && x < 256) ? b : null;
  }

  /// Six times 0xFF, then the address sixteen times.
  static List<int> packet(List<int> mac) => [
    ...List.filled(6, 0xff),
    for (var i = 0; i < 16; i++) ...mac,
  ];

  /// Sends the wake call to the active computer. False when it is not known how, or when this phone
  /// may not send it.
  Future<bool> now() async {
    final pc = _core.now.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final known = pc == null ? null : _core.now.settings[_key(pc.id)];
    if (known is! Map) return false;
    final macs = [
      for (final m in known['macs'] as List<Object?>? ?? const <Object?>[]) ?bytesOf('$m'),
    ];
    final to = <String>{'255.255.255.255'};
    try {
      for (final i in await NetworkInterface.list(type: InternetAddressType.IPv4)) {
        for (final a in i.addresses) {
          to.add('${a.address.substring(0, a.address.lastIndexOf('.'))}.255');
        }
      }
    } on SocketException {
      // The general address is still tried.
    }
    // An iPhone may only send to one address at a time: the last one that the computer had.
    to.addAll([
      for (final a in known['at'] as List<Object?>? ?? const <Object?>[])
        if ('$a'.contains('.')) '$a',
    ]);
    var sent = false;
    final RawDatagramSocket s;
    try {
      s = await RawDatagramSocket.bind(InternetAddress.anyIPv4, 0);
    } on SocketException {
      return false;
    }
    try {
      s.broadcastEnabled = true;
      for (var again = 0; again < 3; again++) {
        for (final mac in macs) {
          for (final a in to) {
            try {
              sent |= s.send(packet(mac), InternetAddress(a), 9) > 0;
            } on SocketException {
              continue;
            }
          }
        }
        await Future<void>.delayed(const Duration(milliseconds: 120));
      }
    } finally {
      s.close();
    }
    YfLog.info('wake', 'sent: $sent');
    return sent;
  }
}
