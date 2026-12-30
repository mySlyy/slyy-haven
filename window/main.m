// Slyy Haven's window: sets the daemon up, connects it to the user's Slyy
// server and asks which apps may use it. It runs `havend`, the program next to
// it, for everything that matters and never opens Haven's socket itself.
//
// Built for size: AppKit only, no nib, one object. No ARC: what is made here
// lives until the window closes.
#include <unistd.h>
#import <Cocoa/Cocoa.h>
#ifdef __APPLE__
#import <ServiceManagement/ServiceManagement.h>
#endif

// The tests put a script here.
#ifndef LAUNCHCTL
#define LAUNCHCTL @"/bin/launchctl"
#endif

#define LABEL @"ai.slyy.havend"
#define L(key) [NSBundle.mainBundle localizedStringForKey:key value:nil table:nil]

static const CGFloat WIDTH = 420, MARGIN = 28, INNER = WIDTH - 2 * MARGIN;

typedef NS_ENUM(int, Screen) { Starting, Misplaced, Failed, TurnedOff, Running };

/// Counts from the top.
@interface Page : NSView
@end
@implementation Page
- (BOOL)isFlipped {
    return YES;
}
@end

@interface Haven : NSObject <NSApplicationDelegate> {
    NSWindow *window;
    NSView *page;
    CGFloat y; // where the next view goes, from the top
    Screen screen;
    BOOL setUpTried, connecting;
    int attempts; // to start the daemon, or to reach the server
    // What Haven said last.
    NSDictionary *link, *grants;
    NSString *shown, *details, *problem;
    NSDictionary *failure;
    NSTextField *code;
    // What the user asked for; it goes before the next look.
    NSArray *wish;
    // The program that runs now, and who gets its answer.
    NSTask *task;
    SEL then;
}
@end

@implementation Haven

// ---- Running programs, one after the other ----

- (void)run:(NSString *)program with:(NSArray *)arguments input:(NSString *)input then:(SEL)next {
    task = [NSTask new];
    then = next;
    NSPipe *in = [NSPipe pipe], *out = [NSPipe pipe];
    task.launchPath = program;
    task.arguments = arguments;
    task.standardInput = in;
    task.standardOutput = out;
    task.standardError = out;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(ended:)
        name:NSFileHandleReadToEndOfFileCompletionNotification object:out.fileHandleForReading];
    @try {
        // A few hundred bytes fit the pipe before anybody reads.
        [in.fileHandleForWriting writeData:[input ?: @"" dataUsingEncoding:NSUTF8StringEncoding]];
        [in.fileHandleForWriting closeFile];
        [task launch];
    } @catch (NSException *e) {
        details = [e.reason copy];
        [out.fileHandleForWriting closeFile];
    }
    [out.fileHandleForReading readToEndOfFileInBackgroundAndNotify];
    [self performSelector:@selector(giveUp:) withObject:task afterDelay:60];
}

- (void)giveUp:(NSTask *)late {
    if (late.isRunning) [late terminate];
}

- (void)ended:(NSNotification *)n {
    [NSNotificationCenter.defaultCenter removeObserver:self name:n.name object:n.object];
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(giveUp:) object:task];
    [task release];
    task = nil;
    NSData *data = n.userInfo[NSFileHandleNotificationDataItem];
    [self performSelector:then withObject:data];
}

- (NSString *)havend {
    return [NSBundle.mainBundle.bundlePath stringByAppendingPathComponent:@"Contents/MacOS/havend"];
}

