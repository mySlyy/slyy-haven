// What macOS says about the program at the other end of a Unix socket, call by
// call: the same calls as Haven's own check. For a build whose check refuses.
// usage: signature_status <socket> <team id>   (prints the audit token last)
#include <Security/Security.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>

static void say(const char *what, OSStatus rc) {
    CFStringRef s = SecCopyErrorMessageString(rc, NULL);
    char text[200] = "";
    if (s) CFStringGetCString(s, text, sizeof text, kCFStringEncodingUTF8);
    printf("%-34s %d %s\n", what, (int)rc, text);
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    strlcpy(a.sun_path, argv[1], sizeof a.sun_path);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (connect(fd, (struct sockaddr *)&a, sizeof a)) return perror("connect"), 1;
    unsigned char t[32];
    socklen_t n = sizeof t;
    printf("LOCAL_PEERTOKEN %d", getsockopt(fd, SOL_LOCAL, LOCAL_PEERTOKEN, t, &n));
    printf(" length %d\n", (int)n);

    CFDataRef data = CFDataCreate(NULL, t, sizeof t);
    CFDictionaryRef attrs = CFDictionaryCreate(NULL, (const void **)&kSecGuestAttributeAudit, (const void **)&data, 1,
                                               &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    SecCodeRef code = NULL;
    say("SecCodeCopyGuestWithAttributes", SecCodeCopyGuestWithAttributes(NULL, attrs, 0, &code));
    if (!code) return 1;
    CFStringRef text = CFStringCreateWithFormat(
        NULL, NULL, CFSTR("anchor apple generic and certificate leaf[subject.OU] = \"%s\""), argv[2]);
    SecRequirementRef need = NULL;
    say("SecRequirementCreateWithString", SecRequirementCreateWithString(text, 0, &need));
    say("SecCodeCheckValidity, any", SecCodeCheckValidity(code, 0, NULL));
    CFErrorRef why = NULL;
    say("SecCodeCheckValidity, Slyy", SecCodeCheckValidityWithErrors(code, 0, need, &why));
    if (why) CFShow(why);
    CFDictionaryRef info = NULL;
    say("SecCodeCopySigningInformation", SecCodeCopySigningInformation(code, kSecCSSigningInformation, &info));
    if (info) CFShow(CFDictionaryGetValue(info, kSecCodeInfoIdentifier));
    for (int i = 0; i < 32; i++) printf("%02x", t[i]);
    printf("\n");
    return 0;
}
