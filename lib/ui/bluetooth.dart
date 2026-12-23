import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/bluetooth_keyboard.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/kept.dart';

@immutable
class BluetoothNow {
  const BluetoothNow({this.state = HidState.off, this.links = const []});

  final HidState state;
  final List<HidLink> links;

  HidLink? get inUse => links.where((l) => l.connected).firstOrNull;
}

/// The phone as a Bluetooth keyboard, as it is right now.
class BluetoothNotifier extends Notifier<BluetoothNow> {
  BluetoothNotifier([BluetoothKeyboard? keyboard])
    : keyboard = keyboard ?? BluetoothKeyboard.instance;

  final BluetoothKeyboard keyboard;

  BluetoothNow get _now => BluetoothNow(state: keyboard.state, links: keyboard.links);

  @override
  BluetoothNow build() {
    void changed() => state = _now;
    keyboard.addListener(changed);
    ref.onDispose(() => keyboard.removeListener(changed));
    return _now;
  }
}

final bluetoothProvider = NotifierProvider<BluetoothNotifier, BluetoothNow>(BluetoothNotifier.new);

extension TypesOn on WidgetRef {
  /// The name of what this phone types on: a Bluetooth device, or else the computer.
  String? get typesOn =>
      watch(bluetoothProvider).inUse?.name ??
      live.devices
          .where((d) => d.kind.isComputer && d.active && d.link == LinkStatus.connected)
          .firstOrNull
          ?.name;
}
