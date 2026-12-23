// Sends real event objects to the viewer and checks what the camera does:
// viewer-test <samples>
#import <Cocoa/Cocoa.h>

#import "DQLViewerView.h"

static int failures = 0;
#define CHECK(condition)                                                                       \
    do {                                                                                       \
        if (!(condition)) ++failures, printf("line %d: failed: %s\n", __LINE__, #condition); \
    } while (0)

// AppKit has no public way to make these events.
@interface GestureEvent : NSEvent
@property(nonatomic) NSPoint point;
@property(nonatomic) CGFloat amount;
@end
@implementation GestureEvent
- (NSPoint)locationInWindow { return self.point; }
- (CGFloat)magnification { return self.amount; }
- (float)rotation { return (float)self.amount; }
@end

static NSWindow *window;
static DQLViewerView *viewer;

static void mouse(NSEventType type, CGFloat x, CGFloat y, NSEventModifierFlags flags, NSInteger clicks) {
    NSEvent *e = [NSEvent mouseEventWithType:type location:NSMakePoint(x, y) modifierFlags:flags timestamp:0
                                windowNumber:window.windowNumber context:nil eventNumber:0 clickCount:clicks pressure:1];
    NSView *v = [viewer hitTest:NSMakePoint(x, y)];
    CHECK(v == viewer.eventView);
    switch (type) {
        case NSEventTypeLeftMouseDown: [v mouseDown:e]; break;
        case NSEventTypeLeftMouseDragged: [v mouseDragged:e]; break;
        case NSEventTypeLeftMouseUp: [v mouseUp:e]; break;
        case NSEventTypeRightMouseDown: [v rightMouseDown:e]; break;
        case NSEventTypeRightMouseDragged: [v rightMouseDragged:e]; break;
        default: abort();
    }
}
static void drag(CGFloat dx, CGFloat dy, NSEventModifierFlags flags) {
    mouse(NSEventTypeLeftMouseDown, 300, 200, flags, 1);
    for (int i = 1; i <= 5; ++i) mouse(NSEventTypeLeftMouseDragged, 300 + dx * i / 5, 200 + dy * i / 5, flags, 1);
    mouse(NSEventTypeLeftMouseUp, 300 + dx, 200 + dy, flags, 1);
}
static void scroll(int dx, int dy, bool trackpad, CGEventFlags flags) {
    CGEventRef e = CGEventCreateScrollWheelEvent(nullptr, trackpad ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine, 2, dy, dx);
    if (trackpad) {
        CGEventSetIntegerValueField(e, kCGScrollWheelEventIsContinuous, 1);
        CGEventSetIntegerValueField(e, kCGScrollWheelEventScrollPhase, 2);  // changed
    }
    CGEventSetFlags(e, flags);
    [viewer.eventView scrollWheel:[NSEvent eventWithCGEvent:e]];
    CFRelease(e);
}
static double value(NSString *key) { return viewer.cameraState[key].doubleValue; }
static bool turned(NSDictionary *a) {
    double dot = 0;
    for (NSString *k in @[ @"qx", @"qy", @"qz", @"qw" ]) dot += [a[k] doubleValue] * value(k);
    return fabs(dot) < 0.9999;
}
static bool moved(NSDictionary *a) {
    double d = 0;
    for (NSString *k in @[ @"x", @"y", @"z" ]) d += fabs([a[k] doubleValue] - value(k));
    return d > 0.1;
}
static bool zoomed(NSDictionary *a) { return fabs([a[@"halfHeight"] doubleValue] / value(@"halfHeight") - 1) > 0.001; }

static NSError *load(NSString *path) {
    __block NSError *result = nil;
    __block BOOL done = NO;
    [viewer loadURL:[NSURL fileURLWithPath:path] completion:^(NSError *error) { result = error; done = YES; }];
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:60];
    while (!done && limit.timeIntervalSinceNow > 0) [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
    CHECK(done);
    return result;
}

static NSBitmapImageRep *picture(NSString *saveTo) {
    NSBitmapImageRep *rep = [NSBitmapImageRep imageRepWithData:[viewer snapshot].TIFFRepresentation];
    if (saveTo) [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:saveTo atomically:YES];
    return rep;
}
// How much of the picture differs from the background.
static double coverage(NSBitmapImageRep *r) {
    NSColor *background = [r colorAtX:1 y:1];
    int hits = 0, total = 0;
    for (NSInteger y = 0; y < r.pixelsHigh; y += 7)
        for (NSInteger x = 0; x < r.pixelsWide; x += 7, ++total) {
            NSColor *c = [r colorAtX:x y:y];
            hits += fabs(c.redComponent - background.redComponent) + fabs(c.blueComponent - background.blueComponent) > 0.05;
        }
    return total ? (double)hits / total : 0;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2) return 64;
        NSString *samples = @(argv[1]);
        [NSApplication sharedApplication];
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 600, 400) styleMask:NSWindowStyleMaskTitled
                                               backing:NSBackingStoreBuffered defer:NO];
        viewer = [[DQLViewerView alloc] initWithFrame:NSMakeRect(0, 0, 600, 400)];
        window.contentView = viewer;

        for (NSString *name in @[ @"plate.dxf", @"plate-binary.dxf", @"everything.dxf", @"old.dxf", @"old-binary.dxf", @"body.dxf" ]) {
            CHECK(load([samples stringByAppendingPathComponent:name]) == nil);
            for (int dark = 0; dark < 2; ++dark) {
                viewer.dark = dark;
                double c = coverage(picture([samples stringByAppendingFormat:@"/view-%@-%@.png", name.stringByDeletingPathExtension, dark ? @"dark" : @"light"]));
                printf("%s covers %.1f%% of the view, %s\n", name.UTF8String, c * 100, dark ? "dark" : "light");
                CHECK(c > 0.01 && c < 0.9);
            }
        }

        // A flat drawing stays flat, whatever the user does.
        CHECK(load([samples stringByAppendingPathComponent:@"plate.dxf"]) == nil);
        CHECK(viewer.tool == DQLToolMove);
        NSDictionary *flat = viewer.cameraState;
        drag(80, 30, 0);
        CHECK(!turned(flat) && moved(flat) && !zoomed(flat));
        viewer.tool = DQLToolRotate;
        drag(80, 30, 0);
        CHECK(!turned(flat));
        GestureEvent *twist = [[GestureEvent alloc] init];
        twist.point = NSMakePoint(300, 200);
        twist.amount = 30;
        [viewer.eventView rotateWithEvent:twist];
        CHECK(!turned(flat));

        CHECK(load([samples stringByAppendingPathComponent:@"body.dxf"]) == nil);
        CHECK(viewer.tool == DQLToolRotate);
        NSDictionary *fitted = viewer.cameraState, *s;
        // Nothing moves until the user does something.
        NSBitmapImageRep *before = picture([samples stringByAppendingString:@"/view-still.png"]);
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:3]];
        CHECK([viewer.cameraState isEqual:fitted]);
        NSBitmapImageRep *after = picture([samples stringByAppendingString:@"/view-still.png"]);
        CHECK([before.TIFFRepresentation isEqual:after.TIFFRepresentation]);

        drag(80, 30, 0);
        CHECK(turned(fitted) && !zoomed(fitted));
        picture([samples stringByAppendingString:@"/view-rotated.png"]);

        s = viewer.cameraState, drag(60, 20, NSEventModifierFlagShift);
        CHECK(!turned(s) && moved(s) && !zoomed(s));
        s = viewer.cameraState, drag(0, 40, NSEventModifierFlagOption);
        CHECK(!turned(s) && value(@"halfHeight") < [s[@"halfHeight"] doubleValue]);
        s = viewer.cameraState;
        mouse(NSEventTypeRightMouseDown, 200, 200, 0, 1), mouse(NSEventTypeRightMouseDragged, 240, 230, 0, 1);
        CHECK(!turned(s) && moved(s) && !zoomed(s));

        // Double-click shows everything again.
        mouse(NSEventTypeLeftMouseDown, 300, 200, 0, 2), mouse(NSEventTypeLeftMouseUp, 300, 200, 0, 2);
        CHECK(value(@"magnification") > 0.9 && value(@"magnification") < 3);

        s = viewer.cameraState, scroll(0, 3, false, 0);  // a wheel, rolled away
        CHECK(!turned(s) && value(@"halfHeight") < [s[@"halfHeight"] doubleValue]);
        s = viewer.cameraState, scroll(0, -3, false, 0);
        CHECK(value(@"halfHeight") > [s[@"halfHeight"] doubleValue]);
        s = viewer.cameraState, scroll(25, 10, true, 0);  // two fingers
        CHECK(!turned(s) && moved(s) && !zoomed(s));
        s = viewer.cameraState, scroll(0, 10, true, kCGEventFlagMaskAlternate);
        CHECK(!turned(s) && zoomed(s));

        GestureEvent *g = [[GestureEvent alloc] init];
        g.point = NSMakePoint(350, 220);
        g.amount = 0.3;
        s = viewer.cameraState, [viewer.eventView magnifyWithEvent:g];
        CHECK(!turned(s) && fabs([s[@"halfHeight"] doubleValue] / value(@"halfHeight") - 1.3) < 1e-6);
        g.amount = 15;
        s = viewer.cameraState, [viewer.eventView rotateWithEvent:g];
        CHECK(turned(s) && !zoomed(s));
        [viewer.eventView smartMagnifyWithEvent:g];
        CHECK(value(@"magnification") > 0.9 && value(@"magnification") < 3);

        // The tool changes what a plain drag does.
        viewer.tool = DQLToolMove;
        s = viewer.cameraState, drag(40, 0, 0);
        CHECK(!turned(s) && moved(s));
        viewer.tool = DQLToolZoom;
        s = viewer.cameraState, drag(0, 40, 0);
        CHECK(!turned(s) && zoomed(s));

        // Quick Look keeps the keyboard, and dragging doesn't move the window.
        CHECK(!viewer.eventView.acceptsFirstResponder && !viewer.eventView.mouseDownCanMoveWindow);
        CHECK([viewer.eventView acceptsFirstMouse:nil]);

        [viewer setFrameSize:NSMakeSize(200, 120)];  // a Finder column
        [viewer setFrameSize:NSMakeSize(600, 400)];
        CHECK(load(@"/nonexistent/a.dxf") != nil);
        CHECK(load([samples stringByAppendingPathComponent:@"solid-only.dxf"]) != nil);
        [viewer setFrameSize:NSMakeSize(610, 410)];
        for (NSView *v in viewer.subviews)
            if ([v isKindOfClass:NSVisualEffectView.class]) CHECK(v.hidden);  // no tools on top of the message
    }
    printf(failures ? "%d checks failed\n" : "all checks passed\n", failures);
    return failures != 0;
}