/// One request to the running daemon.
- (void)call:(NSString *)method params:(NSDictionary *)params then:(SEL)next {
    NSData *json = [NSJSONSerialization dataWithJSONObject:params ?: @{} options:0 error:NULL];
    NSString *text = [[[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding] autorelease];
    [self run:self.havend with:@[ @"call", method ] input:text then:next];
}

/// The answer of `havend call`, nil if it is an error: then `failure` has it.
- (NSDictionary *)read:(NSData *)data {
    [failure release];
    failure = nil;
    NSDictionary *v = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
    if ([v isKindOfClass:NSDictionary.class]) {
        if (!v[@"message"]) return v;
        failure = [v retain];
    }
    [details release];
    details = [failure[@"message"] ?: [[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] autorelease] copy];
    return nil;
}

// ---- Setting up ----

- (NSString *)library:(NSString *)name {
    return [[NSHomeDirectory() stringByAppendingPathComponent:@"Library"] stringByAppendingPathComponent:name];
}

- (NSString *)agentPath {
    return [self library:@"LaunchAgents/" LABEL @".plist"];
}

/// Starts at login and again after a crash; launchd owns the socket and starts
/// the daemon when an app needs it. MallocNanoZone=0 saves the idle daemon
/// about 240 KB. A new version is a changed file, so an update restarts it.
- (NSDictionary *)agent:(NSString *)socket {
    NSString *version = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleShortVersionString"] ?: @"";
    return @{
        @"Label" : LABEL,
        @"AssociatedBundleIdentifiers" : @"ai.slyy.haven",
        @"ProgramArguments" : @[ self.havend, @"serve" ],
        @"RunAtLoad" : @YES,
        @"KeepAlive" : @{@"Crashed" : @YES},
        @"ThrottleInterval" : @10,
        @"Sockets" : @{@"Listeners" : @{@"SockPathName" : socket, @"SockPathMode" : @0600}},
        @"StandardErrorPath" : [self library:@"Logs/Slyy Haven/havend.log"],
        @"EnvironmentVariables" : @{@"MallocNanoZone" : @"0", @"HAVEN_VERSION" : version},
    };
}

- (void)start {
    // It must stay where it is: not on the disk image, and not in Downloads,
    // where macOS runs a copy.
    NSString *folder = NSBundle.mainBundle.bundlePath.stringByDeletingLastPathComponent;
    NSString *own = [NSHomeDirectory() stringByAppendingPathComponent:@"Applications"];
    if (![folder hasPrefix:@"/Applications"] && ![folder isEqual:own]) return [self show:Misplaced];
    [self show:Starting];
    [self run:self.havend with:@[ @"socket" ] input:nil then:@selector(gotSocket:)];
}

- (void)gotSocket:(NSData *)data {
    NSString *socket = [[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] autorelease];
    if (![socket hasPrefix:@"/"]) {
        [self read:data];
        return [self show:Failed];
    }
    NSDictionary *agent = [self agent:[socket stringByTrimmingCharactersInSet:NSCharacterSet.newlineCharacterSet]];
    if (!setUpTried && [agent isEqual:[NSDictionary dictionaryWithContentsOfFile:self.agentPath]])
        return [self look];
    setUpTried = YES;
    attempts = 0;
    NSFileManager *files = NSFileManager.defaultManager;
    for (NSString *folder in @[ @"LaunchAgents", @"Logs/Slyy Haven" ])
        [files createDirectoryAtPath:[self library:folder] withIntermediateDirectories:YES attributes:nil error:NULL];
    if (![agent writeToFile:self.agentPath atomically:YES]) return [self show:Failed];
    [self run:LAUNCHCTL with:@[ @"bootout", [self domain:@"/" LABEL] ] input:nil then:@selector(load:)];
}

- (NSString *)domain:(NSString *)rest {
    return [NSString stringWithFormat:@"gui/%u%@", getuid(), rest];
}

- (void)load:(id)ignored {
    [self run:LAUNCHCTL with:@[ @"bootstrap", [self domain:@""], self.agentPath ] input:nil then:@selector(loaded:)];
}

/// The old daemon may need a moment to go; until then loading fails.
- (void)loaded:(NSData *)data {
    [self call:@"link/status" params:nil then:@selector(started:)];
}

- (void)started:(NSData *)data {
    if ([self read:data][@"state"]) return [self gotLink:data];
    if (++attempts < 40) {
        SEL next = attempts % 4 ? @selector(loaded:) : @selector(load:);
        [self performSelector:next withObject:nil afterDelay:0.25];
    } else {
        [self show:[self turnedOff] ? TurnedOff : Failed];
    }
}

/// The user switched the background item off in the system's settings.
- (BOOL)turnedOff {
#ifdef __APPLE__
    NSURL *url = [NSURL fileURLWithPath:self.agentPath];
    return [SMAppService statusForLegacyURL:url] == SMAppServiceStatusRequiresApproval;
#else
    return NO;
#endif
}

// ---- What Haven is doing ----

- (void)look {
    [self call:@"link/status" params:nil then:@selector(gotLink:)];
}

- (void)gotLink:(NSData *)data {
    NSDictionary *v = [self read:data];
    if (!v[@"state"]) {
        // Once: it may only have been stopped.
        if (!setUpTried) return [self run:self.havend with:@[ @"socket" ] input:nil then:@selector(again:)];
        [self show:[self turnedOff] ? TurnedOff : Failed];
        return [self later];
    }
    setUpTried = NO;
    [link release];
    link = [v retain];
    attempts = [v[@"state"] isEqual:@"connecting"] ? attempts + 1 : 0;
    [self call:@"grants/list" params:nil then:@selector(gotGrants:)];
}

- (void)again:(NSData *)data {
    setUpTried = YES;
    [self gotSocket:data];
}

- (void)gotGrants:(NSData *)data {
    [grants release];
    grants = [[self read:data] retain];
    [self show:Running];
    [self later];
}

- (void)later {
    if (!wish) return [self performSelector:@selector(look) withObject:nil afterDelay:1.5];
    NSArray *w = [wish autorelease];
    wish = nil;
    [self call:w[0] params:w[1] then:NSSelectorFromString(w[2])];
}

- (void)act:(NSString *)method params:(NSDictionary *)params then:(SEL)next {
    [wish release];
    wish = [@[ method, params, NSStringFromSelector(next) ] retain];
    if (task) return; // a look, which ends in `later`
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(look) object:nil];
    [self later];
}

