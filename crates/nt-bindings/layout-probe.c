/* The NT 4.0 layouts of the kernel file-call structures, as the DDK headers give them to clang for
 * MIPS o32 (an object file that compiles is a pass). tests/kernel_files.rs repeats the numbers
 * for the generated Rust. Run by test.sh. */
#include <ntddk.h>
#include <stddef.h>

#define CHECK(x) _Static_assert(x, #x)

CHECK(sizeof(OBJECT_ATTRIBUTES) == 24);
CHECK(offsetof(OBJECT_ATTRIBUTES, Length) == 0);
CHECK(offsetof(OBJECT_ATTRIBUTES, RootDirectory) == 4);
CHECK(offsetof(OBJECT_ATTRIBUTES, ObjectName) == 8);
CHECK(offsetof(OBJECT_ATTRIBUTES, Attributes) == 12);
CHECK(offsetof(OBJECT_ATTRIBUTES, SecurityDescriptor) == 16);
CHECK(offsetof(OBJECT_ATTRIBUTES, SecurityQualityOfService) == 20);

CHECK(sizeof(IO_STATUS_BLOCK) == 8);
CHECK(offsetof(IO_STATUS_BLOCK, Status) == 0);
CHECK(offsetof(IO_STATUS_BLOCK, Information) == 4);

CHECK(sizeof(FILE_STANDARD_INFORMATION) == 24);
CHECK(_Alignof(FILE_STANDARD_INFORMATION) == 8);
CHECK(offsetof(FILE_STANDARD_INFORMATION, AllocationSize) == 0);
CHECK(offsetof(FILE_STANDARD_INFORMATION, EndOfFile) == 8);
CHECK(offsetof(FILE_STANDARD_INFORMATION, NumberOfLinks) == 16);
CHECK(offsetof(FILE_STANDARD_INFORMATION, DeletePending) == 20);
CHECK(offsetof(FILE_STANDARD_INFORMATION, Directory) == 21);

CHECK(FileStandardInformation == 5);
