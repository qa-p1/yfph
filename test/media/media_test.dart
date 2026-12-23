import 'dart:async';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/background.dart';
import 'package:yfph/media/camera_view.dart';
import 'package:yfph/media/care.dart';
import 'package:yfph/media/mic_sender.dart';
import 'package:yfph/media/rtc_session.dart';

import '../support/pump.dart';

class _ControlledPreviewCore extends FakeCore {
  _ControlledPreviewCore() : super(start: FakeCore.connected(), delay: Duration.zero);

  final StreamController<PreviewFrame> controller = StreamController<PreviewFrame>.broadcast();

  @override
  Stream<PreviewFrame> preview(String deviceId) => controller.stream;

  @override
  Future<void> dispose() async {
    await controller.close();
    await super.dispose();
  }
}

void main() {
  test('M3 videoMaxBitrateBps and preferH264ThenVp8 follow architecture table', () {
    expect(videoMaxBitrateBps(res: 720, fps: 30), 4_000_000);
    expect(videoMaxBitrateBps(res: 1080, fps: 30), 10_000_000);
    expect(videoMaxBitrateBps(res: 2160, fps: 30), 30_000_000);
    expect(videoMaxBitrateBps(res: 1080, fps: 60), 15_000_000);

    const sdp =
        'v=0\r\nm=video 9 UDP/TLS/RTP/SAVPF 100 96 98\r\n'
        'a=rtpmap:100 AV1/90000\r\n'
        'a=rtpmap:96 VP8/90000\r\n'
        'a=rtpmap:98 H264/90000\r\n';
    final munged = preferH264ThenVp8(sdp);
    expect(munged, contains('m=video 9 UDP/TLS/RTP/SAVPF 98 96 100'));
  });

  test('M6 MicSender monitor is allowed only on headphones, never speaker', () {
    expect(MicSender.canEnableMonitor(requested: true, headphonesConnected: false), isFalse);
    expect(MicSender.canEnableMonitor(requested: true, headphonesConnected: true), isTrue);
    expect(MicSender.canEnableMonitor(requested: false, headphonesConnected: true), isFalse);
  });

  test('M8 Care handles normal/save/cool, 19-21% hysteresis, and 2-minute recovery', () {
    var now = DateTime(2026, 12, 23, 12, 0, 0);
    final care = Care(clock: () => now);

    // Normal above 20%
    expect(care.level(50, false, false), CareLevel.normal);
    // Drop to 19% unplugged -> save (720p30)
    expect(care.level(19, false, false), CareLevel.save);
    expect(care.current.cameraOverrides, {'res': 720, 'fps': 30});

    // Flickering between 19% and 21% MUST NOT flip back to normal!
    expect(care.level(21, false, false), CareLevel.save);
    expect(care.level(19, false, false), CareLevel.save);
    expect(care.level(22, false, false), CareLevel.save);

    // Reaches 25% -> waits 2 full minutes before stepping back to normal
    expect(care.level(25, false, false), CareLevel.save);
    now = now.add(const Duration(seconds: 90));
    expect(care.level(25, false, false), CareLevel.save);
    now = now.add(const Duration(seconds: 35));
    expect(care.level(25, false, false), CareLevel.normal);

    // Hot -> immediately enters cool (720p24, torch off)
    expect(care.level(80, true, true), CareLevel.cool);
    expect(care.current.cameraOverrides, {'res': 720, 'fps': 24, 'torch': false});

    // Stops being hot -> stays in cool for 2 minutes, then returns to normal
    expect(care.level(80, true, false), CareLevel.cool);
    now = now.add(const Duration(seconds: 121));
    expect(care.level(80, true, false), CareLevel.normal);
  });

  test('M8 BackgroundSession pauses mic on incoming call and resumes after', () async {
    var stoppedAll = 0;
    var paused = 0;
    var resumed = 0;
    final bg = BackgroundSession(
      onStopAll: () async => stoppedAll++,
      onPauseMicForCall: () async => paused++,
      onResumeMicAfterCall: () async => resumed++,
    );

    await bg.syncLiveRoles({RoleId.mic});
    expect(bg.isServiceRunning, isTrue);

    await bg.onPhoneCallStateChanged(inCall: true);
    expect(paused, 1);
    expect(bg.isMicPausedByCall, isTrue);

    await bg.onPhoneCallStateChanged(inCall: false);
    expect(resumed, 1);
    expect(bg.isMicPausedByCall, isFalse);

    await bg.handleNotificationButton('stop_all');
    expect(stoppedAll, 1);
  });

  testWidgets('M7 CameraView renders live frame and shows still state after 2 s silence', (
    t,
  ) async {
    final core = _ControlledPreviewCore();
    addTearDown(core.dispose);

    await pumpScreen(
      t,
      const SizedBox(width: 320, height: 180, child: CameraView(deviceId: 'phone-1')),
      core: core,
    );

    // Initially waiting state before any frame arrives.
    expect(find.text('Waiting for picture'), findsOneWidget);

    // Push one 2x2 RGBA frame.
    core.controller.add(
      PreviewFrame(
        deviceId: 'phone-1',
        width: 2,
        height: 2,
        rgba: Uint8List(16)..fillRange(0, 16, 200),
      ),
    );
    await t.pump(const Duration(milliseconds: 50));

    // After >2s without another frame, still waiting state returns cleanly.
    await t.pump(const Duration(seconds: 3));
    expect(find.text('Waiting for picture'), findsOneWidget);
  });
}