- (void)acted:(NSData *)data {
    if (![self read:data])
        [self ask:L(@"That did not work") text:L(@"Haven could not make the change. Try again in a moment.") button:nil];
    [self look];
}

- (NSString *)host {
    return [NSURL URLWithString:link[@"url"] ?: @""].host ?: @"";
}

// ---- What the user does ----

- (void)connect:(id)sender {
    if (connecting || !code.stringValue.length) return;
    connecting = YES;
    [self say:nil];
    [self act:@"link/pair" params:@{@"code" : code.stringValue} then:@selector(paired:)];
}

- (void)paired:(NSData *)data {
    connecting = NO;
    if ([self read:data]) {
        code.stringValue = @""; // it is used up
    } else {
        NSString *hint = failure[@"data"][@"hint"];
        [self say:[hint isEqual:@"CODE"] ? L(@"This pairing code is not complete or has a typing error. Check it and try again.")
            : [hint isEqual:@"REFUSED"] ? L(@"The server did not accept this code. A code works only once and only for a few minutes. Ask for a new one.")
            : [hint isEqual:@"KEY"] ? L(@"The server that answered is not the one this code was made for, so Haven did not connect. Send the details to the person who runs the server.")
            : [hint isEqual:@"UNREACHABLE"] ? L(@"Haven cannot reach the server. Check your internet connection. If you use a VPN for work, turn it on. If the server is in your own network, turn on Slyy Haven in System Settings under Privacy & Security, Local Network.")
            : L(@"Haven could not connect. Try again. If it keeps failing, send the details to the person who runs the server.")];
    }
    [self look];
}

- (void)say:(NSString *)text {
    [problem release];
    problem = [text retain];
    [self show:screen];
}

- (void)decide:(NSButton *)sender {
    NSString *request = grants[@"pending"][0][@"request_id"];
    [self act:@"grants/decide" params:@{@"request_id" : request, @"allow" : sender.tag ? @YES : @NO} then:@selector(acted:)];
}

