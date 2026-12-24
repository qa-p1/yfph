package com.cloudwebrtc.webrtc.video.camera;

import android.content.Context;
import android.graphics.Rect;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.MeteringRectangle;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.os.Build;
import android.os.Handler;
import android.util.Range;
import android.util.Size;
import android.view.Surface;
import android.view.WindowManager;

import com.cloudwebrtc.webrtc.video.VideoCapturerInfo;

import org.webrtc.Camera2Capturer;
import org.webrtc.CameraEnumerationAndroid;

import java.lang.reflect.Field;
import java.util.HashMap;
import java.util.Map;

/**
 * Added for yfph. Sets zoom, torch, focus and exposure of the open camera in one request, so that
 * changing one of them does not undo the others.
 */
public final class CameraControls {
  private final Context context;

  public CameraControls(Context context) {
    this.context = context;
  }

  private static Object field(Class<?> of, Object from, String name) throws Exception {
    Field f = of.getDeclaredField(name);
    f.setAccessible(true);
    return f.get(from);
  }

  private static final class Open {
    CameraCaptureSession session;
    CameraDevice device;
    CameraEnumerationAndroid.CaptureFormat format;
    int fpsUnit;
    Surface surface;
    Handler handler;
    CameraCharacteristics about;
  }

  private static Open open(VideoCapturerInfo info) throws Exception {
    if (info == null || !(info.capturer instanceof Camera2Capturer)) {
      throw new IllegalStateException("no camera2 capturer");
    }
    Object s = field(Camera2Capturer.class.getSuperclass(), info.capturer, "currentSession");
    if (s == null) throw new IllegalStateException("camera is not open yet");
    CameraManager manager =
        (CameraManager) field(Camera2Capturer.class, info.capturer, "cameraManager");
    Open o = new Open();
    o.session = (CameraCaptureSession) field(s.getClass(), s, "captureSession");
    o.device = (CameraDevice) field(s.getClass(), s, "cameraDevice");
    o.format =
        (CameraEnumerationAndroid.CaptureFormat) field(s.getClass(), s, "captureFormat");
    o.fpsUnit = (int) field(s.getClass(), s, "fpsUnitFactor");
    o.surface = (Surface) field(s.getClass(), s, "surface");
    o.handler = (Handler) field(s.getClass(), s, "cameraThreadHandler");
    if (o.session == null || o.device == null || o.surface == null) {
      throw new IllegalStateException("camera is not open yet");
    }
    o.about = manager.getCameraCharacteristics(o.device.getId());
    return o;
  }

  private static boolean has(int[] all, int one) {
    if (all == null) return false;
    for (int a : all) if (a == one) return true;
    return false;
  }

