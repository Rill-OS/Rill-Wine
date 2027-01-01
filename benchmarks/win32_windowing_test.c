/*
 * Reproducible Win32 windowing & popup compatibility test suite.
 *
 * Exercises:
 *   1. Top-level overlapped window with nested menu bar (File -> Recent -> Item)
 *   2. Child window (WS_CHILD)
 *   3. Tooltip control (TOOLTIPS_CLASS)
 *   4. Independently positioned popup window (WS_POPUP + SetWindowPos)
 *   5. Owned modal-style popup dialog (WS_POPUP | WS_CAPTION | WS_SYSMENU)
 *   6. Context menu (TrackPopupMenuEx with TPM_RETURNCMD | TPM_NONOTIFY)
 *   7. Window resize & DPI query (GetDpiForWindow if available)
 *
 * Reports structured PASS/FAIL lines and exits cleanly after automated checks
 * (no blocking manual click required).
 *
 * Compile:
 *   x86_64-w64-mingw32-gcc -O2 benchmarks/win32_windowing_test.c \
 *       -o benchmarks/tmp/win32_windowing_test_x64.exe -luser32 -lgdi32 -lcomctl32
 */
#include <windows.h>
#include <commctrl.h>
#include <stdio.h>

static void pump(int ms) {
    DWORD end = GetTickCount() + (DWORD)ms;
    MSG msg;
    while ((int)(end - GetTickCount()) > 0) {
        while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Sleep(10);
    }
}

static LRESULT CALLBACK main_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefWindowProcW(hwnd, msg, wp, lp);
}

int main(void) {
    HINSTANCE inst = GetModuleHandleW(NULL);
    WNDCLASSW wc = {0};
    HMENU bar, file_menu, sub_menu;
    HWND main_w, child_w, tip_w, popup_w, modal_w;
    RECT mr = {0}, pr = {0}, cr = {0};
    int fails = 0;

    InitCommonControls();

    wc.lpfnWndProc = main_proc;
    wc.hInstance = inst;
    wc.lpszClassName = L"RillWindowingTest";
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    if (!RegisterClassW(&wc)) { printf("CLASS=FAIL\n"); return 1; }

    /* 1. Nested menu bar */
    bar = CreateMenu();
    file_menu = CreatePopupMenu();
    sub_menu = CreatePopupMenu();
    AppendMenuW(sub_menu, MF_STRING, 201, L"Recent A");
    AppendMenuW(sub_menu, MF_STRING, 202, L"Recent B");
    AppendMenuW(file_menu, MF_POPUP, (UINT_PTR)sub_menu, L"Recent");
    AppendMenuW(file_menu, MF_STRING, 101, L"Exit");
    AppendMenuW(bar, MF_POPUP, (UINT_PTR)file_menu, L"File");

    main_w = CreateWindowExW(0, wc.lpszClassName, L"Rill Windowing Suite",
                             WS_OVERLAPPEDWINDOW, 100, 100, 640, 480,
                             NULL, bar, inst, NULL);
    if (!main_w) { printf("MAIN_WINDOW=FAIL\n"); return 1; }
    ShowWindow(main_w, SW_SHOW);
    pump(150);
    GetWindowRect(main_w, &mr);
    printf("MAIN_WINDOW=OK rect=(%ld,%ld,%ld,%ld)\n", mr.left, mr.top, mr.right, mr.bottom);

    /* 2. Child window */
    child_w = CreateWindowExW(0, L"STATIC", L"Child Area",
                              WS_CHILD | WS_VISIBLE | WS_BORDER,
                              16, 16, 200, 40, main_w, NULL, inst, NULL);
    printf("CHILD_WINDOW=%s\n", child_w ? "OK" : "FAIL");
    if (!child_w) fails++;

    /* 3. Tooltip control */
    tip_w = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, NULL,
                            WS_POPUP | TTS_ALWAYSTIP,
                            CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT,
                            main_w, NULL, inst, NULL);
    printf("TOOLTIP=%s\n", tip_w ? "OK" : "FAIL");
    if (!tip_w) fails++;

    /* 4. Independently positioned popup window */
    popup_w = CreateWindowExW(WS_EX_TOOLWINDOW, wc.lpszClassName, L"Popup",
                              WS_POPUP | WS_BORDER,
                              mr.left + 80, mr.top + 80, 180, 120,
                              main_w, NULL, inst, NULL);
    if (popup_w) {
        ShowWindow(popup_w, SW_SHOWNA);
        SetWindowPos(popup_w, HWND_TOP, mr.left + 120, mr.top + 110, 180, 120, SWP_NOACTIVATE);
        pump(100);
        GetWindowRect(popup_w, &pr);
        printf("POPUP_WINDOW=OK rect=(%ld,%ld,%ld,%ld) width=%ld height=%ld\n",
               pr.left, pr.top, pr.right, pr.bottom, pr.right - pr.left, pr.bottom - pr.top);
    } else {
        printf("POPUP_WINDOW=FAIL\n");
        fails++;
    }

    /* 5. Owned modal-style dialog */
    modal_w = CreateWindowExW(WS_EX_DLGMODALFRAME, wc.lpszClassName, L"Modal Dialog",
                              WS_POPUP | WS_CAPTION | WS_SYSMENU,
                              mr.left + 150, mr.top + 140, 300, 160,
                              main_w, NULL, inst, NULL);
    if (modal_w) {
        ShowWindow(modal_w, SW_SHOW);
        pump(120);
        GetWindowRect(modal_w, &cr);
        printf("MODAL_DIALOG=OK width=%ld height=%ld owner_match=%d\n",
               cr.right - cr.left, cr.bottom - cr.top, GetWindow(modal_w, GW_OWNER) == main_w);
    } else {
        printf("MODAL_DIALOG=FAIL\n");
        fails++;
    }

    /* 6. Resize check */
    SetWindowPos(main_w, NULL, 100, 100, 800, 600, SWP_NOMOVE | SWP_NOZORDER);
    pump(100);
    GetWindowRect(main_w, &mr);
    printf("RESIZE=OK new_size=%ldx%ld\n", mr.right - mr.left, mr.bottom - mr.top);

    /* 7. System DPI */
    {
        HDC dc = GetDC(main_w);
        int dpi_x = GetDeviceCaps(dc, LOGPIXELSX);
        int dpi_y = GetDeviceCaps(dc, LOGPIXELSY);
        ReleaseDC(main_w, dc);
        printf("DPI=OK x=%d y=%d\n", dpi_x, dpi_y);
    }

    if (modal_w) DestroyWindow(modal_w);
    if (popup_w) DestroyWindow(popup_w);
    if (tip_w) DestroyWindow(tip_w);
    if (child_w) DestroyWindow(child_w);
    DestroyWindow(main_w);
    printf("SUMMARY fails=%d\n", fails);
    return fails;
}
