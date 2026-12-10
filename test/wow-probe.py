"""Read-only probe of a running Wow.exe: is the Chewing TIP loaded, which HKL does each thread use,
which window has focus, and the thread's keyboard open/close/IMM state. Sends no input."""
import ctypes, ctypes.wintypes as w
k = ctypes.WinDLL('kernel32', use_last_error=True); p = ctypes.WinDLL('psapi', use_last_error=True)
u = ctypes.WinDLL('user32'); imm = ctypes.WinDLL('imm32')
k.OpenProcess.restype = w.HANDLE
p.EnumProcessModulesEx.argtypes = [w.HANDLE, ctypes.POINTER(w.HMODULE), w.DWORD, ctypes.POINTER(w.DWORD), w.DWORD]
p.GetModuleFileNameExW.argtypes = [w.HANDLE, w.HMODULE, w.LPWSTR, w.DWORD]
u.GetKeyboardLayout.restype = ctypes.c_void_p
imm.ImmGetContext.restype = ctypes.c_void_p
imm.ImmGetContext.argtypes = [w.HWND]


class PE(ctypes.Structure):
    _fields_ = [("dwSize", w.DWORD), ("cntUsage", w.DWORD), ("pid", w.DWORD), ("heap", ctypes.c_void_p), ("mod", w.DWORD),
                ("thr", w.DWORD), ("ppid", w.DWORD), ("pri", ctypes.c_long), ("flags", w.DWORD), ("exe", ctypes.c_wchar * 260)]


def pids(name):
    k.CreateToolhelp32Snapshot.restype = w.HANDLE
    s = k.CreateToolhelp32Snapshot(2, 0); e = PE(); e.dwSize = ctypes.sizeof(e); out = []
    ok = k.Process32FirstW(w.HANDLE(s), ctypes.byref(e))
    while ok:
        if e.exe.lower() == name: out.append(e.pid)
        ok = k.Process32NextW(w.HANDLE(s), ctypes.byref(e))
    return out


for pid in pids("wow.exe"):
    h = k.OpenProcess(0x0410, False, pid)
    arr = (w.HMODULE * 2048)(); need = w.DWORD()
    p.EnumProcessModulesEx(h, arr, ctypes.sizeof(arr), ctypes.byref(need), 3)
    n = need.value // ctypes.sizeof(w.HMODULE); buf = ctypes.create_unicode_buffer(520); names = []
    for i in range(n):
        p.GetModuleFileNameExW(h, arr[i], buf, 520); names.append(buf.value)
    print("Wow.exe pid", pid, "modules", n, "| chewing loaded:", any("chewing" in m.lower() for m in names))
    print("  foreground window pid:", end=" ")
    fg = u.GetForegroundWindow(); fp = w.DWORD(); ft = u.GetWindowThreadProcessId(fg, ctypes.byref(fp)); print(fp.value, "(WoW is foreground)" if fp.value == pid else "(NOT foreground)")
    wins = []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def cb(hh, _):
        q = w.DWORD(); tid = u.GetWindowThreadProcessId(hh, ctypes.byref(q))
        if q.value == pid and u.IsWindowVisible(hh): wins.append((hh, tid))
        return True
    u.EnumWindows(cb, 0)
    for hh, tid in wins:
        hkl = (u.GetKeyboardLayout(tid) or 0) & 0xffffffff
        ctx = imm.ImmGetContext(hh)
        print("  window %x tid=%d HKL=%08x IMM-context=%s" % (hh or 0, tid, hkl, "none (IME disassociated by the game)" if not ctx else "present"))
