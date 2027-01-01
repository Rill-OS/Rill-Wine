/*
 * Minimal Win32 reproducer for WS_EX_LAYERED + UpdateLayeredWindow per-pixel alpha.
 *
 * Creates a single 400x300 borderless WS_EX_LAYERED popup window where:
 *   - Top half (y = 0..149):    opaque dark gray RGB(27,27,28), A=255
 *   - Bottom half (y = 150..299): fully transparent RGBA(0,0,0,0)
 *
 * Used to verify whether winex11.drv/XWayland, winewayland.drv, and the host
 * Wayland compositor preserve per-pixel ARGB transparency without black boxes.
 */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <stdint.h>

static const int WIN_W = 400;
static const int WIN_H = 300;

static LRESULT CALLBACK wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_DESTROY || (msg == WM_KEYDOWN && wp == VK_ESCAPE)) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE prev, LPWSTR cmd, int show)
{
    (void)prev;
    (void)cmd;
    (void)show;

    WNDCLASSW wc = {0};
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = inst;
    wc.lpszClassName = L"RillLayeredAlphaRepro";
    RegisterClassW(&wc);

    HWND hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_CONTROLPARENT,
        wc.lpszClassName,
        L"RillLayeredAlphaRepro",
        WS_POPUP | WS_VISIBLE,
        200, 200, WIN_W, WIN_H,
        NULL, NULL, inst, NULL);
    if (!hwnd) {
        fprintf(stderr, "CreateWindowExW failed: %lu\n", GetLastError());
        return 1;
    }

    BITMAPINFO bmi = {0};
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = WIN_W;
    bmi.bmiHeader.biHeight = -WIN_H; /* top-down */
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    void *bits = NULL;
    HDC screen_dc = GetDC(NULL);
    HDC mem_dc = CreateCompatibleDC(screen_dc);
    HBITMAP bmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &bits, NULL, 0);
    if (!bmp || !bits) {
        fprintf(stderr, "CreateDIBSection failed: %lu\n", GetLastError());
        return 2;
    }
    HGDIOBJ old_bmp = SelectObject(mem_dc, bmp);

    uint32_t *px = (uint32_t *)bits;
    for (int y = 0; y < WIN_H; ++y) {
        uint32_t color = (y < WIN_H / 2)
            ? 0xFF1B1B1Cu  /* A=255, R=27, G=27, B=28 */
            : 0x00000000u; /* A=0,   R=0,  G=0,  B=0  */
        for (int x = 0; x < WIN_W; ++x) {
            px[y * WIN_W + x] = color;
        }
    }

    POINT pt_src = {0, 0};
    POINT pt_dst = {200, 200};
    SIZE sz = {WIN_W, WIN_H};
    BLENDFUNCTION bf = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};

    if (!UpdateLayeredWindow(hwnd, screen_dc, &pt_dst, &sz, mem_dc, &pt_src, 0, &bf, ULW_ALPHA)) {
        fprintf(stderr, "UpdateLayeredWindow failed: %lu\n", GetLastError());
        return 3;
    }

    SetTimer(hwnd, 1, 8000, NULL);
    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        if (msg.message == WM_TIMER) {
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
    ReleaseDC(NULL, screen_dc);
    DestroyWindow(hwnd);
    return 0;
}
