#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#include <time.h>
#include <os/lock.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wunguarded-availability-new"

typedef struct {
    uint64_t generation;
    uint32_t display, ids[3];
} DDFilterKey;

extern bool dd_filter_covers(DDFilterKey old, DDFilterKey next);
extern NSArray<SCWindow *> *dd_match_exclusions(SCShareableContent *content, DDFilterKey *key,
                                                size_t count);

static SCStreamConfiguration *make_stream_config(uint32_t width, uint32_t height) {
    SCStreamConfiguration *config = [SCStreamConfiguration new];
    config.width = width;
    config.height = height;
    config.scalesToFit = YES;
    config.showsCursor = NO;
    config.pixelFormat = kCVPixelFormatType_32BGRA;
    config.minimumFrameInterval = CMTimeMake(1, 30);
    config.queueDepth = 3;
    return config;
}

// All mutable state is guarded by _lock.
@interface DDResidentStream : NSObject <SCStreamOutput, SCStreamDelegate> {
@public
    os_unfair_lock _lock;
    CVPixelBufferRef _latestFrame;
    BOOL _stopped;
    DDFilterKey _key;
    uint32_t _width, _height;
    SCStream *_stream;
}
@property(readonly) dispatch_queue_t queue;
@end

@implementation DDResidentStream
- (instancetype)initWithKey:(DDFilterKey)key width:(uint32_t)width height:(uint32_t)height {
    if (!(self = [super init])) return nil;
    _lock = OS_UNFAIR_LOCK_INIT;
    _key = key;
    _width = width;
    _height = height;
    _queue = dispatch_queue_create("com.deskdive.resident-stream", dispatch_queue_attr_make_with_qos_class(
        DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
    return self;
}

- (void)dealloc {
    if (_latestFrame) CVPixelBufferRelease(_latestFrame);
}

- (BOOL)isStopped {
    os_unfair_lock_lock(&_lock);
    BOOL stopped = _stopped;
    os_unfair_lock_unlock(&_lock);
    return stopped;
}

- (CVPixelBufferRef)copyLatestFrame {
    os_unfair_lock_lock(&_lock);
    CVPixelBufferRef pb = (!_stopped && _latestFrame) ? CVPixelBufferRetain(_latestFrame) : NULL;
    os_unfair_lock_unlock(&_lock);
    return pb;
}

- (void)clearLatestFrame {
    os_unfair_lock_lock(&_lock);
    CVPixelBufferRef old = _latestFrame;
    _latestFrame = NULL;
    os_unfair_lock_unlock(&_lock);
    if (old) CVPixelBufferRelease(old);
}

- (DDFilterKey)key {
    os_unfair_lock_lock(&_lock);
    DDFilterKey key = _key;
    os_unfair_lock_unlock(&_lock);
    return key;
}

- (BOOL)matchesWidth:(uint32_t)width height:(uint32_t)height {
    os_unfair_lock_lock(&_lock);
    BOOL same = _width == width && _height == height;
    os_unfair_lock_unlock(&_lock);
    return same;
}

- (SCStream *)stream {
    os_unfair_lock_lock(&_lock);
    SCStream *stream = _stream;
    os_unfair_lock_unlock(&_lock);
    return stream;
}

- (void)stopAsync {
    os_unfair_lock_lock(&_lock);
    BOOL already = _stopped;
    _stopped = YES;
    CVPixelBufferRef old = _latestFrame;
    _latestFrame = NULL;
    SCStream *stream = _stream;
    _stream = nil;
    os_unfair_lock_unlock(&_lock);
    if (old) CVPixelBufferRelease(old);
    if (!already && stream) [stream stopCaptureWithCompletionHandler:nil];
}

- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sampleBuffer
        ofType:(SCStreamOutputType)type {
    if (type != SCStreamOutputTypeScreen || !CMSampleBufferIsValid(sampleBuffer)) return;
    CFArrayRef attachments = CMSampleBufferGetSampleAttachmentsArray(sampleBuffer, false);
    if (attachments && CFArrayGetCount(attachments) > 0) {
        CFDictionaryRef info = (CFDictionaryRef)CFArrayGetValueAtIndex(attachments, 0);
        CFNumberRef value = info ? (CFNumberRef)CFDictionaryGetValue(info, SCStreamFrameInfoStatus) : NULL;
        NSInteger status = SCFrameStatusComplete;
        if (value && CFNumberGetValue(value, kCFNumberNSIntegerType, &status) &&
            status != SCFrameStatusComplete) return;
    }
    CVPixelBufferRef pb = CMSampleBufferGetImageBuffer(sampleBuffer);
    if (!pb) return;
    CVPixelBufferRetain(pb);
    os_unfair_lock_lock(&_lock);
    CVPixelBufferRef old = pb;
    if (!_stopped) {
        old = _latestFrame;
        _latestFrame = pb;
    }
    os_unfair_lock_unlock(&_lock);
    if (old) CVPixelBufferRelease(old);
}

- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {
    [self stopAsync];
}
@end

static os_unfair_lock g_lock = OS_UNFAIR_LOCK_INIT;
static DDResidentStream *g_active = nil;
static uint64_t g_generation = 0;
static uint64_t g_lastUse = 0;
static dispatch_source_t g_idleTimer;

// Both clocks pause during system sleep, so idle time excludes sleep.
static uint64_t idle_ns(void) {
    static uint64_t ns;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        const char *env = getenv("DESKDIVE_STREAM_IDLE_SECS");
        double secs = env ? strtod(env, NULL) : 0;
        ns = (uint64_t)((secs > 0 ? secs : 30) * NSEC_PER_SEC);
    });
    return ns;
}

