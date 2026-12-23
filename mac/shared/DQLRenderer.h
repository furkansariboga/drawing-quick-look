#import <Metal/Metal.h>

#import "DQLDrawing.h"

NS_ASSUME_NONNULL_BEGIN

extern const MTLPixelFormat DQLColorFormat, DQLDepthFormat;
extern const NSUInteger DQLSampleCount;

// Draws a drawing with Metal.
@interface DQLRenderer : NSObject
@property(nonatomic) BOOL dark;

// Can be called on any thread. Returns nil when the graphics memory is full.
- (nullable instancetype)initWithDrawing:(DQLDrawing *)drawing device:(id<MTLDevice>)device;
// `size` in pixels, `scale` in pixels per point.
- (void)drawInPass:(MTLRenderPassDescriptor *)pass
             queue:(id<MTLCommandQueue>)queue
            camera:(const DQLCameraState &)camera
              size:(CGSize)size
             scale:(CGFloat)scale
           present:(nullable id<MTLDrawable>)drawable;
- (nullable CGImageRef)newImageWithQueue:(id<MTLCommandQueue>)queue
                                  camera:(const DQLCameraState &)camera
                                    size:(CGSize)size
                                   scale:(CGFloat)scale CF_RETURNS_RETAINED;
+ (MTLClearColor)backgroundForDark:(BOOL)dark;
@end

NS_ASSUME_NONNULL_END
