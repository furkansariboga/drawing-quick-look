#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>

#include "drawing_core.h"

NS_ASSUME_NONNULL_BEGIN

// An immutable drawing from the Rust core.
@interface DQLDrawing : NSObject
@property(nonatomic, readonly) const DQLModel *handle;
@property(nonatomic, readonly) DQLModelView view;
// "40 × 30 mm", in the user's number format.
@property(nonatomic, readonly) NSString *sizeDescription;
@property(nonatomic, readonly) NSString *countDescription;
// What is not shown. Can be empty.
@property(nonatomic, readonly) NSString *note;

// Blocks. Returns nil when `cancelled` returned YES, or with an error. After
// `seconds`, it returns the part of the drawing that is there.
+ (nullable instancetype)drawingWithContentsOfURL:(NSURL *)url
                                          seconds:(NSTimeInterval)seconds
                                        cancelled:(nullable BOOL (^)(void))cancelled
                                            error:(NSError **)error;
// On a light background.
- (nullable CGImageRef)newThumbnailWithWidth:(uint32_t)width height:(uint32_t)height CF_RETURNS_RETAINED;
@end

NS_ASSUME_NONNULL_END