// Stops and forgets the active stream. Caller holds g_lock.
static DDResidentStream *take_active_locked(void) {
    DDResidentStream *old = g_active;
    g_active = nil;
    ++g_generation;
    return old;
}

void dd_stream_stop(void) {
    os_unfair_lock_lock(&g_lock);
    DDResidentStream *old = take_active_locked();
    os_unfair_lock_unlock(&g_lock);
    if (old) [old stopAsync];
}

// Releases the stream, and with it the system recording indicator, after an idle period.
static void stop_if_idle(void) {
    os_unfair_lock_lock(&g_lock);
    DDResidentStream *old = nil;
    if (g_active && clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - g_lastUse >= idle_ns()) old = take_active_locked();
    os_unfair_lock_unlock(&g_lock);
    if (old) [old stopAsync];
}

static void touch_locked(void) {
    g_lastUse = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    if (!g_idleTimer) {
        g_idleTimer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0,
                                             dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
        dispatch_source_set_event_handler(g_idleTimer, ^{ stop_if_idle(); });
        dispatch_resume(g_idleTimer);
    }
    dispatch_source_set_timer(g_idleTimer, dispatch_time(DISPATCH_TIME_NOW, (int64_t)idle_ns()),
                              DISPATCH_TIME_FOREVER, NSEC_PER_SEC);
}

static void start_stream_async(DDFilterKey key, size_t excluded_count, uint32_t width, uint32_t height) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{ atexit(dd_stream_stop); });

    DDResidentStream *holder = [[DDResidentStream alloc] initWithKey:key width:width height:height];
    os_unfair_lock_lock(&g_lock);
    DDResidentStream *old = g_active;
    g_active = holder;
    uint64_t generation = ++g_generation;
    touch_locked();
    os_unfair_lock_unlock(&g_lock);
    if (old) [old stopAsync];

    [SCShareableContent getShareableContentExcludingDesktopWindows:(excluded_count == 0)
                                              onScreenWindowsOnly:(excluded_count == 0)
                                                completionHandler:^(SCShareableContent *content, NSError *err) {
        os_unfair_lock_lock(&g_lock);
        BOOL stale = g_generation != generation || g_active != holder;
        os_unfair_lock_unlock(&g_lock);
        DDFilterKey current = key;
        NSArray<SCWindow *> *matches = content && !err ? dd_match_exclusions(content, &current, excluded_count) : nil;
        SCDisplay *display = nil;
        for (SCDisplay *candidate in matches ? content.displays : @[]) {
            if (candidate.displayID == current.display) display = candidate;
        }
        SCContentFilter *filter = display ? [[SCContentFilter alloc] initWithDisplay:display
                                                                   excludingWindows:matches] : nil;
        SCStream *stream = filter ? [[SCStream alloc] initWithFilter:filter
                                                      configuration:make_stream_config(width, height)
                                                           delegate:holder] : nil;
        if (stale || !stream ||
            ![stream addStreamOutput:holder type:SCStreamOutputTypeScreen
                  sampleHandlerQueue:holder.queue error:nil]) {
            [holder stopAsync];
            return;
        }
        os_unfair_lock_lock(&holder->_lock);
        BOOL stopped = holder->_stopped;
        if (!stopped) {
            holder->_key = current;
            holder->_stream = stream;
        }
        os_unfair_lock_unlock(&holder->_lock);
        if (stopped) {
            [stream stopCaptureWithCompletionHandler:nil];
            return;
        }
        [stream startCaptureWithCompletionHandler:^(NSError *startErr) {
            // A stop that raced ahead of startCapture can leave the stream running.
            if (startErr || [holder isStopped]) {
                [holder stopAsync];
                if (!startErr) [stream stopCaptureWithCompletionHandler:nil];
            }
        }];
    }];
}

