#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <Carbon/Carbon.h>
#include <unistd.h>

// Only return caller-owned data across the Rust boundary.
int flinx_frontmost(char *bundle, size_t capacity) {
    @autoreleasepool {
        NSRunningApplication *app = NSWorkspace.sharedWorkspace.frontmostApplication;
        if (!app || app.processIdentifier <= 0) return 0;
        if (bundle && ![app.bundleIdentifier getCString:bundle maxLength:capacity
                                             encoding:NSUTF8StringEncoding]) return 0;
        return app.processIdentifier;
    }
}

long flinx_clipboard_change(void) {
    @autoreleasepool {
        return NSPasteboard.generalPasteboard.changeCount;
    }
}

int flinx_can_post(void) {
    return CGPreflightPostEventAccess();
}

int flinx_paste(int pid, long change) {
    if (pid <= 0 || pid == getpid() || !flinx_can_post()) return 0;
    CGEventRef down = CGEventCreateKeyboardEvent(NULL, kVK_ANSI_V, true);
    CGEventRef up = CGEventCreateKeyboardEvent(NULL, kVK_ANSI_V, false);
    int ready = down && up && flinx_frontmost(NULL, 0) == pid &&
                flinx_clipboard_change() == change;
    if (ready) {
        CGEventSetFlags(down, kCGEventFlagMaskCommand);
        CGEventSetFlags(up, kCGEventFlagMaskCommand);
        CGEventPostToPid(pid, down);
        CGEventPostToPid(pid, up);
    }
    if (down) CFRelease(down);
    if (up) CFRelease(up);
    return ready;
}
