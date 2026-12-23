// Shows how the viewer draws a file, without a window:
//
//   render-drawing <file> <out.png> [light|dark] [width height] [view]
//
// With "thumbnail" in place of light or dark, it writes the thumbnail.
#import <Cocoa/Cocoa.h>

#import "DQLDrawing.h"
#import "DQLRenderer.h"

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 3) return 64;
        NSString *mode = argc > 3 ? @(argv[3]) : @"light";
        CGSize size = CGSizeMake(argc > 5 ? atof(argv[4]) : 1600, argc > 5 ? atof(argv[5]) : 1200);
        NSError *error = nil;
        NSDate *start = [NSDate date];
        DQLDrawing *drawing = [DQLDrawing drawingWithContentsOfURL:[NSURL fileURLWithPath:@(argv[1])] seconds:30 cancelled:nil error:&error];
        if (!drawing) return printf("%s: %s\n", argv[1], error.localizedDescription.UTF8String), 1;
        DQLModelView v = drawing.view;
        printf("%s: %s, %s, %zu lines, %zu triangles, %.2f s %s\n", argv[1], drawing.sizeDescription.UTF8String,
               drawing.countDescription.UTF8String, v.segmentCount, v.indexCount / 3, -start.timeIntervalSinceNow, v.note);
        CGImageRef image = nil;
        if ([mode isEqual:@"thumbnail"]) {
            image = [drawing newThumbnailWithWidth:(uint32_t)size.width height:(uint32_t)size.height];
        } else {
            id<MTLDevice> device = MTLCreateSystemDefaultDevice();
            DQLRenderer *renderer = [[DQLRenderer alloc] initWithDrawing:drawing device:device];
            renderer.dark = [mode isEqual:@"dark"];
            DQLCamera *camera = dql_camera_new();
            dql_camera_set_model(camera, drawing.handle);
            dql_camera_set_viewport(camera, size.width / 2, size.height / 2);
            if (argc > 6) dql_camera_set_standard_view(camera, (DQLStandardView)atoi(argv[6]));
            DQLCameraState state;
            dql_camera_state(camera, &state);
            image = [renderer newImageWithQueue:[device newCommandQueue] camera:state size:size scale:2];
            dql_camera_free(camera);
        }
        if (!image) return puts("no picture"), 1;
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:image];
        [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:@(argv[2]) atomically:YES];
        CGImageRelease(image);
    }
    return 0;
}
