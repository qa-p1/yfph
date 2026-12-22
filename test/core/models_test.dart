import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/failure.dart';
import 'package:yfph/core/models.dart';

void main() {
  final fixturesDir = Directory('test/fixtures');

  test('every message fixture decodes and re-encodes to identical JSON', () {
    final files =
        fixturesDir
            .listSync()
            .whereType<File>()
            .where((f) => f.uri.pathSegments.last.startsWith('msg_') && f.path.endsWith('.json'))
            .toList()
          ..sort((a, b) => a.path.compareTo(b.path));
    expect(files.length, greaterThanOrEqualTo(32));

    for (final file in files) {
      final raw = jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
      final msg = WireMessage.fromJson(raw);
      expect(msg, isNot(isA<UnknownMessage>()), reason: 'Failed tag for ${file.path}');
      expect(msg.toJson(), equals(raw), reason: 'Roundtrip mismatch for ${file.path}');
    }
  });

  test('unknown message tag decodes to UnknownMessage and unknown fields are ignored', () {
    final unknown = WireMessage.fromJson(const {'t': 'future.feature', 'extra': 123});
    expect(unknown, isA<UnknownMessage>());
    expect((unknown as UnknownMessage).rawTag, 'future.feature');

    final ping = WireMessage.fromJson(const {'t': 'ping', 'n': 7, 'extra_future': true});
    expect(ping, const PingMessage(n: 7));
  });

  test('CoreState and nested models support copyWith, equality, and JSON roundtrip', () {
    final state = CoreState(
      me: const Device(
        id: 'phone-1',
        name: 'My phone',
        kind: DeviceKind.android,
        link: LinkStatus.connected,
        active: true,
        battery: 92,
        charging: true,
        can: {RoleId.camera, RoleId.mic},
      ),
      devices: [
        Device(
          id: 'pc-1',
          name: 'Desk PC',
          kind: DeviceKind.windows,
          link: LinkStatus.connected,
          active: true,
          pingMs: 18,
          via: 'USB',
          lastSeen: DateTime.utc(2026, 12, 22, 12, 0, 0),
        ),
      ],
      offer: PairOffer(
        link: 'https://qa-p1.github.io/yfph/#p=abc',
        code: '482917',
        expires: DateTime.utc(2026, 12, 22, 12, 5, 0),
      ),
      roles: {
        'phone-1': {
          RoleId.camera: const RoleStatus(run: RoleRun.on, settings: {'res': 1080}, usedBy: 'Zoom'),
        },
      },
      computer: const ComputerInfo(
        frontApp: 'us.zoom.xos',
        frontAppName: 'Zoom',
        volume: 0.64,
        muted: false,
      ),
      setup: const [
        SetupItem(
          id: 'camera',
          state: SetupState.ok,
          title: 'Virtual camera',
          why: 'Lets call apps see yfph Camera.',
        ),
      ],
      problem: AppFailure.of(FailureCode.tooHot),
    );

    final roundtrip = CoreState.fromJson(state.toJson());
    expect(roundtrip, equals(state));
    expect(state.anyRoleLive, isTrue);
    expect(state.copyWith(clearProblem: true).problem, isNull);
  });
}
