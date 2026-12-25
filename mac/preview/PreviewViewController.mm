#import <Cocoa/Cocoa.h>
#import <Quartz/Quartz.h>
#import <os/log.h>

#import "DQLViewerView.h"

// Named in Info.plist.
@interface PreviewViewController : NSViewController <QLPreviewingController>
@end

@implementation PreviewViewController {
    void (^_load)(void);  // starts to load the file
    BOOL _isInterrupted;
}

- (void)loadView {
    self.view = [[DQLViewerView alloc] initWithFrame:NSMakeRect(0, 0, 900, 640)];
    self.preferredContentSize = NSMakeSize(900, 640);
}

- (void)preparePreviewOfFileAtURL:(NSURL *)url completionHandler:(void (^)(NSError *))handler {
    os_log_t log = os_log_create("io.github.furkansariboga.DrawingQuickLook", "preview");
    os_log(log, "Preparing a preview (.%{public}@)", url.pathExtension.lowercaseString);
    // Quick Look shows nothing until the handler runs. Wait a moment, so that
    // small files appear at once, but then let the spinner be seen.
    __block void (^pending)(NSError *) = handler;
    void (^ready)(void) = ^{
        if (pending) pending(nil);
        pending = nil;
    };
    __weak DQLViewerView *weakView = (DQLViewerView *)self.view;
    _load = ^{
        [weakView loadURL:url
               completion:^(NSError *error) {
                   // The view shows the message itself.
                   if (error) os_log_error(log, "The file can't be shown: %{public}@", error.localizedDescription);
                   else os_log(log, "Showing the drawing");
                   ready();
               }];
    };
    _isInterrupted = NO;
    _load();
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC * 4 / 10), dispatch_get_main_queue(), ready);
}

- (void)viewWillAppear {
    [super viewWillAppear];
    if (_isInterrupted) _load();
    _isInterrupted = NO;
}

- (void)viewDidDisappear {
    [super viewDidDisappear];
    if ([(DQLViewerView *)self.view cancel]) _isInterrupted = YES;
}

@end
