// SPDX-License-Identifier: BSD-3-Clause
// promfast decompile: define one PROM function and its callees, then print its C.
// Args: NAMES.tsv ADDRESS SIZE OUT.c. NAMES.tsv rows are "address size name", addresses as Ghidra holds them.
// Run read-only after analysis (-readOnly): nothing here reaches the cached project.
//@category promfast

import java.io.FileWriter;
import java.io.PrintWriter;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionManager;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.InstructionIterator;
import ghidra.program.model.symbol.Reference;
import ghidra.program.model.symbol.SourceType;

public class PromDecompile extends ghidra.app.script.GhidraScript {
    private FunctionManager fm;
    private final Map<Long, long[]> sizes = new HashMap<>();
    private final Map<Long, String> names = new HashMap<>();

    private Address at(long a) {
        return currentProgram.getAddressFactory().getDefaultAddressSpace().getAddress(a);
    }

    // Make the function at entry span exactly [entry, entry+size), dropping any Ghidra function that overlaps it.
    private boolean define(long entry, long size, String name) throws Exception {
        Address start = at(entry);
        AddressSet body = new AddressSet(start, at(entry + size - 1));
        Function f = fm.getFunctionAt(start);
        if (f != null && f.getBody().equals(body)) {
            return rename(f, name);
        }
        Set<Function> inside = new LinkedHashSet<>();
        for (Function g : fm.getFunctions(true)) {
            if (g.getBody().intersects(body)) {
                inside.add(g);
            }
        }
        if (f != null) {
            inside.add(f);
        }
        for (Function g : inside) {
            fm.removeFunction(g.getEntryPoint());
        }
        disassemble(start);
        f = fm.createFunction(name, start, body, SourceType.USER_DEFINED);
        return f != null;
    }

    private boolean rename(Function f, String name) throws Exception {
        if (name != null && !name.equals(f.getName())) {
            f.setName(name, SourceType.USER_DEFINED);
        }
        return true;
    }

    @Override
    public void run() throws Exception {
        String[] a = getScriptArgs();
        String out = a[3];
        long entry = Long.parseUnsignedLong(a[1].substring(2), 16), size = Long.parseUnsignedLong(a[2].substring(2), 16);
        for (String line : Files.readAllLines(Paths.get(a[0]))) {
            String[] c = line.trim().split("\\s+");
            if (c.length == 3) {
                long k = Long.parseUnsignedLong(c[0].substring(2), 16);
                sizes.put(k, new long[] {Long.parseUnsignedLong(c[1].substring(2), 16)});
                names.put(k, c[2]);
            }
        }
        fm = currentProgram.getFunctionManager();
        if (!define(entry, size, names.getOrDefault(entry, String.format("fn_%x", entry)))) {
            throw new RuntimeException("cannot define a function at " + at(entry));
        }
        Function target = fm.getFunctionAt(at(entry));
        // Define and name every known function this one calls, jumps to or takes the address of.
        Set<Long> callees = new LinkedHashSet<>();
        InstructionIterator it = currentProgram.getListing().getInstructions(target.getBody(), true);
        while (it.hasNext()) {
            Instruction i = it.next();
            for (Reference r : i.getReferencesFrom()) {
                long to = r.getToAddress().getOffset();
                if (r.getToAddress().isMemoryAddress() && sizes.containsKey(to)
                        && !target.getBody().contains(r.getToAddress())) {
                    callees.add(to);
                }
            }
        }
        for (long c : callees) {
            define(c, sizes.get(c)[0], names.get(c));
        }
        DecompInterface d = new DecompInterface();
        d.openProgram(currentProgram);
        DecompileResults r = d.decompileFunction(fm.getFunctionAt(at(entry)), 120, monitor);
        if (!r.decompileCompleted()) {
            throw new RuntimeException("decompile failed: " + r.getErrorMessage());
        }
        try (PrintWriter w = new PrintWriter(new FileWriter(out))) {
            w.print(r.getDecompiledFunction().getC());
        }
    }
}
