/*
 * Minimal Win32 reproducer & regression test for DWM transparency APIs:
 *   1. DwmEnableBlurBehindWindow (enabled, partial HRGN, disabled)
 *   2. DwmExtendFrameIntoClientArea (zero, positive, and -1 sheet-of-glass margins)
 *   3. Combined DwmEnableBlurBehindWindow + DwmExtendFrameIntoClientArea
 *   4. Opaque window containing genuine black RGB(0,0,0) pixels (must remain opaque)
 *   5. Dynamic enable/disable and window resize
 *
 * Prints HRESULTs and window dimensions. Exits 0 when run cleanly.
 */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <dwmapi.h>
#include <stdio.h>
#include <stdint.h>

static void paint_half_black_half_color(HWND hwnd, int w, int h, COLORREF top_color)
{
    PAINTSTRUCT ps;
    HDC hdc = BeginPaint(hwnd, &ps);
    RECT r_top = {0, 0, w, h / 2};
    RECT r_bot = {0, h / 2, w, h};
    HBRUSH b_top = CreateSolidBrush(top_color);
    HBRUSH b_bot = CreateSolidBrush(RGB(0, 0, 0));
    FillRect(hdc, &r_top, b_top);
    FillRect(hdc, &r_bot, b_bot);
    DeleteObject(b_top);
    DeleteObject(b_bot);
    EndPaint(hwnd, &ps);
}

static COLORREF g_top_color = RGB(27, 27, 28);

static LRESULT CALLBACK wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PAINT) {
        RECT rc;
        GetClientRect(hwnd, &rc);
        paint_half_black_half_color(hwnd, rc.right, rc.bottom, g_top_color);
        return 0;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

static HWND make_win(const wchar_t *cls, const wchar_t *title, int x, int y, int w, int h)
{
    return CreateWindowExW(
        0, cls, title, WS_POPUP | WS_VISIBLE,
        x, y, w, h, NULL, NULL, GetModuleHandleW(NULL), NULL);
}

int main(void)
{
    BOOL comp = FALSE;
    HRESULT hr = DwmIsCompositionEnabled(&comp);
    printf("DwmIsCompositionEnabled: hr=0x%08lx enabled=%d\n", (unsigned long)hr, comp);

    WNDCLASSW wc = {0};
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"RillDwmTransparencyTest";
    RegisterClassW(&wc);

    /* 1. DwmEnableBlurBehindWindow (full window) */
    HWND h1 = make_win(wc.lpszClassName, L"DWM_BlurBehind_Full", 100, 100, 320, 200);
    DWM_BLURBEHIND bb = {0};
    bb.dwFlags = DWM_BB_ENABLE;
    bb.fEnable = TRUE;
    hr = DwmEnableBlurBehindWindow(h1, &bb);
    printf("DwmEnableBlurBehindWindow(full, enable=1): hr=0x%08lx\n", (unsigned long)hr);

    /* 1b. Partial region */
    HRGN rgn = CreateRectRgn(0, 100, 320, 200);
    bb.dwFlags = DWM_BB_ENABLE | DWM_BB_BLURREGION;
    bb.fEnable = TRUE;
    bb.hRgnBlur = rgn;
    hr = DwmEnableBlurBehindWindow(h1, &bb);
    printf("DwmEnableBlurBehindWindow(partial_rgn): hr=0x%08lx\n", (unsigned long)hr);
    DeleteObject(rgn);

    /* 1c. Disable dynamically */
    bb.dwFlags = DWM_BB_ENABLE;
    bb.fEnable = FALSE;
    bb.hRgnBlur = NULL;
    hr = DwmEnableBlurBehindWindow(h1, &bb);
    printf("DwmEnableBlurBehindWindow(disable): hr=0x%08lx\n", (unsigned long)hr);

    /* 2. DwmExtendFrameIntoClientArea: zero, positive, and -1 */
    HWND h2 = make_win(wc.lpszClassName, L"DWM_ExtendFrame", 460, 100, 320, 200);
    MARGINS m_zero = {0, 0, 0, 0};
    MARGINS m_pos = {16, 16, 32, 16};
    MARGINS m_all = {-1, -1, -1, -1};
    printf("DwmExtendFrameIntoClientArea(zero): hr=0x%08lx\n",
           (unsigned long)DwmExtendFrameIntoClientArea(h2, &m_zero));
    printf("DwmExtendFrameIntoClientArea(pos):  hr=0x%08lx\n",
           (unsigned long)DwmExtendFrameIntoClientArea(h2, &m_pos));
    printf("DwmExtendFrameIntoClientArea(-1):   hr=0x%08lx\n",
           (unsigned long)DwmExtendFrameIntoClientArea(h2, &m_all));

    /* 3. Both combined + resize */
    HWND h3 = make_win(wc.lpszClassName, L"DWM_Combined", 100, 340, 320, 200);
    bb.dwFlags = DWM_BB_ENABLE;
    bb.fEnable = TRUE;
    printf("Combined BlurBehind: hr=0x%08lx\n",
           (unsigned long)DwmEnableBlurBehindWindow(h3, &bb));
    printf("Combined ExtendFrame(-1): hr=0x%08lx\n",
           (unsigned long)DwmExtendFrameIntoClientArea(h3, &m_all));
    SetWindowPos(h3, NULL, 100, 340, 420, 260, SWP_NOZORDER | SWP_NOACTIVATE);
    RECT rc;
    GetWindowRect(h3, &rc);
    printf("Combined resized: %ldx%ld\n", rc.right - rc.left, rc.bottom - rc.top);

    /* 4. Opaque window with genuine black content (must NOT become transparent) */
    HWND h4 = make_win(wc.lpszClassName, L"DWM_Opaque_Black", 560, 340, 240, 160);
    InvalidateRect(h4, NULL, TRUE);
    UpdateWindow(h4);

    /* 5. NULL HWND / invalid arg checks */
    printf("DwmEnableBlurBehindWindow(NULL): hr=0x%08lx\n",
           (unsigned long)DwmEnableBlurBehindWindow(NULL, &bb));
    printf("DwmExtendFrameIntoClientArea(NULL): hr=0x%08lx\n",
           (unsigned long)DwmExtendFrameIntoClientArea(NULL, &m_all));

    DestroyWindow(h1);
    DestroyWindow(h2);
    DestroyWindow(h3);
    DestroyWindow(h4);
    printf("DONE\n");
    return 0;
}
