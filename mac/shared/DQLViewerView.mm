#import "DQLViewerView.h"

#import <MetalKit/MetalKit.h>
#import <os/log.h>

#import "DQLRenderer.h"

#include <atomic>
#include <cmath>
#include <memory>

@class DQLEventView;

@interface DQLViewerView ()
- (void)rotateBy:(NSPoint)delta;
- (void)beginRotationAt:(NSPoint)point;
- (void)moveBy:(NSPoint)delta;
- (void)zoomBy:(double)factor at:(NSPoint)point;
- (void)rollBy:(double)radians;
- (void)fit;
@end

// Receives all mouse and trackpad events. Points are from the center, y up.
@interface DQLEventView : NSView
@property(nonatomic, weak) DQLViewerView *viewer;
@end

@implementation DQLEventView {
    NSPoint _last, _start;
    BOOL _moved;
    DQLTool _dragTool;
}

// Quick Look moves its window when the background is dragged, and its panel
// isn't always the key window. Both must not get in the way.
- (BOOL)mouseDownCanMoveWindow { return NO; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
// Space, Escape and the arrow keys belong to Quick Look.
- (BOOL)acceptsFirstResponder { return NO; }

- (NSPoint)pointOf:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    return NSMakePoint(p.x - NSMidX(self.bounds), p.y - NSMidY(self.bounds));
}

- (void)beginDrag:(NSEvent *)event tool:(DQLTool)tool {
    _last = _start = [self pointOf:event];
    _moved = NO;
    _dragTool = tool;
    if (tool == DQLToolRotate) [self.viewer beginRotationAt:_start];
}
- (void)continueDrag:(NSEvent *)event {
    NSPoint p = [self pointOf:event];
    NSPoint delta = NSMakePoint(p.x - _last.x, p.y - _last.y);
    if (delta.x == 0 && delta.y == 0) return;
    _last = p;
    _moved = YES;
    switch (_dragTool) {
        case DQLToolRotate: [self.viewer rotateBy:delta]; break;
        case DQLToolMove: [self.viewer moveBy:delta]; break;
        case DQLToolZoom: [self.viewer zoomBy:exp(delta.y * 0.01) at:_start]; break;
    }
}

- (void)mouseDown:(NSEvent *)event {
    NSEventModifierFlags flags = event.modifierFlags;
    DQLTool tool = self.viewer.tool;
    if (flags & (NSEventModifierFlagShift | NSEventModifierFlagControl)) tool = DQLToolMove;
    else if (flags & NSEventModifierFlagOption) tool = DQLToolZoom;
    [self beginDrag:event tool:tool];
}
- (void)mouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)mouseUp:(NSEvent *)event {
    if (event.clickCount == 2 && !_moved) [self.viewer fit];
}
- (void)rightMouseDown:(NSEvent *)event { [self beginDrag:event tool:DQLToolMove]; }
- (void)rightMouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)rightMouseUp:(NSEvent *)event {}
- (void)otherMouseDown:(NSEvent *)event { [self beginDrag:event tool:DQLToolMove]; }
- (void)otherMouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)otherMouseUp:(NSEvent *)event {}

- (void)scrollWheel:(NSEvent *)event {
    // A trackpad (and a Magic Mouse) reports phases, a wheel doesn't.
    BOOL touch = event.phase != NSEventPhaseNone || event.momentumPhase != NSEventPhaseNone;
    double dx = event.scrollingDeltaX, dy = event.scrollingDeltaY;
    if (touch && !(event.modifierFlags & (NSEventModifierFlagOption | NSEventModifierFlagCommand))) {
        [self.viewer moveBy:NSMakePoint(dx, -dy)];
        return;
    }
    double amount = fabs(dy) >= fabs(dx) ? dy : dx;  // Shift swaps the axes
    // Rolling the wheel away enlarges, whatever the scroll direction setting is.
    if (event.isDirectionInvertedFromDevice) amount = -amount;
    double step = event.hasPreciseScrollingDeltas ? 0.01 : 0.12;
    [self.viewer zoomBy:exp(MAX(-0.7, MIN(0.7, amount * step))) at:[self pointOf:event]];
}
- (void)magnifyWithEvent:(NSEvent *)event { [self.viewer zoomBy:MAX(0.2, 1 + event.magnification) at:[self pointOf:event]]; }
- (void)rotateWithEvent:(NSEvent *)event { [self.viewer rollBy:event.rotation * M_PI / 180]; }
- (void)smartMagnifyWithEvent:(NSEvent *)event { [self.viewer fit]; }

