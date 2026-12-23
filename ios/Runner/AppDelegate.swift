import AVFoundation
import CallKit
import CoreHaptics
import Flutter
import MediaPlayer
import UIKit
import Vision

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  private var phone: PhoneChannel?

  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
    if let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "PhoneChannel") {
      phone = PhoneChannel(registrar.messenger())
    }
  }
}

/// Small things only the phone itself knows and can do. `PhoneSystem` in Dart is the other side.
/// Events are `{k, v}`: `headphones`, `hot`, `call` and `volume`.
final class PhoneChannel: NSObject, FlutterStreamHandler, CXCallObserverDelegate, AVAudioPlayerDelegate
{
  private var sink: FlutterEventSink?
  private let calls = CXCallObserver()
  private var haptics: CHHapticEngine?
  private var shaking: CHHapticPatternPlayer?
  private var player: AVAudioPlayer?
  private var played: FlutterResult?
  private var ringer: AVAudioPlayer?
  private var volume: NSKeyValueObservation?
  private var slider: MPVolumeView?
  private var own: Float?

  init(_ messenger: FlutterBinaryMessenger) {
    super.init()
    FlutterMethodChannel(name: "yfph/phone", binaryMessenger: messenger)
      .setMethodCallHandler { [weak self] call, result in
        guard let self else { return result(nil) }
        self.on(call, result)
      }
    FlutterEventChannel(name: "yfph/phone/events", binaryMessenger: messenger)
      .setStreamHandler(self)
  }

  private func tell(_ kind: String, _ value: Any?) {
    DispatchQueue.main.async { self.sink?(["k": kind, "v": value ?? NSNull()]) }
  }

  // MARK: What happens

