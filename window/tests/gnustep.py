#!/usr/bin/env python3
"""Turn main.m into what clang takes for GNUstep on Debian, whose Objective-C
runtime has no subscripts: `a[b]` becomes `[a at:b]`. It adds the few calls
that GNUstep lacks, writes what is on the page to /tmp/window.log and takes menu
commands and keys from /tmp/window.do. For the tests only."""
import re, sys

HEAD = '''
#define NSBezelStyleRounded NSRoundedBezelStyle
@interface NSPasteboard (Clear)
- (NSInteger)clearContents;
@end
@implementation NSPasteboard (Clear)
- (NSInteger)clearContents { return [self declareTypes:@[] owner:nil]; }
@end
@interface NSTextField (Hint)
@property(copy) NSString *placeholderString;
@end
@implementation NSTextField (Hint)
- (NSString *)placeholderString { return nil; }
- (void)setPlaceholderString:(NSString *)s {}
@end
@interface NSWorkspace (Find)
- (NSURL *)URLForApplicationWithBundleIdentifier:(NSString *)name;
@end
@implementation NSWorkspace (Find)
- (NSURL *)URLForApplicationWithBundleIdentifier:(NSString *)name { return nil; }
@end
@interface NSApplication (Policy)
- (BOOL)setActivationPolicy:(NSInteger)policy;
@end
@implementation NSApplication (Policy)
- (BOOL)setActivationPolicy:(NSInteger)policy { return YES; }
@end
@interface NSFileManager (Trash)
- (BOOL)trashItemAtURL:(NSURL *)url resultingItemURL:(NSURL **)to error:(NSError **)error;
@end
@implementation NSFileManager (Trash)
- (BOOL)trashItemAtURL:(NSURL *)url resultingItemURL:(NSURL **)to error:(NSError **)error {
    return [self moveItemAtPath:url.path toPath:@"/tmp/trashed" error:error];
}
@end
@interface NSObject (At)
- (id)at:(id)i;
@end
@implementation NSObject (At)
- (id)at:(id)i {
    if ([self isKindOfClass:NSDictionary.class]) return [(NSDictionary *)self objectForKey:i];
    return [(NSArray *)self objectAtIndex:[i integerValue]];
}
@end
static NSSize wrapped(NSTextField *t, CGFloat width) {
    return [t.stringValue boundingRectWithSize:NSMakeSize(width - 6, 9999) options:NSStringDrawingUsesLineFragmentOrigin
        attributes:@{NSFontAttributeName : t.font}].size;
}
static void note(NSString *text, NSRect r, BOOL on) {
    FILE *f = fopen("/tmp/window.log", "a");
    if (!text) fprintf(f, "PAGE\\n");
    else {
        NSData *d = [NSJSONSerialization dataWithJSONObject:@[ text, @((int)r.origin.x), @((int)r.origin.y),
            @((int)r.size.width), @((int)r.size.height), [NSNumber numberWithBool:on] ] options:0 error:NULL];
        fprintf(f, "%.*s\\n", (int)d.length, (const char *)d.bytes);
    }
    fclose(f);
}
'''

# Where main.m says what it draws.
NOTES = [
    ('    alert.informativeText = text;\n', '    note([@"ASK " stringByAppendingString:text], NSZeroRect, YES);\n'),
    ('    [page addSubview:view];\n', '''    if ([view isKindOfClass:NSControl.class] && ![view isKindOfClass:NSImageView.class]) {
        BOOL typed = view == code, button = [view isKindOfClass:NSButton.class];
        note(typed ? [@"<code>" stringByAppendingString:code.stringValue] : button ? [(NSButton *)view title] : [(NSControl *)view stringValue], view.frame, [(NSControl *)view isEnabled]);
    }
'''),
    ('    y = 24;\n', '    note(nil, NSZeroRect, NO);\n'),
    ('    [self start];\n    [window center];\n', '    [NSTimer scheduledTimerWithTimeInterval:0.2 target:self selector:@selector(menuCommand:) userInfo:nil repeats:YES];\n    [[NSRunLoop currentRunLoop] addTimer:[NSTimer timerWithTimeInterval:0.2 target:self selector:@selector(menuCommand:) userInfo:nil repeats:YES] forMode:NSModalPanelRunLoopMode];\n'),
    ('// ---- The app ----\n', '''- (void)menuCommand:(NSTimer *)t {
    NSString *s = [NSString stringWithContentsOfFile:@"/tmp/window.do" encoding:NSUTF8StringEncoding error:NULL];
    if (!s) return;
    [NSFileManager.defaultManager removeItemAtPath:@"/tmp/window.do" error:NULL];
    if ([s hasSuffix:@":"]) {
        [self performSelector:NSSelectorFromString(s) withObject:nil];
        return;
    }
    // X11 keys do not arrive under Xvfb.
    if (s.length > 1) {
        [window makeFirstResponder:nil];
        code.stringValue = s;
        return;
    }
    NSWindow *w = NSApp.modalWindow ? NSApp.modalWindow : window;
    [NSApp postEvent:[NSEvent keyEventWithType:NSKeyDown location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:w.windowNumber
        context:nil characters:s charactersIgnoringModifiers:s isARepeat:NO keyCode:0] atStart:NO];
}
'''),
]

def back(s, i):
    """Where the expression that ends before `i` starts."""
    while True:
        if s[i - 1] in ')]':
            depth, i = 1, i - 1
            while depth:
                i -= 1
                depth += (s[i] in ')]') - (s[i] in '([')
        else:
            while re.match(r'\w', s[i - 1]):
                i -= 1
        if s[i - 1] == '.':
            i -= 1
        elif not re.match(r'[\w)\]]', s[i - 1]):
            return i

s = open(sys.argv[1], encoding='utf-8').read()
s = s.replace('[t.cell cellSizeForBounds:NSMakeRect(0, 0, width, 9999)]', 'wrapped(t, width)')  # which does not wrap there
for where, what in NOTES:
    assert s.count(where) == 1, where
    s = s.replace(where, where + what)
s = re.sub('@(YES|NO)\\b', r'[NSNumber numberWithBool:\1]', s)
while m := re.search(r'(?<=[\w)\]])\[', s):
    end, depth = m.end(), 1
    while depth:
        depth += (s[end] == '[') - (s[end] == ']')
        end += 1
    start, index = back(s, m.start()), s[m.end():end - 1]
    index = index if re.match('@|NS', index) else f'@({index})'
    s = f'{s[:start]}[(id)({s[start:m.start()]}) at:{index}]{s[end:]}'
print(s.replace('static const CGFloat WIDTH', HEAD + '\nstatic const CGFloat WIDTH', 1))
