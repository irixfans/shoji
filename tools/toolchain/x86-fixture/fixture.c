/* One source for the image-check fixtures: the good driver or DLL, and a broken driver per -D (BAD_DLL, BAD_NAME, BAD_SSE, BAD_BSS). */
#ifdef DLL
unsigned long __stdcall GetTickCount(void);
unsigned long __stdcall FixAdd(unsigned long a, unsigned long b) { return a + b + (GetTickCount() & 0); }
int __stdcall DllEntryPoint(void *m, unsigned long r, void *x) { (void)m; (void)r; (void)x; return 1; }
#else
void __stdcall KeInitializeSpinLock(unsigned long *lock);
unsigned long __stdcall GetTickCount(void);
unsigned long __stdcall KeAcquireSpinLockRaiseToDpc(unsigned long *lock);
#ifdef BAD_BSS
unsigned long scratch[256];
#endif
#ifdef BAD_SSE
int _fltused = 1; /* the C runtime's float marker */
#endif
long __stdcall DriverEntry(void *driver, void *path)
{
	unsigned long lock = 0;
	(void)driver; (void)path;
	KeInitializeSpinLock(&lock);
#ifdef BAD_DLL
	lock += GetTickCount();
#endif
#ifdef BAD_NAME
	lock += KeAcquireSpinLockRaiseToDpc(&lock);
#endif
#ifdef BAD_BSS
	scratch[lock & 255] = lock;
#endif
#ifdef BAD_SSE
	{
		volatile float f = (float)lock;
		f = f * 1.5f;
		lock = (unsigned long)f;
	}
#endif
	return (long)lock & 0;
}
#endif