- (BOOL)isAccessibilityElement { return YES; }
- (NSAccessibilityRole)accessibilityRole { return NSAccessibilityImageRole; }
- (NSString *)accessibilityLabel { return @"Drawing"; }

@end

// Controls that react to the first click, although Quick Look isn't active.
@interface DQLButton : NSButton
@end
@implementation DQLButton
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)acceptsFirstResponder { return NO; }
@end
@interface DQLSegments : NSSegmentedControl
@end
@implementation DQLSegments
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)acceptsFirstResponder { return NO; }
@end
@interface DQLPopUp : NSPopUpButton
@end
@implementation DQLPopUp
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)acceptsFirstResponder { return NO; }
@end

@interface DQLViewerView () <MTKViewDelegate>
@end

@implementation DQLViewerView {
    MTKView *_canvas;
    id<MTLCommandQueue> _queue;
    DQLRenderer *_renderer;
    DQLEventView *_eventView;
    NSVisualEffectView *_bar;
    DQLSegments *_tools;
    NSTextField *_info, *_note, *_message;
    NSArray<NSView *> *_only3D;
    NSProgressIndicator *_spinner;
    DQLDrawing *_drawing;
    DQLCamera *_camera;
    std::shared_ptr<std::atomic<bool>> _stop;
}

- (instancetype)initWithFrame:(NSRect)frame {
    if ((self = [super initWithFrame:frame])) [self setUp];
    return self;
}
- (instancetype)initWithCoder:(NSCoder *)coder {
    if ((self = [super initWithCoder:coder])) [self setUp];
    return self;
}

- (void)setUp {
    _camera = dql_camera_new();
    NSAutoresizingMaskOptions fill = NSViewWidthSizable | NSViewHeightSizable;

    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    _queue = [device newCommandQueue];
    _canvas = [[MTKView alloc] initWithFrame:self.bounds device:device];
    _canvas.autoresizingMask = fill;
    _canvas.colorPixelFormat = DQLColorFormat;
    _canvas.depthStencilPixelFormat = DQLDepthFormat;
    _canvas.sampleCount = DQLSampleCount;
    _canvas.clearDepth = 1;
    // Draws only after a change.
    _canvas.paused = YES;
    _canvas.enableSetNeedsDisplay = YES;
    _canvas.delegate = self;
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    _canvas.colorspace = space;
    CGColorSpaceRelease(space);
    _canvas.hidden = YES;
    [self addSubview:_canvas];

    _eventView = [[DQLEventView alloc] initWithFrame:self.bounds];
    _eventView.autoresizingMask = fill;
    _eventView.viewer = self;

    _message = [NSTextField wrappingLabelWithString:@""];
    _message.alignment = NSTextAlignmentCenter;
    _message.textColor = NSColor.secondaryLabelColor;
    _message.selectable = NO;
    _spinner = [[NSProgressIndicator alloc] initWithFrame:NSZeroRect];
    _spinner.style = NSProgressIndicatorStyleSpinning;
    _spinner.displayedWhenStopped = NO;
    NSTextField * (^label)(void) = ^{
        NSTextField *t = [NSTextField labelWithString:@""];
        t.font = [NSFont monospacedDigitSystemFontOfSize:11 weight:NSFontWeightRegular];
        t.textColor = NSColor.secondaryLabelColor;
        t.lineBreakMode = NSLineBreakByTruncatingTail;
        [t setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow forOrientation:NSLayoutConstraintOrientationHorizontal];
        return t;
    };
    _info = label();
    _note = label();
    [self setUpBar];

    for (NSView *v in @[ _message, _spinner, _info, _note, _bar ]) {
        v.translatesAutoresizingMaskIntoConstraints = NO;
        [self addSubview:v];
    }
    // Only the bar may take clicks away from the drawing.
    [self addSubview:_eventView positioned:NSWindowBelow relativeTo:_bar];
    [NSLayoutConstraint activateConstraints:@[
        [_message.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_message.centerYAnchor constraintEqualToAnchor:self.centerYAnchor],
        [_message.widthAnchor constraintLessThanOrEqualToAnchor:self.widthAnchor constant:-40],
        [_spinner.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_spinner.centerYAnchor constraintEqualToAnchor:self.centerYAnchor],
        [_info.leadingAnchor constraintEqualToAnchor:self.leadingAnchor constant:12],
        [_info.trailingAnchor constraintLessThanOrEqualToAnchor:self.trailingAnchor constant:-12],
        [_info.topAnchor constraintEqualToAnchor:self.topAnchor constant:10],
        [_note.leadingAnchor constraintEqualToAnchor:_info.leadingAnchor],
        [_note.trailingAnchor constraintLessThanOrEqualToAnchor:self.trailingAnchor constant:-12],
        [_note.topAnchor constraintEqualToAnchor:_info.bottomAnchor constant:3],
        [_bar.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_bar.bottomAnchor constraintEqualToAnchor:self.bottomAnchor constant:-12],
    ]];
    [self updateLayoutForSize];
}

