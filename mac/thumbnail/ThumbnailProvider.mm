#import <AppKit/AppKit.h>
#import <QuickLookThumbnailing/QuickLookThumbnailing.h>

#import "DQLDrawing.h"

// Named in Info.plist.
@interface ThumbnailProvider : QLThumbnailProvider
@end

// Finder asks for many thumbnails at once. Huge files keep their plain icon.
static const unsigned long long kMaxFileSize = 150000000;
static const NSTimeInterval kMaxSeconds = 10;

@implementation ThumbnailProvider

- (void)provideThumbnailForFileRequest:(QLFileThumbnailRequest *)request
                     completionHandler:(void (^)(QLThumbnailReply *, NSError *))handler {
    NSNumber *fileSize = nil;
    [request.fileURL getResourceValue:&fileSize forKey:NSURLFileSizeKey error:nil];
    if (fileSize.unsignedLongLongValue > kMaxFileSize) {
        handler(nil, [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadTooLargeError userInfo:nil]);
        return;
    }
    NSError *error = nil;
    DQLDrawing *drawing = [DQLDrawing drawingWithContentsOfURL:request.fileURL seconds:kMaxSeconds cancelled:nil error:&error];
    // A sheet of paper in the shape of the drawing, but not too narrow.
    CGSize largest = request.maximumSize;
    DQLModelView v = drawing.view;
    double shape = !drawing || v.is3D || !(v.size[0] > 0 && v.size[1] > 0) ? 1 : fmin(fmax(v.size[0] / v.size[1], 0.6), 1.7);
    CGFloat height = fmin(largest.height, largest.width / shape);
    CGSize size = CGSizeMake(fmax(1, floor(height * shape)), fmax(1, floor(height)));
    CGFloat scale = fmin(request.scale, 2048 / fmax(size.width, size.height));
    CGImageRef image = [drawing newThumbnailWithWidth:(uint32_t)fmax(1, size.width * scale) height:(uint32_t)fmax(1, size.height * scale)];
    if (!image) {
        handler(nil, error ?: [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadUnknownError userInfo:nil]);
        return;
    }
    id owned = CFBridgingRelease(image);
    handler([QLThumbnailReply replyWithContextSize:size
                                      drawingBlock:^BOOL(CGContextRef context) {
                                          // The context is in pixels, not in points, on some systems.
                                          CGContextDrawImage(context, CGContextGetClipBoundingBox(context), (__bridge CGImageRef)owned);
                                          return YES;
                                      }],
            nil);
}

@end
