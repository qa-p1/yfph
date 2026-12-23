import 'dart:io';

import 'package:yfph/core/models.dart';

/// Finds out whether this phone shares its connection with a computer over a USB cable, and which of
/// the computers in sight hangs on it.
///
/// Android names such a connection `rndis0`, `usb0` or `ncm0`. An iPhone's shared connection always
/// uses the addresses 172.20.10.x.
class Cable {
  const Cable({this.interfaces = _list});

  final Future<List<(String, List<String>)>> Function() interfaces;

  static Future<List<(String, List<String>)>> _list() async => [
    for (final i in await NetworkInterface.list(type: InternetAddressType.IPv4))
      (i.name, [for (final a in i.addresses) a.address]),
  ];

  static final _usb = RegExp(r'^(rndis|usb|ncm|ecm|eem)\d*$');

  /// Null when there is no cable. Otherwise the computers on the other end, which may still be none.
  Future<List<FoundDevice>?> look(List<FoundDevice> found) async {
    final nets = <String>{};
    try {
      for (final (name, addresses) in await interfaces()) {
        for (final a in addresses) {
          if (_usb.hasMatch(name) || a.startsWith('172.20.10.')) nets.add(_net(a));
        }
      }
    } on Exception {
      return null;
    }
    if (nets.isEmpty) return null;
    return [
      for (final f in found)
        if (f.addresses.any((a) => nets.contains(_net(a)))) f,
    ];
  }

  static String _net(String a) => a.contains('.') ? a.substring(0, a.lastIndexOf('.')) : a;
}