- (void)forget:(NSButton *)sender {
    [self act:@"grants/revoke" params:@{@"app" : grants[@"apps"][sender.tag][@"app"]} then:@selector(acted:)];
}

- (void)copyDetails:(id)sender {
    [NSPasteboard.generalPasteboard clearContents];
    [NSPasteboard.generalPasteboard setString:details ?: @"" forType:NSPasteboardTypeString];
}

- (void)openApplications:(id)sender {
    [NSWorkspace.sharedWorkspace openURL:[NSURL fileURLWithPath:@"/Applications"]];
}

- (void)openLoginItems:(id)sender {
#ifdef __APPLE__
    [SMAppService openSystemSettingsLoginItems];
#endif
}

- (void)retry:(id)sender {
    [NSObject cancelPreviousPerformRequestsWithTarget:self];
    setUpTried = YES;
    if (!task) [self start];
}

- (void)disconnect:(id)sender {
    if ([self ask:L(@"Disconnect this Mac?") text:L(@"Apps can no longer use your Slyy server. To connect again, you need a new pairing code.") button:L(@"Disconnect")])
        [self act:@"link/unpair" params:@{} then:@selector(acted:)];
}

- (void)uninstall:(id)sender {
    if ([self ask:L(@"Uninstall Slyy Haven?") text:L(@"This disconnects the Mac, removes Haven with all its settings and permissions, and moves the app to the Trash. Your server lists this Mac until the person who runs it removes it there.") button:L(@"Uninstall")])
        [self act:@"link/unpair" params:@{} then:@selector(unload:)];
}

- (void)unload:(NSData *)data {
    // no answer at all is also a Mac that stays connected
    if (![self read:data] && !failure) failure = [@{} retain];
    [self run:LAUNCHCTL with:@[ @"bootout", [self domain:@"/" LABEL] ] input:nil then:@selector(remove:)];
}

- (void)remove:(NSData *)ignored {
    NSFileManager *files = NSFileManager.defaultManager;
    for (NSString *path in @[ @"LaunchAgents/" LABEL @".plist", @"Application Support/Slyy Haven", @"Logs/Slyy Haven" ])
        [files removeItemAtPath:[self library:path] error:NULL];
    NSMutableArray *left = [NSMutableArray array];
    if (failure) [left addObject:L(@"Haven could not disconnect the Mac. Ask the person who runs your Slyy server to remove it there.")];
    if (![files trashItemAtURL:NSBundle.mainBundle.bundleURL resultingItemURL:NULL error:NULL])
        [left addObject:L(@"Move Slyy Haven from the Applications folder to the Trash yourself.")];
    if (left.count) [self ask:L(@"Slyy Haven is uninstalled") text:[left componentsJoinedByString:@"\n\n"] button:nil];
    [NSApp terminate:nil];
}

/// True if the user chose `button`. Without one it only tells.
- (BOOL)ask:(NSString *)title text:(NSString *)text button:(NSString *)button {
    NSAlert *alert = [[NSAlert new] autorelease];
    alert.messageText = title;
    alert.informativeText = text;
    [alert addButtonWithTitle:button ?: L(@"OK")];
    if (button) [alert addButtonWithTitle:L(@"Cancel")];
    return [alert runModal] == NSAlertFirstButtonReturn;
}

// ---- The page ----

- (void)add:(NSView *)view x:(CGFloat)x size:(NSSize)size {
    view.frame = NSMakeRect(x, y, size.width, size.height);
    [page addSubview:view];
}

- (NSTextField *)text:(NSString *)text font:(NSFont *)font color:(NSColor *)color x:(CGFloat)x width:(CGFloat)width {
    NSTextField *t = [[NSTextField new] autorelease];
    t.stringValue = text;
    t.font = font;
    t.textColor = color;
    t.editable = t.bezeled = t.drawsBackground = NO;
    [t.cell setWraps:YES];
    [self add:t x:x size:NSMakeSize(width, ceil([t.cell cellSizeForBounds:NSMakeRect(0, 0, width, 9999)].height))];
    return t;
}