  private static Range<Float> zoomRange(CameraCharacteristics about) {
    if (Build.VERSION.SDK_INT >= 30) {
      Range<Float> r = about.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE);
      if (r != null) return r;
    }
    Float max = about.get(CameraCharacteristics.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM);
    return new Range<>(1f, max == null ? 1f : Math.max(1f, max));
  }

  private static boolean manualFocus(CameraCharacteristics about) {
    Float near = about.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE);
    return near != null
        && near > 0
        && has(
            about.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES),
            CaptureRequest.CONTROL_AF_MODE_OFF);
  }

  /** What the open camera can do: torch, minZoom, maxZoom, focus. */
  public Map<String, Object> abilities(VideoCapturerInfo info) throws Exception {
    Open o = open(info);
    Range<Float> zoom = zoomRange(o.about);
    Map<String, Object> m = new HashMap<>();
    m.put("torch", Boolean.TRUE.equals(o.about.get(CameraCharacteristics.FLASH_INFO_AVAILABLE)));
    m.put("minZoom", (double) zoom.getLower());
    m.put("maxZoom", (double) zoom.getUpper());
    m.put("focus", manualFocus(o.about));
    int height = 0;
    StreamConfigurationMap sizes =
        o.about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
    Size[] all = sizes == null ? null : sizes.getOutputSizes(SurfaceTexture.class);
    if (all != null) for (Size z : all) height = Math.max(height, Math.min(z.getWidth(), z.getHeight()));
    m.put("height", height);
    int fps = 30;
    Range<Integer>[] rates =
        o.about.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);
    if (rates != null) for (Range<Integer> r : rates) fps = Math.max(fps, r.getUpper());
    m.put("fps", fps);
    return m;
  }

  /**
   * zoom: 1 is the plain lens. focus: null is automatic, otherwise 0 (near) to 1 (far). x and y: a
   * point of the upright picture from 0 to 1 to be sharp and well lit.
   */
  public void apply(VideoCapturerInfo info, Map<String, Object> want) throws Exception {
    Open o = open(info);
    CaptureRequest.Builder b = o.device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD);
    b.addTarget(o.surface);
    b.set(
        CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE,
        new Range<>(
            o.format.framerate.min / o.fpsUnit, o.format.framerate.max / o.fpsUnit));
    b.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON);

    Rect area = o.about.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE);
    Rect seen = area == null ? null : new Rect(0, 0, area.width(), area.height());
    Object z = want.get("zoom");
    Range<Float> range = zoomRange(o.about);
    float zoom = range.clamp(z instanceof Number ? ((Number) z).floatValue() : 1f);
    if (Build.VERSION.SDK_INT >= 30
        && o.about.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE) != null) {
      b.set(CaptureRequest.CONTROL_ZOOM_RATIO, zoom);
    } else if (seen != null) {
      int w = Math.round(seen.width() / zoom);
      int h = Math.round(seen.height() / zoom);
      int left = (seen.width() - w) / 2;
      int top = (seen.height() - h) / 2;
      seen = new Rect(left, top, left + w, top + h);
      b.set(CaptureRequest.SCALER_CROP_REGION, seen);
    }

    boolean torch = Boolean.TRUE.equals(want.get("torch"));
    b.set(
        CaptureRequest.FLASH_MODE,
        torch ? CaptureRequest.FLASH_MODE_TORCH : CaptureRequest.FLASH_MODE_OFF);

    boolean lock = Boolean.TRUE.equals(want.get("lock"));
    Object focus = want.get("focus");
    int[] modes = o.about.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES);
    if (focus instanceof Number && manualFocus(o.about)) {
      float near = o.about.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE);
      float far = Math.max(0f, Math.min(1f, ((Number) focus).floatValue()));
      b.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_OFF);
      b.set(CaptureRequest.LENS_FOCUS_DISTANCE, near * (1f - far));
    } else if (lock && has(modes, CaptureRequest.CONTROL_AF_MODE_AUTO)) {
      b.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_AUTO);
    } else if (has(modes, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO)) {
      b.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO);
    }

    Object x = want.get("x");
    Object y = want.get("y");
    MeteringRectangle[] spot = null;
    if (seen != null && x instanceof Number && y instanceof Number) {
      spot =
          new MeteringRectangle[] {
            spot(o.about, seen, ((Number) x).floatValue(), ((Number) y).floatValue())
          };
      Integer af = o.about.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AF);
      if (af != null && af > 0) b.set(CaptureRequest.CONTROL_AF_REGIONS, spot);
      Integer ae = o.about.get(CameraCharacteristics.CONTROL_MAX_REGIONS_AE);
      if (ae != null && ae > 0) b.set(CaptureRequest.CONTROL_AE_REGIONS, spot);
    }

    if (lock && Boolean.TRUE.equals(o.about.get(CameraCharacteristics.CONTROL_AE_LOCK_AVAILABLE))) {
      b.set(CaptureRequest.CONTROL_AE_LOCK, true);
    }
    o.session.setRepeatingRequest(b.build(), null, o.handler);

    // In this mode the lens looks for the sharp point once and then stays.
    if (lock && !(focus instanceof Number) && has(modes, CaptureRequest.CONTROL_AF_MODE_AUTO)) {
      b.set(CaptureRequest.CONTROL_AF_TRIGGER, CaptureRequest.CONTROL_AF_TRIGGER_START);
      o.session.capture(b.build(), null, o.handler);
    }
  }

  private MeteringRectangle spot(CameraCharacteristics about, Rect seen, float ux, float uy) {
    Integer sensor = about.get(CameraCharacteristics.SENSOR_ORIENTATION);
    Integer facing = about.get(CameraCharacteristics.LENS_FACING);
    WindowManager wm = (WindowManager) context.getSystemService(Context.WINDOW_SERVICE);
    @SuppressWarnings("deprecation")
    int shown = wm == null ? 0 : wm.getDefaultDisplay().getRotation() * 90;
    boolean front = facing != null && facing == CameraCharacteristics.LENS_FACING_FRONT;
    int turn = ((sensor == null ? 90 : sensor) + (front ? shown : 360 - shown)) % 360;
    float sx;
    float sy;
    switch (turn) {
      case 90:
        sx = uy;
        sy = 1 - ux;
        break;
      case 180:
        sx = 1 - ux;
        sy = 1 - uy;
        break;
      case 270:
        sx = 1 - uy;
        sy = ux;
        break;
      default:
        sx = ux;
        sy = uy;
    }
    int w = seen.width() / 8;
    int h = seen.height() / 8;
    int left = Math.max(0, Math.round(seen.left + sx * seen.width()) - w / 2);
    int top = Math.max(0, Math.round(seen.top + sy * seen.height()) - h / 2);
    return new MeteringRectangle(
        Math.min(left, seen.right - w),
        Math.min(top, seen.bottom - h),
        w,
        h,
        MeteringRectangle.METERING_WEIGHT_MAX);
  }
}