int32_t dd_stream_try_capture(uint32_t display_id, uint32_t width, uint32_t height,
                              const uint32_t *excluded_ids, size_t excluded_count,
                              uint64_t generation, uint8_t *rgba_out, size_t rgba_len) {
    if (!width || !height || !rgba_out || excluded_count > 3 || (excluded_count && !excluded_ids)) return -1;
    if (rgba_len != (size_t)width * (size_t)height * 4) return -1;
    if (@available(macOS 12.3, *)) {
        @autoreleasepool {
            DDFilterKey key = {.generation = generation, .display = display_id};
            for (size_t i = 0; i < excluded_count; ++i) {
                if (!excluded_ids[i]) return -1;
                key.ids[i] = excluded_ids[i];
            }

            os_unfair_lock_lock(&g_lock);
            DDResidentStream *active = g_active;
            touch_locked();
            os_unfair_lock_unlock(&g_lock);

            DDFilterKey activeKey = active ? [active key] : (DDFilterKey){0};
            if (active && ![active isStopped] && activeKey.display == display_id &&
                dd_filter_covers(activeKey, key)) {
                if ([active matchesWidth:width height:height]) {
                    CVPixelBufferRef pb = [active copyLatestFrame];
                    if (!pb) return 1;
                    int32_t rc = 1;
                    size_t bpr = CVPixelBufferGetBytesPerRow(pb);
                    if (CVPixelBufferGetWidth(pb) == width && CVPixelBufferGetHeight(pb) == height &&
                        bpr >= (size_t)width * 4 &&
                        CVPixelBufferLockBaseAddress(pb, kCVPixelBufferLock_ReadOnly) == kCVReturnSuccess) {
                        const uint8_t *base = (const uint8_t *)CVPixelBufferGetBaseAddress(pb);
                        for (uint32_t y = 0; base && y < height; ++y) {
                            const uint8_t *src = base + (size_t)y * bpr;
                            uint8_t *dst = rgba_out + (size_t)y * (size_t)width * 4;
                            for (uint32_t x = 0; x < width; ++x) {
                                dst[x * 4 + 0] = src[x * 4 + 2];
                                dst[x * 4 + 1] = src[x * 4 + 1];
                                dst[x * 4 + 2] = src[x * 4 + 0];
                                dst[x * 4 + 3] = 255;
                            }
                            rc = 0;
                        }
                        CVPixelBufferUnlockBaseAddress(pb, kCVPixelBufferLock_ReadOnly);
                    }
                    CVPixelBufferRelease(pb);
                    return rc;
                }
                SCStream *running = [active stream];
                if (running) {
                    // Same display and HUD filter, different output size: reconfigure in place.
                    os_unfair_lock_lock(&active->_lock);
                    active->_width = width;
                    active->_height = height;
                    os_unfair_lock_unlock(&active->_lock);
                    [active clearLatestFrame];
                    [running updateConfiguration:make_stream_config(width, height)
                               completionHandler:^(NSError *err) { if (err) [active stopAsync]; }];
                    return 1;
                }
            }

            // No usable stream: start one asynchronously and let the caller fall back.
            start_stream_async(key, excluded_count, width, height);
            return 1;
        }
    }
    return -1;
}

#pragma clang diagnostic pop