- (void)title:(NSString *)text {
    y += [self text:text font:[NSFont boldSystemFontOfSize:17] color:NSColor.labelColor x:MARGIN width:INNER].frame.size.height + 8;
}

- (void)body:(NSString *)text {
    y += [self text:text font:[NSFont systemFontOfSize:13] color:NSColor.labelColor x:MARGIN width:INNER].frame.size.height + 10;
}

- (void)note:(NSString *)text {
    y += [self text:text font:[NSFont systemFontOfSize:11] color:NSColor.secondaryLabelColor x:MARGIN width:INNER].frame.size.height + 10;
}

/// A button whose right edge is at `right`; returns its left edge.
- (CGFloat)button:(NSString *)title action:(SEL)action tag:(NSInteger)tag key:(NSString *)key right:(CGFloat)right {
    NSButton *b = [[NSButton new] autorelease];
    b.title = title;
    b.bezelStyle = NSBezelStyleRounded;
    b.target = self;
    b.action = action;
    b.tag = tag;
    b.keyEquivalent = key;
    b.enabled = !connecting;
    [b sizeToFit];
    CGFloat width = b.frame.size.width + 8;
    [self add:b x:right - width size:NSMakeSize(width, b.frame.size.height)];
    return right - width - 8;
}

/// Finder's name and icon for an app Haven has verified; otherwise the name it
/// gives itself, which proves nothing.
- (NSString *)nameOf:(NSDictionary *)app icon:(NSImage **)icon {
    NSArray *key = [app[@"app"] componentsSeparatedByString:@"/"];
    NSString *path = nil;
    if ([key[0] hasPrefix:@"team:"] && key.count == 2)
        path = [NSWorkspace.sharedWorkspace URLForApplicationWithBundleIdentifier:key[1]].path;
    if (!path) return app[@"name"];
    if (icon) *icon = [NSWorkspace.sharedWorkspace iconForFile:path];
    return [NSFileManager.defaultManager displayNameAtPath:path].stringByDeletingPathExtension;
}

- (void)connectPage:(NSString *)state {
    NSString *host = self.host;
    if ([state isEqual:@"revoked"]) {
        [self title:L(@"This Mac is no longer connected")];
        [self body:L(@"Your Slyy server has removed this Mac. To connect it again, ask the person who runs the server for a new pairing code.")];
    } else if ([state isEqual:@"repair_needed"]) {
        [self title:L(@"Connect this Mac again")];
        // Paired by name, with an earlier version? An IPv6 address has letters too.
        BOOL named = [host rangeOfCharacterFromSet:NSCharacterSet.letterCharacterSet].length && ![host rangeOfString:@":"].length;
        [self body:[NSString stringWithFormat:named ? L(@"This version of Haven needs the address of your Slyy server, and this Mac was connected by the name %@. Ask the person who runs the server for a new pairing code.") : L(@"Haven cannot confirm that %@ is the server you connected to, so it has stopped the connection. Ask the person who runs the server whether this is expected, and for a new pairing code."), host]];
    } else {
        [self title:L(@"Connect to your Slyy server")];
        [self body:L(@"Ask the person who runs your Slyy server for a pairing code. It works once and only for a few minutes.")];
    }
    NSString *typed = [[code.stringValue copy] autorelease] ?: @"";
    [code release];
    code = [NSTextField new];
    code.stringValue = typed;
    code.font = [NSFont userFixedPitchFontOfSize:13];
    code.placeholderString = L(@"Pairing code");
    code.enabled = !connecting;
    [code.cell setScrollable:YES];
    y += 4;
    [self add:code x:MARGIN size:NSMakeSize(INNER, 26)];
    y += 36;
    if (problem) [self body:problem];
    CGFloat x = [self button:connecting ? L(@"Connecting…") : L(@"Connect") action:@selector(connect:) tag:0 key:@"\r" right:WIDTH - MARGIN];
    if (problem && ![failure[@"data"][@"hint"] isEqual:@"CODE"]) [self button:L(@"Copy Details") action:@selector(copyDetails:) tag:0 key:@"" right:x];
    y += 32;
    [window makeFirstResponder:code];
}