- (void)setUpBar {
    _tools = [DQLSegments segmentedControlWithLabels:@[ @"Rotate", @"Move", @"Zoom" ]
                                        trackingMode:NSSegmentSwitchTrackingSelectOne
                                              target:self
                                              action:@selector(chooseTool:)];
    _tools.selectedSegment = DQLToolRotate;
    _tools.toolTip = @"What dragging does. Shift-drag always moves.";
    [_tools setAccessibilityLabel:@"Drag tool"];
    DQLButton * (^button)(NSString *, NSString *, SEL) = ^(NSString *title, NSString *help, SEL action) {
        DQLButton *b = [DQLButton buttonWithTitle:title target:self action:action];
        b.toolTip = help;
        [b setAccessibilityLabel:help];
        return b;
    };
    DQLPopUp *views = [[DQLPopUp alloc] initWithFrame:NSZeroRect pullsDown:YES];
    [views addItemsWithTitles:@[ @"View", @"Isometric", @"Front", @"Back", @"Left", @"Right", @"Top", @"Bottom" ]];
    views.target = self;
    views.action = @selector(chooseView:);
    views.toolTip = @"Standard views";

    NSStackView *stack = [NSStackView stackViewWithViews:@[
        _tools, button(@"−", @"Zoom out", @selector(zoomOut:)), button(@"+", @"Zoom in", @selector(zoomIn:)),
        button(@"Fit", @"Show the whole drawing", @selector(fitAction:)), views
    ]];
    _only3D = @[ _tools, views ];
    stack.spacing = 6;
    stack.edgeInsets = NSEdgeInsetsMake(6, 8, 6, 8);
    stack.translatesAutoresizingMaskIntoConstraints = NO;
    for (NSControl *c in stack.arrangedSubviews) c.controlSize = NSControlSizeSmall;

    _bar = [[NSVisualEffectView alloc] initWithFrame:NSZeroRect];
    _bar.material = NSVisualEffectMaterialPopover;
    _bar.blendingMode = NSVisualEffectBlendingModeWithinWindow;
    _bar.state = NSVisualEffectStateActive;
    _bar.wantsLayer = YES;
    _bar.layer.cornerRadius = 8;
    _bar.layer.masksToBounds = YES;
    _bar.hidden = YES;
    [_bar addSubview:stack];
    [NSLayoutConstraint activateConstraints:@[
        [stack.leadingAnchor constraintEqualToAnchor:_bar.leadingAnchor], [stack.trailingAnchor constraintEqualToAnchor:_bar.trailingAnchor],
        [stack.topAnchor constraintEqualToAnchor:_bar.topAnchor], [stack.bottomAnchor constraintEqualToAnchor:_bar.bottomAnchor]
    ]];
}

- (void)dealloc {
    if (_stop) *_stop = true;
    dql_camera_free(_camera);
}

#pragma mark Loading

- (BOOL)cancel {
    if (!_stop) return NO;
    *_stop = true;
    _stop = nullptr;
    return YES;
}

