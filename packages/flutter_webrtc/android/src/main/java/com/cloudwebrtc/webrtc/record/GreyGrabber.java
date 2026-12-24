package com.cloudwebrtc.webrtc.record;

import android.os.Handler;
import android.os.Looper;

import org.webrtc.VideoFrame;
import org.webrtc.VideoSink;
import org.webrtc.VideoTrack;

import java.nio.ByteBuffer;
import java.util.HashMap;
import java.util.Map;

import io.flutter.plugin.common.MethodChannel;

/** Added for yfph. The next picture of a track, upright, small and grey, to look for things in it. */
public final class GreyGrabber implements VideoSink {
  private final VideoTrack track;
  private final int side;
  private final MethodChannel.Result callback;
  private final Handler main = new Handler(Looper.getMainLooper());
  private boolean done = false;

  public GreyGrabber(VideoTrack track, int side, MethodChannel.Result callback) {
    this.track = track;
    this.side = Math.max(32, side);
    this.callback = callback;
    track.addSink(this);
    // A camera that was stopped sends nothing any more.
    main.postDelayed(() -> finish(null), 1500);
  }

  private void finish(Map<String, Object> got) {
    if (done) return;
    done = true;
    track.removeSink(this);
    callback.success(got);
  }

  @Override
  public void onFrame(VideoFrame frame) {
    if (done) return;
    VideoFrame.Buffer from = frame.getBuffer();
    int long0 = Math.max(from.getWidth(), from.getHeight());
    float k = Math.min(1f, side / (float) long0);
    int w = Math.max(2, Math.round(from.getWidth() * k) & ~1);
    int h = Math.max(2, Math.round(from.getHeight() * k) & ~1);
    // The graphics chip makes it small, so that little has to be copied.
    VideoFrame.Buffer small = from.cropAndScale(0, 0, from.getWidth(), from.getHeight(), w, h);
    VideoFrame.I420Buffer i420 = small.toI420();
    small.release();
    if (i420 == null) return;
    ByteBuffer y = i420.getDataY();
    int stride = i420.getStrideY();
    int turn = frame.getRotation();
    boolean side = turn % 180 != 0;
    int ow = side ? h : w;
    int oh = side ? w : h;
    byte[] out = new byte[ow * oh];
    for (int r = 0; r < h; r++) {
      for (int c = 0; c < w; c++) {
        int x = c;
        int z = r;
        if (turn == 90) {
          x = h - 1 - r;
          z = c;
        } else if (turn == 180) {
          x = w - 1 - c;
          z = h - 1 - r;
        } else if (turn == 270) {
          x = r;
          z = w - 1 - c;
        }
        out[z * ow + x] = y.get(r * stride + c);
      }
    }
    i420.release();
    Map<String, Object> got = new HashMap<>();
    got.put("w", ow);
    got.put("h", oh);
    got.put("px", out);
    main.post(() -> finish(got));
  }
}
