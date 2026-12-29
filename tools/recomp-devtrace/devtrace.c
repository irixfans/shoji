// QEMU TCG plugin for the O2 (-plugin devtrace.so,out=FILE): one line per instruction that moves more than a byte to or
// from a device. README.md has the build line.
#include <glib.h>
#include <inttypes.h>
#include <qemu-plugin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;

#define SLOTS (1u << 20)
static struct { uint64_t pc, pa; int bytes; } seen[SLOTS];
static const char *out_path;

static void access_cb(unsigned int cpu, qemu_plugin_meminfo_t info, uint64_t vaddr, void *pc)
{
    struct qemu_plugin_hwaddr *hw = qemu_plugin_get_hwaddr(info, vaddr);
    if (!hw || !qemu_plugin_hwaddr_is_io(hw) || qemu_plugin_mem_size_shift(info) == 0) {
        return;
    }
    uint64_t pa = qemu_plugin_hwaddr_phys_addr(hw), at = (uintptr_t)pc;
    // CRIME to the flash, less MACE's PCI I/O window, which places bytes straight
    if (pa < 0x14000000 || pa >= 0x1fc00000 || (pa >= 0x18000000 && pa < 0x1a000000)) {
        return;
    }
    for (uint32_t i = (at >> 2) & (SLOTS - 1), n = 0; n < SLOTS; i = (i + 1) & (SLOTS - 1), n++) {
        if (seen[i].pc == at) {
            return;
        }
        if (!seen[i].pc) {
            seen[i].pc = at;
            seen[i].pa = pa;
            seen[i].bytes = 1 << qemu_plugin_mem_size_shift(info);
            return;
        }
    }
    fprintf(stderr, "devtrace: the table is full\n");
    abort();
}

static void tb_cb(struct qemu_plugin_tb *tb, void *unused)
{
    for (size_t i = 0; i < qemu_plugin_tb_n_insns(tb); i++) {
        struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
        qemu_plugin_register_vcpu_mem_cb(insn, access_cb, QEMU_PLUGIN_CB_NO_REGS, QEMU_PLUGIN_MEM_RW,
                                         (void *)(uintptr_t)qemu_plugin_insn_vaddr(insn));
    }
}

static void done(void *unused)
{
    FILE *f = fopen(out_path, "w");
    if (!f) {
        perror(out_path);
        return;
    }
    for (uint32_t i = 0; i < SLOTS; i++) {
        if (seen[i].pc) {
            fprintf(f, "0x%08" PRIx32 "\t0x%08" PRIx32 "\t%d\n", (uint32_t)seen[i].pc, (uint32_t)seen[i].pa, seen[i].bytes);
        }
    }
    fclose(f);
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info, int argc, char **argv)
{
    for (int i = 0; i < argc; i++) {
        if (!strncmp(argv[i], "out=", 4)) {
            out_path = strdup(argv[i] + 4);
        }
    }
    if (!out_path) {
        fprintf(stderr, "devtrace: out=FILE is required\n");
        return 1;
    }
    qemu_plugin_register_vcpu_tb_trans_cb(id, tb_cb, NULL);
    qemu_plugin_register_atexit_cb(id, done, NULL);
    return 0;
}