- (void)loadURL:(NSURL *)url completion:(void (^)(NSError *))completion {
    [self cancel];
    auto stop = std::make_shared<std::atomic<bool>>(false);
    _stop = stop;
    _message.stringValue = _info.stringValue = _note.stringValue = @"";
    _note.toolTip = nil;
    _drawing = nil;  // also keeps the bar away
    _renderer = nil;
    _canvas.hidden = _bar.hidden = YES;
    [_spinner startAnimation:nil];
    id<MTLDevice> device = _canvas.device;
    __weak DQLViewerView *weakSelf = self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSError *error = nil;
        DQLDrawing *drawing = [DQLDrawing drawingWithContentsOfURL:url seconds:30 cancelled:^{ return (BOOL)stop->load(); } error:&error];
        DQLRenderer *renderer = drawing && device ? [[DQLRenderer alloc] initWithDrawing:drawing device:device] : nil;
        if (drawing && !renderer)
            error = [NSError errorWithDomain:NSCocoaErrorDomain code:NSFeatureUnsupportedError
                                    userInfo:@{NSLocalizedDescriptionKey : device ? @"There is not enough graphics memory for this drawing."
                                                                                  : @"This Mac has no graphics card that supports Metal."}];
        dispatch_async(dispatch_get_main_queue(), ^{
            DQLViewerView *view = weakSelf;
            if (!view || *stop) return;
            view->_stop = nullptr;
            [view->_spinner stopAnimation:nil];
            if (renderer) [view showDrawing:drawing renderer:renderer];
            else view->_message.stringValue = error.localizedDescription;
            if (completion) completion(error);
        });
    });
}

- (void)showDrawing:(DQLDrawing *)drawing renderer:(DQLRenderer *)renderer {
    _drawing = drawing;
    _renderer = renderer;
    _canvas.hidden = _bar.hidden = NO;
    _info.stringValue = [NSString stringWithFormat:@"%@  ·  %@", drawing.sizeDescription, drawing.countDescription];
    _note.stringValue = drawing.note.length ? [@"⚠︎ " stringByAppendingString:drawing.note] : @"";
    self.tool = drawing.view.is3D ? DQLToolRotate : DQLToolMove;
    dql_camera_set_model(_camera, drawing.handle);
    [self updateBackground];
    [self updateLayoutForSize];
#ifdef DQL_SELF_TEST
    [self performSelector:@selector(testEvents) withObject:nil afterDelay:1];
#elif defined(DQL_DIAGNOSTICS)
    for (NSNumber *delay in @[ @1, @3, @6 ]) [self performSelector:@selector(writeTimedDiagnostics) withObject:nil afterDelay:delay.doubleValue];
#endif
}

#pragma mark Drawing

- (void)mtkView:(MTKView *)view drawableSizeWillChange:(CGSize)size {}
- (void)drawInMTKView:(MTKView *)view {
    if (!_renderer || view.drawableSize.width < 1 || view.drawableSize.height < 1) return;
    view.clearColor = [DQLRenderer backgroundForDark:_dark];
    MTLRenderPassDescriptor *pass = view.currentRenderPassDescriptor;
    id<MTLDrawable> drawable = view.currentDrawable;
    if (!pass || !drawable) return;
    DQLCameraState s;
    dql_camera_state(_camera, &s);
    _renderer.dark = _dark;
    [_renderer drawInPass:pass queue:_queue camera:s size:view.drawableSize scale:view.drawableSize.width / view.bounds.size.width present:drawable];
#ifdef DQL_DIAGNOSTICS
    os_log(os_log_create("io.github.furkansariboga.DrawingQuickLook", "preview"), "Drew %d x %d pixels on the screen layer, occluded %d",
           (int)view.drawableSize.width, (int)view.drawableSize.height, !(self.window.occlusionState & NSWindowOcclusionStateVisible));
#endif
}

#pragma mark Camera

- (void)updateCamera {
    if (!_drawing) return;
    _canvas.needsDisplay = YES;
#ifdef DQL_DIAGNOSTICS
    [self recordDiagnostics];
#endif
}

