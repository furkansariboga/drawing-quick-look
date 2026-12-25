#import <Cocoa/Cocoa.h>

NS_ASSUME_NONNULL_BEGIN

typedef NS_ENUM(NSInteger, DQLTool) { DQLToolRotate, DQLToolMove, DQLToolZoom };

// Shows a DXF file, with zoom and move for a mouse and a trackpad. Drawings with
// depth can also be rotated.
@interface DQLViewerView : NSView

// Loads in the background and shows a spinner, or a message if it fails.
// `completion` runs on the main thread, and not at all after a newer load.
- (void)loadURL:(NSURL *)url completion:(nullable void (^)(NSError *_Nullable error))completion;
// YES when a file was still being loaded.
- (BOOL)cancel;

@property(nonatomic) DQLTool tool;
// The colors of the drawing. By default, they follow the appearance of the view.
@property(nonatomic) BOOL dark;

// For tests.
@property(nonatomic, readonly) NSView *eventView;
@property(nonatomic, readonly) NSDictionary<NSString *, NSNumber *> *cameraState;
- (nullable NSImage *)snapshot;

@end

NS_ASSUME_NONNULL_END
