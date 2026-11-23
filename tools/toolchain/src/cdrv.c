/* Same job as the Rust driver, in C, so a load failure can be pinned on the
 * toolchain or on Rust. Externs are hand-written; no DDK headers. */
typedef long NTSTATUS;

extern unsigned long DbgPrint(const char *fmt, ...);
extern NTSTATUS RtlWriteRegistryValue(unsigned long relative_to, const unsigned short *path,
                                      const unsigned short *name, unsigned long type,
                                      const void *data, unsigned long len);

static const unsigned short key[] = u"\\Registry\\Machine\\System\\CurrentControlSet\\Services\\cdrv";
static const unsigned short name[] = u"Marker";
static const unsigned short value[] = u"c driver ran";

NTSTATUS DriverEntry(void *driver, void *registry)
{
    DbgPrint("CNT: DriverEntry reached\n");
    NTSTATUS st = RtlWriteRegistryValue(0, key, name, 1, value, sizeof value);
    DbgPrint("CNT: registry write status %08x\n", st);
    return 0;
}
