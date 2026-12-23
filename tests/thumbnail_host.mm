// Asks the system for thumbnails, which runs the installed extension:
//
//   thumbnail-host <size> <directory> <file> ...
#import <Cocoa/Cocoa.h>
#import <QuickLookThumbnailing/QuickLookThumbnailing.h>

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 4) return 64;
        __block int open = argc - 3, failures = 0;
        for (int i = 3; i < argc; ++i) {
            NSURL *url = [NSURL fileURLWithPath:@(argv[i])];
            CGFloat side = atof(argv[1]);
            QLThumbnailGenerationRequest *request =
                [[QLThumbnailGenerationRequest alloc] initWithFileAtURL:url size:CGSizeMake(side, side) scale:2
                                                    representationTypes:QLThumbnailGenerationRequestRepresentationTypeThumbnail];
            NSString *out = [@(argv[2]) stringByAppendingFormat:@"/%@.png", url.lastPathComponent];
            [QLThumbnailGenerator.sharedGenerator generateBestRepresentationForRequest:request
                                                                     completionHandler:^(QLThumbnailRepresentation *t, NSError *error) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    printf("%s: %s\n", url.lastPathComponent.UTF8String,
                           t ? NSStringFromSize(t.NSImage.size).UTF8String : error.localizedDescription.UTF8String);
                    if (t) {
                        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:t.CGImage];
                        [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:out atomically:YES];
                    } else {
                        ++failures;
                    }
                    if (--open == 0) exit(failures != 0);
                });
            }];
        }
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:60]];
        puts("no answer");
    }
    return 1;
}
