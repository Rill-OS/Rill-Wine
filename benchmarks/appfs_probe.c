/*
 * Windows known-folder & Unified Application Filesystem v1 probe.
 * Tests SHGetKnownFolderPath, SHGetFolderPathW, hardcoded AppData paths,
 * UTF-16 non-ASCII filenames with spaces, and document read/write latency.
 *
 * Compile:
 *   x86_64-w64-mingw32-gcc -O2 benchmarks/appfs_probe.c -o benchmarks/tmp/appfs_probe_x64.exe -lshell32 -lole32 -luuid
 *   i686-w64-mingw32-gcc -O2 benchmarks/appfs_probe.c -o benchmarks/tmp/appfs_probe_x86.exe -lshell32 -lole32 -luuid
 */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <shlobj.h>
#include <knownfolders.h>
#include <stdio.h>

static void print_known(const char *label, REFKNOWNFOLDERID fid) {
    PWSTR p = NULL;
    HRESULT hr = SHGetKnownFolderPath(fid, 0, NULL, &p);
    if (SUCCEEDED(hr) && p) {
        printf("KNOWN[%s]=%ls\n", label, p);
        CoTaskMemFree(p);
    } else {
        printf("KNOWN[%s]=FAIL(0x%08lx)\n", label, (unsigned long)hr);
    }
}

int main(void) {
    WCHAR legacy[MAX_PATH];
    WCHAR file_path[MAX_PATH];
    PWSTR docs = NULL;
    PWSTR appdata = NULL;
    HANDLE h;
    DWORD written = 0, read_bytes = 0;
    char buf[128] = {0};
    const char *msg = "hello-from-windows-appfs";
    LARGE_INTEGER freq, t0, t1;
    int i;

    QueryPerformanceFrequency(&freq);

    print_known("Documents", &FOLDERID_Documents);
    print_known("Downloads", &FOLDERID_Downloads);
    print_known("Desktop", &FOLDERID_Desktop);
    print_known("Pictures", &FOLDERID_Pictures);
    print_known("Videos", &FOLDERID_Videos);
    print_known("Music", &FOLDERID_Music);
    print_known("RoamingAppData", &FOLDERID_RoamingAppData);

    if (SUCCEEDED(SHGetFolderPathW(NULL, CSIDL_PERSONAL, NULL, 0, legacy))) {
        printf("CSIDL_PERSONAL=%ls\n", legacy);
    } else {
        printf("CSIDL_PERSONAL=FAIL\n");
    }

    if (SUCCEEDED(SHGetKnownFolderPath(&FOLDERID_Documents, 0, NULL, &docs)) && docs) {
        swprintf(file_path, MAX_PATH, L"%ls\\Rill Test \u2014 Caf\u00e9.txt", docs);
        QueryPerformanceCounter(&t0);
        for (i = 0; i < 50; ++i) {
            h = CreateFileW(file_path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
            if (h == INVALID_HANDLE_VALUE) {
                printf("DOC_WRITE=FAIL err=%lu\n", GetLastError());
                CoTaskMemFree(docs);
                return 1;
            }
            WriteFile(h, msg, (DWORD)strlen(msg), &written, NULL);
            CloseHandle(h);
        }
        QueryPerformanceCounter(&t1);
        h = CreateFileW(file_path, GENERIC_READ, 0, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
        if (h == INVALID_HANDLE_VALUE) {
            printf("DOC_READ=FAIL err=%lu\n", GetLastError());
            CoTaskMemFree(docs);
            return 1;
        }
        ReadFile(h, buf, sizeof(buf) - 1, &read_bytes, NULL);
        CloseHandle(h);
        printf("DOC_ROUNDTRIP=%s bytes=%lu write_50x_ms=%.2f\n",
               strcmp(buf, msg) == 0 ? "OK" : "MISMATCH",
               read_bytes,
               (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart);
        CoTaskMemFree(docs);
    }

    if (SUCCEEDED(SHGetKnownFolderPath(&FOLDERID_RoamingAppData, 0, NULL, &appdata)) && appdata) {
        swprintf(file_path, MAX_PATH, L"%ls\\rill_settings.ini", appdata);
        h = CreateFileW(file_path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
        if (h != INVALID_HANDLE_VALUE) {
            const char *ini = "[rill]\nmode=unified\n";
            WriteFile(h, ini, (DWORD)strlen(ini), &written, NULL);
            CloseHandle(h);
            printf("APPDATA_SETTINGS=OK bytes=%lu\n", written);
        } else {
            printf("APPDATA_SETTINGS=FAIL err=%lu\n", GetLastError());
        }
        CoTaskMemFree(appdata);
    }

    return 0;
}