- (void)beginRotationAt:(NSPoint)p {
    if (_drawing) dql_camera_begin_rotation(_camera, _drawing.handle, p.x, p.y);
}
- (void)rotateBy:(NSPoint)d {
    dql_camera_rotate(_camera, d.x, d.y);
    [self updateCamera];
}
- (void)moveBy:(NSPoint)d {
    dql_camera_pan(_camera, d.x, d.y);
    [self updateCamera];
}
- (void)zoomBy:(double)factor at:(NSPoint)p {
    dql_camera_zoom(_camera, factor, p.x, p.y);
    [self updateCamera];
}
- (void)rollBy:(double)radians {
    dql_camera_roll(_camera, radians);
    [self updateCamera];
}
- (void)fit {
    dql_camera_fit(_camera);
    [self updateCamera];
}

- (void)chooseTool:(id)sender { _tool = (DQLTool)_tools.selectedSegment; }
- (void)setTool:(DQLTool)tool {
    _tool = tool;
    _tools.selectedSegment = tool;
}
- (void)zoomIn:(id)sender { [self zoomBy:1.4 at:NSZeroPoint]; }
- (void)zoomOut:(id)sender { [self zoomBy:1 / 1.4 at:NSZeroPoint]; }
- (void)fitAction:(id)sender { [self fit]; }
- (void)chooseView:(NSPopUpButton *)sender {
    if (sender.indexOfSelectedItem < 1) return;
    dql_camera_set_standard_view(_camera, (DQLStandardView)(sender.indexOfSelectedItem - 1));
    [self updateCamera];
}

#pragma mark Appearance

- (void)updateLayoutForSize {
    NSSize size = self.bounds.size;
    dql_camera_set_viewport(_camera, size.width, size.height);
    // In a Finder column there is only room for the drawing.
    for (NSView *v in _only3D) v.hidden = !_drawing.view.is3D || size.width < 420;
    _bar.hidden = !_drawing || size.width < 260 || size.height < 160;
    _info.hidden = _note.hidden = size.height < 160;
    [self updateCamera];
}
- (void)setFrameSize:(NSSize)size {
    [super setFrameSize:size];
    if (_camera) [self updateLayoutForSize];
}
- (void)updateBackground {
    self.dark = [[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]]
        isEqual:NSAppearanceNameDarkAqua];
}
- (void)setDark:(BOOL)dark {
    _dark = dark;
    _canvas.needsDisplay = YES;
}
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    [self updateBackground];
}
- (BOOL)mouseDownCanMoveWindow { return NO; }

#pragma mark Tests

- (NSView *)eventView { return _eventView; }
- (NSDictionary *)cameraState {
    DQLCameraState s;
    dql_camera_state(_camera, &s);
    return @{
        @"qx" : @(s.quaternion[0]), @"qy" : @(s.quaternion[1]), @"qz" : @(s.quaternion[2]), @"qw" : @(s.quaternion[3]),
        @"x" : @(s.eye[0]), @"y" : @(s.eye[1]), @"z" : @(s.eye[2]), @"halfHeight" : @(s.halfHeight), @"magnification" : @(s.magnification)
    };
}
- (NSImage *)snapshot {
    if (!_renderer) return nil;
    DQLCameraState s;
    dql_camera_state(_camera, &s);
    _renderer.dark = _dark;
    NSSize size = self.bounds.size;
    CGImageRef image = [_renderer newImageWithQueue:_queue camera:s size:NSMakeSize(size.width * 2, size.height * 2) scale:2];
    if (!image) return nil;
    NSImage *result = [[NSImage alloc] initWithCGImage:image size:size];
    CGImageRelease(image);
    return result;
}

