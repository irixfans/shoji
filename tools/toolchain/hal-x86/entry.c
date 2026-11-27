/* The do-nothing HAL's entry point. It declares its one kernel import by hand, so no kit header is needed. */
#ifdef _WIN64
#define CC
#else
#define CC __stdcall
#endif
typedef unsigned long ULONG;
__declspec(dllimport) void CC KeBugCheck(ULONG code);
long CC HalEntry(void *a, ULONG reason, void *c) {
    if (reason == 0xdead) KeBugCheck(0x7b);
    return 1;
}