- (void)requestPage:(NSDictionary *)request {
    [self title:[NSString stringWithFormat:L(@"Allow “%@” to use your Slyy server?"), [self nameOf:request icon:NULL]]];
    [self note:[request[@"app"] hasPrefix:@"team:"] ? L(@"Verified Slyy app") : [NSString stringWithFormat:L(@"Not a verified app (%@)"), request[@"app"]]];
    if ([request[@"ask"][@"classes"] count])
        [self body:[NSString stringWithFormat:L(@"It can send what you are working on to %@ to get AI answers."), self.host]];
    if ([request[@"ask"][@"agent"] boolValue])
        [self body:L(@"The assistant on the server can search and read content in this app to do your tasks.")];
    [self body:L(@"The server may pass it on to an AI service on the internet. The person who runs the server chooses which one.")];
    y += 4;
    // Return does nothing here: it must not give access by accident.
    CGFloat x = [self button:L(@"Allow") action:@selector(decide:) tag:1 key:@"" right:WIDTH - MARGIN];
    [self button:L(@"Don’t Allow") action:@selector(decide:) tag:0 key:@"\e" right:x];
    y += 32;
}

- (void)overview:(NSString *)state {
    BOOL connected = [state isEqual:@"connected"], struggles = !connected && attempts > 6;
    [self title:connected ? L(@"Connected") : struggles ? L(@"Not connected") : L(@"Connecting…")];
    [self note:self.host];
    if (struggles) [self body:L(@"Haven keeps trying. Check your internet connection. If you use a VPN for work, turn it on.")];
    NSInteger i = 0;
    for (NSDictionary *app in grants[@"apps"]) {
        BOOL allowed = [app[@"classes"] count] || [app[@"agent"] boolValue];
        NSImage *icon = nil;
        NSString *name = [self nameOf:app icon:&icon];
        CGFloat x = [self button:allowed ? L(@"Remove Permission") : L(@"Let It Ask Again") action:@selector(forget:) tag:i++ key:@"" right:WIDTH - MARGIN];
        NSImageView *image = [[NSImageView new] autorelease];
        image.image = icon;
        [self add:image x:MARGIN size:NSMakeSize(28, 28)];
        [self text:name font:[NSFont systemFontOfSize:13] color:NSColor.labelColor x:MARGIN + 36 width:x - MARGIN - 36];
        y += 16;
        [self text:allowed ? L(@"Allowed") : L(@"Not allowed") font:[NSFont systemFontOfSize:11] color:NSColor.secondaryLabelColor x:MARGIN + 36 width:x - MARGIN - 36];
        y += 24;
    }
    if (!i) [self body:L(@"No apps yet. Open Slyy Mailr and use one of its AI features. Haven then asks you here.")];
    [self note:L(@"Haven keeps working when you close this window. To disconnect or uninstall it, use the Slyy Haven menu at the top of the screen.")];
}

