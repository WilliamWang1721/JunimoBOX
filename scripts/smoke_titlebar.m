// Diagnostic object linked only into the disposable hosted smoke executable.
// No event taps, global input, accessibility APIs, or screen capture.
#import <AppKit/AppKit.h>
#import <dispatch/dispatch.h>
#import <math.h>
#import <stdlib.h>
#import <stdio.h>

static NSWindow *target;
static NSString *mode;
static BOOL entered, left, minimized, restored, moved;
static NSRect before;

static void after(double seconds, dispatch_block_t block) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(seconds*NSEC_PER_SEC)),
                   dispatch_get_main_queue(), block);
}

static BOOL fullscreen(void) {
    return (target.styleMask & NSWindowStyleMaskFullScreen) != 0;
}

static void finish(BOOL ok, const char *phase) {
    NSRect frame = target.frame;
    fprintf(stderr, "SMOKE_RESULT %s %s %s frame=%.0f,%.0f %.0fx%.0f mini=%d full=%d entered=%d left=%d minimized=%d restored=%d moved=%d\n",
            mode.UTF8String, ok ? "PASS" : "UNVERIFIED", phase, frame.origin.x, frame.origin.y,
            frame.size.width, frame.size.height, target.isMiniaturized, fullscreen(),
            entered, left, minimized, restored, moved);
    fflush(stderr);
    _Exit(ok ? 0 : 2);
}

static void watch(NSNotificationName name, BOOL *flag) {
    [NSNotificationCenter.defaultCenter addObserverForName:name object:target queue:nil
        usingBlock:^(NSNotification *note) {
            if (note.object == target) {
                *flag = YES;
                fprintf(stderr, "SMOKE_EVENT %s\n", note.name.UTF8String);
            }
        }];
}

// Construct local NSEvents in the content view's coordinate system.
// NSApp delivers them to its own NSWindow using the normal AppKit event queue.
static void post(NSEventType type, CGFloat x, CGFloat y) {
    NSView *view = target.contentView;
    NSPoint p = NSMakePoint(x, view.isFlipped ? y : NSHeight(view.bounds) - y);
    p = [view convertPoint:p toView:nil];
    NSEvent *event = [NSEvent mouseEventWithType:type location:p modifierFlags:0
        timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:target.windowNumber
        context:nil eventNumber:0 clickCount:type == NSEventTypeMouseMoved ? 0 : 1
        pressure:type == NSEventTypeLeftMouseDown ? 1.0 : 0.0];
    [NSApp postEvent:event atStart:NO];
}

static void click(CGFloat x) {
    post(NSEventTypeMouseMoved,x,22);
    after(0.5, ^{ post(NSEventTypeLeftMouseDown,x,22); });
    after(0.7, ^{ post(NSEventTypeLeftMouseUp,x,22); });
}

static void exercise(void) {
    before = target.frame;
    fprintf(stderr, "SMOKE_WINDOW %s frame=%.0f,%.0f %.0fx%.0f\n",mode.UTF8String,
            before.origin.x, before.origin.y, before.size.width, before.size.height);
    if (fullscreen() || target.isMiniaturized ||
        !(target.styleMask & NSWindowStyleMaskFullSizeContentView))
        finish(NO,"not-custom-rest");
    if ([mode isEqualToString:@"minimize"]) {
        watch(NSWindowDidMiniaturizeNotification,&minimized);
        watch(NSWindowDidDeminiaturizeNotification,&restored);
        click(48);
        after(3, ^{
            if (!minimized || !target.isMiniaturized) finish(NO,"minimize");
            // There is no app button to click when minimized; restore our own window.
            [target deminiaturize:nil];
            after(2, ^{finish(restored && !target.isMiniaturized && target.isVisible,"restore");});
        });
    } else if ([mode isEqualToString:@"fullscreen"]) {
        watch(NSWindowDidEnterFullScreenNotification,&entered);
        watch(NSWindowDidExitFullScreenNotification,&left);
        click(72);
        after(4, ^{
            if (!entered || !fullscreen()) finish(NO,"enter");
            click(72);
            after(4, ^{finish(left && !fullscreen() && target.isVisible,"exit");});
        });
    } else if ([mode isEqualToString:@"drag"]) {
        watch(NSWindowDidMoveNotification,&moved);
        post(NSEventTypeMouseMoved,125,22);
        after(0.5, ^{ post(NSEventTypeLeftMouseDown,125,22); });
        after(0.7, ^{ post(NSEventTypeLeftMouseDragged,134,22); });
        after(0.9, ^{ post(NSEventTypeLeftMouseDragged,157,22); });
        after(1.1, ^{ post(NSEventTypeLeftMouseUp,157,22); });
        after(3, ^{
            NSRect now=target.frame;
            finish(moved && now.origin.x-before.origin.x >= 5 &&
                   fabs(now.origin.y-before.origin.y)<4 && NSEqualSizes(now.size,before.size),
                   "synthetic-drag");
        });
    } else finish(NO,"unknown-mode");
}

static void waitForWindow(int remaining) {
    for (NSWindow *win in NSApp.windows) {
        if (win.isVisible && win.contentView && NSWidth(win.contentView.bounds)>=850 &&
            [win.title isEqualToString:@"JunimoBOX"]) {
            target=win;
            after(2, ^{exercise();});
            return;
        }
    }
    if (!remaining) finish(NO,"window-not-found");
    after(0.25, ^{ waitForWindow(remaining-1); });
}

__attribute__((constructor)) static void beginTitlebarSmoke(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        mode=NSProcessInfo.processInfo.environment[@"JUNIMO_LOCAL_CASE"];
        if (mode) waitForWindow(40);
    });
}