#ifdef DQL_DIAGNOSTICS
// Only in test builds: writes what the extension shows to the system log, which
// tests/verify_quicklook.py reads.
- (void)recordDiagnostics {
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(writeDiagnostics) object:nil];
    [self performSelector:@selector(writeDiagnostics) withObject:nil afterDelay:0.15];
}
#ifdef DQL_SELF_TEST
// Quick Look forwards no synthetic events to an extension, so the test build
// sends them itself, through its real window and the normal search for the view.
- (void)testEvents {
    static os_log_t log = os_log_create("io.github.furkansariboga.DrawingQuickLook", "diagnostics");
    NSWindow *window = self.window;
    NSPoint center = [self convertPoint:NSMakePoint(NSMidX(self.bounds), NSMidY(self.bounds)) toView:nil];
    void (^mouse)(NSEventType, int, NSEventModifierFlags) = ^(NSEventType type, int i, NSEventModifierFlags flags) {
        [window sendEvent:[NSEvent mouseEventWithType:type location:NSMakePoint(center.x + i * 12, center.y + i * 5) modifierFlags:flags
                                            timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber
                                              context:nil eventNumber:i clickCount:1 pressure:1]];
    };
    void (^drag)(NSEventType, NSEventType, NSEventType, NSEventModifierFlags) = ^(NSEventType down, NSEventType move, NSEventType up, NSEventModifierFlags flags) {
        mouse(down, 0, flags);
        for (int i = 1; i <= 8; ++i) mouse(move, i, flags);
        mouse(up, 8, flags);
    };
    void (^scroll)(bool, int, int) = ^(bool trackpad, int dx, int dy) {
        for (int i = 0; i < 4; ++i) {
            CGEventRef e = CGEventCreateScrollWheelEvent(nullptr, trackpad ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine, 2, dy, dx);
            if (trackpad) {
                CGEventSetIntegerValueField(e, kCGScrollWheelEventIsContinuous, 1);
                CGEventSetIntegerValueField(e, kCGScrollWheelEventScrollPhase, i == 0 ? 1 : i == 3 ? 4 : 2);
            }
            [[window.contentView hitTest:[window.contentView.superview convertPoint:center fromView:nil]] scrollWheel:[NSEvent eventWithCGEvent:e]];
            CFRelease(e);
        }
    };
    NSArray *steps = @[
        @[ _drawing.view.is3D ? @"rotated by a drag" : @"moved by a drag", ^{ drag(NSEventTypeLeftMouseDown, NSEventTypeLeftMouseDragged, NSEventTypeLeftMouseUp, 0); } ],
        @[ @"moved by a right-drag", ^{ drag(NSEventTypeRightMouseDown, NSEventTypeRightMouseDragged, NSEventTypeRightMouseUp, 0); } ],
        @[ @"moved by a shift-drag", ^{ drag(NSEventTypeLeftMouseDown, NSEventTypeLeftMouseDragged, NSEventTypeLeftMouseUp, NSEventModifierFlagShift); } ],
        @[ @"zoomed by a wheel", ^{ scroll(false, 0, 2); } ],
        @[ @"moved by two fingers", ^{ scroll(true, -15, 10); } ]
    ];
    for (NSUInteger i = 0; i < steps.count; ++i)
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(i * 0.6 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            os_log(log, "expect %{public}@", steps[i][0]);
            ((void (^)(void))steps[i][1])();
        });
}
#endif
- (void)writeTimedDiagnostics { [self writeDiagnostics]; }
- (void)writeDiagnostics {
    static int count = 0;
    ++count;
    static os_log_t log = os_log_create("io.github.furkansariboga.DrawingQuickLook", "diagnostics");
    NSData *state = [NSJSONSerialization dataWithJSONObject:self.cameraState options:0 error:nil];
    os_log(log, "state %d %{public}@", count, [[NSString alloc] initWithData:state encoding:NSUTF8StringEncoding]);
    NSImage *full = [self snapshot];
    NSBitmapImageRep *small = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:nullptr pixelsWide:600 pixelsHigh:450 bitsPerSample:8 samplesPerPixel:4
                                                                        hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithBitmapImageRep:small];
    [full drawInRect:NSMakeRect(0, 0, 600, 450)];
    [NSGraphicsContext restoreGraphicsState];
    NSString *text = [[small representationUsingType:NSBitmapImageFileTypeJPEG properties:@{NSImageCompressionFactor : @0.6}] base64EncodedStringWithOptions:0];
    for (NSUInteger i = 0; i * 800 < text.length; ++i)
        os_log(log, "image %d %lu %{public}@", count, (unsigned long)i, [text substringWithRange:NSMakeRange(i * 800, MIN(800ul, text.length - i * 800))]);
}
#endif

@end
