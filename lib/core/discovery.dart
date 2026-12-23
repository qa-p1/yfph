import 'dart:async';

import 'package:bonsoir/bonsoir.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';

/// mDNS service type advertised by yfph computers (`_yfph._tcp`).
const yfphServiceType = '_yfph._tcp';

/// Parses mDNS TXT attributes (`id`, `name`, `kind`, `v`, optional `s`) into a [FoundDevice].
FoundDevice? parseDiscoveredService({
  required String serviceName,
  required String? host,
  required int port,
  required Map<String, String> attributes,
  List<String> extraAddresses = const [],
}) {
  if (port <= 0) return null;
  final v = attributes['v'];
  if (v != null && v != '1') return null;

  final id = attributes['id']?.trim();
  if (id == null || id.isEmpty) return null;

  final name = (attributes['name']?.trim().isNotEmpty ?? false)
      ? attributes['name']!.trim()
      : serviceName;
  final kind = DeviceKind.fromWire(attributes['kind']);
  final addrs = <String>{
    if (host != null && host.trim().isNotEmpty) host.trim(),
    for (final a in extraAddresses)
      if (a.trim().isNotEmpty) a.trim(),
  }.toList(growable: false);
  if (addrs.isEmpty) return null;

  return FoundDevice(
    id: id,
    name: name,
    kind: kind,
    addresses: addrs,
    port: port,
    session: attributes['s']?.trim().isNotEmpty == true ? attributes['s']!.trim() : null,
  );
}

/// Browses the local network for yfph computers via `_yfph._tcp` (L3).
/// Uses `bonsoir` so iOS uses Apple's native Bonjour without needing a paid entitlement.
Stream<List<FoundDevice>> browse({Duration? stopAfter}) {
  final controller = StreamController<List<FoundDevice>>.broadcast();
  final found = <String, FoundDevice>{};
  BonsoirDiscovery? discovery;
  StreamSubscription<BonsoirDiscoveryEvent>? sub;
  Timer? stopTimer;

  void emit() {
    if (!controller.isClosed) {
      final sorted = found.values.toList()..sort((a, b) => a.name.compareTo(b.name));
      controller.add(List.unmodifiable(sorted));
    }
  }

  Future<void> startDiscovery() async {
    try {
      discovery = BonsoirDiscovery(type: yfphServiceType);
      await discovery!.initialize();
      sub = discovery!.eventStream?.listen(
        (event) {
          final svc = event.service;
          if (svc == null) return;
          switch (event) {
            case BonsoirDiscoveryServiceFoundEvent():
              unawaited(svc.resolve(discovery!.serviceResolver));
            case BonsoirDiscoveryServiceResolvedEvent():
              final parsed = parseDiscoveredService(
                serviceName: svc.name,
                host: svc.hostname,
                port: svc.port,
                attributes: svc.attributes,
                extraAddresses: svc.hostAddresses,
              );
              if (parsed != null) {
                found[parsed.id] = parsed;
                emit();
              }
            case BonsoirDiscoveryServiceUpdatedEvent():
              final parsed = parseDiscoveredService(
                serviceName: svc.name,
                host: svc.hostname,
                port: svc.port,
                attributes: svc.attributes,
                extraAddresses: svc.hostAddresses,
              );
              if (parsed != null) {
                found[parsed.id] = parsed;
                emit();
              }
            case BonsoirDiscoveryServiceLostEvent():
              final id = svc.attributes['id'];
              if (id != null) {
                found.remove(id);
              } else {
                found.removeWhere((_, d) => d.name == svc.name);
              }
              emit();
            default:
              break;
          }
        },
        onError: (Object err) {
          YfLog.warn('discovery', 'mDNS stream error: $err');
        },
      );
      await discovery!.start();
      emit();
    } catch (err) {
      YfLog.warn('discovery', 'mDNS discovery unavailable: $err');
      emit();
    }
  }

  controller.onListen = () {
    unawaited(startDiscovery());
    if (stopAfter != null) {
      stopTimer = Timer(stopAfter, () => unawaited(controller.close()));
    }
  };

  controller.onCancel = () async {
    stopTimer?.cancel();
    await sub?.cancel();
    try {
      await discovery?.stop();
    } catch (_) {}
  };

  return controller.stream;
}
