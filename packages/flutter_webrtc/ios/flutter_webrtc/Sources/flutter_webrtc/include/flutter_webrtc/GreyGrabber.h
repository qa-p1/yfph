// Added for yfph.
#import <Flutter/Flutter.h>
#import <WebRTC/WebRTC.h>

/// Gives the next picture of a track once: {w, h, px}, upright, small and grey, or nil.
@interface GreyGrabber : NSObject <RTCVideoRenderer>

- (instancetype)initWithTrack:(RTCVideoTrack*)track side:(int)side result:(FlutterResult)result;

@end