  func onListen(withArguments _: Any?, eventSink: @escaping FlutterEventSink) -> FlutterError? {
    sink = eventSink
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(route), name: AVAudioSession.routeChangeNotification, object: nil)
    center.addObserver(
      self, selector: #selector(heat), name: ProcessInfo.thermalStateDidChangeNotification,
      object: nil)
    calls.setDelegate(self, queue: .main)
    route()
    heat()
    return nil
  }

  func onCancel(withArguments _: Any?) -> FlutterError? {
    sink = nil
    NotificationCenter.default.removeObserver(self)
    calls.setDelegate(nil, queue: nil)
    return nil
  }

  @objc private func route() {
    let ears: Set<AVAudioSession.Port> = [
      .headphones, .bluetoothA2DP, .bluetoothHFP, .bluetoothLE, .usbAudio,
    ]
    let on = AVAudioSession.sharedInstance().currentRoute.outputs.contains {
      ears.contains($0.portType)
    }
    tell("headphones", on)
  }

  @objc private func heat() {
    let now = ProcessInfo.processInfo.thermalState
    tell("hot", now == .serious || now == .critical)
  }

  func callObserver(_ observer: CXCallObserver, callChanged _: CXCall) {
    tell("call", observer.calls.contains { !$0.hasEnded && ($0.hasConnected || $0.isOutgoing) })
  }

  // MARK: What it does

  private func on(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    switch call.method {
    case "vibrate":
      shake(args["small"] as? Int ?? 0, args["large"] as? Int ?? 0)
      result(nil)
    case "play":
      play(args["path"] as? String, result)
    case "ring":
      ring(call.arguments as? Bool ?? false)
      result(nil)
    case "light":
      result(light(call.arguments as? Bool ?? false))
    case "volume_keys":
      volumeKeys(call.arguments as? Bool ?? false)
      result(nil)
    case "read_text":
      readText((call.arguments as? FlutterStandardTypedData)?.data, result)
    case "access":
      // An iPhone gives none of these to any app.
      result(["touch": false, "notes": false, "sound": false])
    case "settings":
      if let url = URL(string: UIApplication.openSettingsURLString) {
        UIApplication.shared.open(url)
      }
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  /// The two motors of a controller, as strength and sharpness of the one in the phone.
  private func shake(_ small: Int, _ large: Int) {
    try? shaking?.stop(atTime: CHHapticTimeImmediate)
    shaking = nil
    let much = Float(max(large, small * 2 / 3)) / 255
    guard much > 0, CHHapticEngine.capabilitiesForHardware().supportsHaptics else { return }
    do {
      let engine = try haptics ?? CHHapticEngine()
      if haptics == nil {
        haptics = engine
        engine.playsHapticsOnly = true
        engine.isAutoShutdownEnabled = true
        // The system stops it, for a call for example. The next shake makes a new one.
        engine.stoppedHandler = { [weak self] _ in self?.haptics = nil }
        engine.resetHandler = { [weak self] in self?.haptics = nil }
      }
      try engine.start()
      let event = CHHapticEvent(
        eventType: .hapticContinuous,
        parameters: [
          CHHapticEventParameter(parameterID: .hapticIntensity, value: min(much, 1)),
          CHHapticEventParameter(
            parameterID: .hapticSharpness, value: small > large ? 0.8 : 0.2),
        ], relativeTime: 0, duration: 1)
      let p = try engine.makePlayer(with: CHHapticPattern(events: [event], parameters: []))
      try p.start(atTime: CHHapticTimeImmediate)
      shaking = p
    } catch {
      haptics = nil
    }
  }

  /// The words in a photo, line by line. Runs on the phone.
  private func readText(_ photo: Data?, _ result: @escaping FlutterResult) {
    guard let photo else {
      return result(FlutterError(code: "photo", message: nil, details: nil))
    }
    DispatchQueue.global(qos: .userInitiated).async {
      let request = VNRecognizeTextRequest()
      request.recognitionLevel = .accurate
      request.usesLanguageCorrection = true
      if #available(iOS 16.0, *) { request.automaticallyDetectsLanguage = true }
      do {
        try VNImageRequestHandler(data: photo).perform([request])
        let lines = (request.results ?? []).compactMap { line -> [String: Any]? in
          guard let text = line.topCandidates(1).first?.string else { return nil }
          // Apple counts from the lower left.
          return ["text": text, "x": line.boundingBox.minX, "y": 1 - line.boundingBox.maxY]
        }
        DispatchQueue.main.async { result(lines) }
      } catch {
        DispatchQueue.main.async {
          result(FlutterError(code: "read", message: nil, details: nil))
        }
      }
    }
  }

  /// Answers when the sound is over.
  private func play(_ path: String?, _ result: @escaping FlutterResult) {
    played?(nil)
    played = nil
    player?.stop()
    guard let path, let p = try? AVAudioPlayer(contentsOf: URL(fileURLWithPath: path)) else {
      return result(FlutterError(code: "sound", message: nil, details: nil))
    }
    let session = AVAudioSession.sharedInstance()
    if session.category != .playAndRecord {
      try? session.setCategory(.playback, options: .mixWithOthers)
    }
    try? session.setActive(true)
    player = p
    played = result
    p.delegate = self
    p.play()
  }

  func audioPlayerDidFinishPlaying(_ p: AVAudioPlayer, successfully _: Bool) {
    guard p === player else { return }
    player = nil
    played?(nil)
    played = nil
  }

  /// Loud, also when the switch at the side says silent.
  private func ring(_ on: Bool) {
    ringer?.stop()
    ringer = nil
    guard on else { return }
    let session = AVAudioSession.sharedInstance()
    try? session.setCategory(.playback)
    try? session.setActive(true)
    ringer = try? AVAudioPlayer(data: Self.bell)
    ringer?.numberOfLoops = -1
    ringer?.volume = 1
    ringer?.play()
    UINotificationFeedbackGenerator().notificationOccurred(.warning)
  }

  /// Two tones and a pause, as a WAVE file.
  private static let bell: Data = {
    let rate = 22_050
    var pcm = [Int16]()
    for i in 0..<rate * 3 / 2 {
      let t = Double(i) / Double(rate)
      let part = t.truncatingRemainder(dividingBy: 0.25)
      let on = t < 1.0
      let hz = Int(t / 0.25) % 2 == 0 ? 988.0 : 1_319.0
      let edge = min(1, min(part, 0.25 - part) * 120)
      let wave = sin(2 * .pi * hz * t) + 0.35 * sin(4 * .pi * hz * t)
      pcm.append(on ? Int16(wave / 1.35 * edge * 31_000) : 0)
    }
    var d = Data()
    func put<T: FixedWidthInteger>(_ v: T) { withUnsafeBytes(of: v.littleEndian) { d.append(contentsOf: $0) } }
    let bytes = UInt32(pcm.count * 2)
    d.append(contentsOf: Array("RIFF".utf8))
    put(36 + bytes)
    d.append(contentsOf: Array("WAVEfmt ".utf8))
    put(UInt32(16))
    put(UInt16(1))
    put(UInt16(1))
    put(UInt32(rate))
    put(UInt32(rate * 2))
    put(UInt16(2))
    put(UInt16(16))
    d.append(contentsOf: Array("data".utf8))
    put(bytes)
    pcm.forEach { put($0) }
    return d
  }()

  private func light(_ on: Bool) -> Bool {
    guard let cam = AVCaptureDevice.default(for: .video), cam.hasTorch else { return false }
    do {
      try cam.lockForConfiguration()
      cam.torchMode = on ? .on : .off
      cam.unlockForConfiguration()
      return true
    } catch {
      return false
    }
  }

  // MARK: Volume keys

  /// An iPhone tells apps only that the loudness changed. So it is put back each time, and the
  /// bar of the system stays away while its own slider is on the page.
  private func volumeKeys(_ on: Bool) {
    volume = nil
    slider?.removeFromSuperview()
    slider = nil
    own = nil
    guard on else { return }
    let session = AVAudioSession.sharedInstance()
    if session.category != .playAndRecord {
      try? session.setCategory(.ambient, options: .mixWithOthers)
    }
    try? session.setActive(true)
    let view = MPVolumeView(frame: CGRect(x: -200, y: -200, width: 1, height: 1))
    view.alpha = 0.01
    UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.windows.first }
      .first?.addSubview(view)
    slider = view
    let rest = min(max(session.outputVolume, 0.2), 0.8)
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in self?.put(rest) }
    volume = session.observe(\.outputVolume, options: [.old, .new]) { [weak self] _, change in
      guard let old = change.oldValue, let new = change.newValue, old != new else { return }
      DispatchQueue.main.async {
        guard let self else { return }
        if let mine = self.own, abs(mine - new) < 0.02 {
          self.own = nil
          return
        }
        self.tell("volume", new > old ? "up" : "down")
        self.put(rest)
      }
    }
  }

  private func put(_ v: Float) {
    guard let s = slider?.subviews.compactMap({ $0 as? UISlider }).first else { return }
    if abs(AVAudioSession.sharedInstance().outputVolume - v) < 0.02 { return }
    own = v
    s.value = v
    s.sendActions(for: .valueChanged)
  }
}
