// Added for yfph. The next picture of a track, upright, small and grey, to look for things in it.
#import "GreyGrabber.h"

@implementation GreyGrabber {
  RTCVideoTrack* _track;
  int _side;
  FlutterResult _result;
  BOOL _done;
}

- (instancetype)initWithTrack:(RTCVideoTrack*)track side:(int)side result:(FlutterResult)result {
  self = [super init];
  if (self) {
    _track = track;
    _side = MAX(32, side);
    _result = result;
    [track addRenderer:self];
    // A camera that was stopped sends nothing any more.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(1.5 * NSEC_PER_SEC)),
                   dispatch_get_main_queue(), ^{
                     [self finish:nil];
                   });
  }
  return self;
}

- (void)finish:(NSDictionary*)got {
  if (_result == nil) return;
  _done = YES;
  [_track removeRenderer:self];
  _track = nil;
  _result(got);
  _result = nil;
}

- (void)setSize:(CGSize)size {
}

- (void)renderFrame:(nullable RTCVideoFrame*)frame {
  if (_done || frame == nil) return;
  _done = YES;
  id<RTCI420Buffer> from = [frame.buffer toI420];
  int fw = from.width, fh = from.height;
  float k = MIN(1.0f, _side / (float)MAX(fw, fh));
  int w = MAX(2, (int)roundf(fw * k)), h = MAX(2, (int)roundf(fh * k));
  BOOL turned = frame.rotation == RTCVideoRotation_90 || frame.rotation == RTCVideoRotation_270;
  int ow = turned ? h : w, oh = turned ? w : h;
  NSMutableData* out = [NSMutableData dataWithLength:(NSUInteger)(ow * oh)];
  uint8_t* to = out.mutableBytes;
  const uint8_t* y = from.dataY;
  int stride = from.strideY;
  for (int r = 0; r < h; r++) {
    int y0 = r * fh / h, y1 = MAX(y0 + 1, (r + 1) * fh / h);
    for (int c = 0; c < w; c++) {
      int x0 = c * fw / w, x1 = MAX(x0 + 1, (c + 1) * fw / w);
      // The mean of a few points is enough, and calm.
      int sum = 0, n = 0;
      for (int yy = y0; yy < y1; yy += MAX(1, (y1 - y0) / 2)) {
        for (int xx = x0; xx < x1; xx += MAX(1, (x1 - x0) / 2)) {
          sum += y[yy * stride + xx];
          n++;
        }
      }
      int x = c, z = r;
      if (frame.rotation == RTCVideoRotation_90) {
        x = h - 1 - r;
        z = c;
      } else if (frame.rotation == RTCVideoRotation_180) {
        x = w - 1 - c;
        z = h - 1 - r;
      } else if (frame.rotation == RTCVideoRotation_270) {
        x = r;
        z = w - 1 - c;
      }
      to[z * ow + x] = (uint8_t)(sum / MAX(1, n));
    }
  }
  NSDictionary* got = @{
    @"w" : @(ow),
    @"h" : @(oh),
    @"px" : [FlutterStandardTypedData typedDataWithBytes:out],
  };
  dispatch_async(dispatch_get_main_queue(), ^{
    [self finish:got];
  });
}

@end