/// Draws the page again if there is something new on it.
- (void)show:(Screen)now {
    screen = now;
    NSString *state = link[@"state"] ?: @"";
    NSString *next = [NSString stringWithFormat:@"%d %@ %@ %@ %d %d %@", now, state, self.host, problem, connecting, attempts > 6, grants];
    if ([next isEqual:shown]) return;
    [shown release];
    shown = [next retain];

    [[[page.subviews copy] autorelease] makeObjectsPerformSelector:@selector(removeFromSuperview)];
    y = 24;
    NSArray *pending = grants[@"pending"];
    if (now == Starting) {
        [self title:L(@"Setting up Haven…")];
    } else if (now == Misplaced) {
        [self title:L(@"Move Slyy Haven to Applications")];
        [self body:L(@"Drag Slyy Haven into your Applications folder, then open it from there.")];
        [self button:L(@"Open Applications Folder") action:@selector(openApplications:) tag:0 key:@"\r" right:WIDTH - MARGIN];
        y += 32;
    } else if (now == Failed) {
        [self title:L(@"Haven could not start")];
        [self body:L(@"Try again. If it still does not work, restart your Mac and open Slyy Haven once more.")];
        CGFloat x = [self button:L(@"Try Again") action:@selector(retry:) tag:0 key:@"\r" right:WIDTH - MARGIN];
        [self button:L(@"Copy Details") action:@selector(copyDetails:) tag:0 key:@"" right:x];
        y += 32;
    } else if (now == TurnedOff) {
        [self title:L(@"Haven is turned off")];
        [self body:L(@"Turn it on again in the Login Items settings. Slyy Haven is in the list of apps that may work in the background.")];
        [self button:L(@"Open Login Items Settings") action:@selector(openLoginItems:) tag:0 key:@"\r" right:WIDTH - MARGIN];
        y += 32;
    } else if ([@[ @"unpaired", @"revoked", @"repair_needed" ] containsObject:state]) {
        [self connectPage:state];
    } else if (pending.count) {
        [self requestPage:pending[0]];
    } else {
        [self overview:state];
    }

    // The window grows and shrinks at its lower edge.
    NSRect old = window.frame, frame = [window frameRectForContentRect:NSMakeRect(0, 0, WIDTH, y + 14)];
    frame.origin = NSMakePoint(old.origin.x, NSMaxY(old) - frame.size.height);
    [window setFrame:frame display:YES];
    NSAccessibilityPostNotification(window, NSAccessibilityLayoutChangedNotification);
}

// ---- The app ----

- (BOOL)validateMenuItem:(NSMenuItem *)item {
    return item.action != @selector(disconnect:) || (screen == Running && ![link[@"state"] isEqual:@"unpaired"]);
}

- (NSMenu *)menu:(NSString *)title in:(NSMenu *)bar items:(NSArray *)items {
    NSMenu *menu = [[[NSMenu alloc] initWithTitle:title] autorelease];
    for (NSArray *i in items) {
        if (!i.count) [menu addItem:NSMenuItem.separatorItem];
        else [menu addItemWithTitle:L(i[0]) action:NSSelectorFromString(i[1]) keyEquivalent:i[2]];
    }
    [bar addItemWithTitle:title action:NULL keyEquivalent:@""].submenu = menu;
    return menu;
}

- (void)applicationDidFinishLaunching:(NSNotification *)n {
    NSMenu *bar = [NSMenu new];
    [self menu:@"Slyy Haven" in:bar items:@[
        @[ @"About Slyy Haven", @"orderFrontStandardAboutPanel:", @"" ], @[],
        @[ @"Disconnect This Mac…", @"disconnect:", @"" ], @[ @"Uninstall Slyy Haven…", @"uninstall:", @"" ], @[],
        @[ @"Hide Slyy Haven", @"hide:", @"h" ], @[ @"Quit Slyy Haven", @"terminate:", @"q" ] ]];
    [self menu:L(@"Edit") in:bar items:@[
        @[ @"Undo", @"undo:", @"z" ], @[ @"Cut", @"cut:", @"x" ], @[ @"Copy", @"copy:", @"c" ],
        @[ @"Paste", @"paste:", @"v" ], @[ @"Select All", @"selectAll:", @"a" ] ]];
    [self menu:L(@"Window") in:bar items:@[
        @[ @"Minimize", @"performMiniaturize:", @"m" ], @[ @"Close", @"performClose:", @"w" ] ]];
    NSApp.mainMenu = bar;

    window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, WIDTH, 200)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    window.title = @"Slyy Haven";
    page = [Page new];
    window.contentView = page;
    [self start];
    [window center];
    [window makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
}

/// The daemon does the work; the app is only there while its window is open.
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app {
    return YES;
}

@end

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        [NSApp setDelegate:[Haven new]];
        [NSApp run];
    }
    return 0;
}
