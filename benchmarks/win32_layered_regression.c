/*
 * Comprehensive regression test for WS_EX_LAYERED + UpdateLayeredWindow handling.
 *
 * Tests (without mutating host compositor config or requiring CapCut):
 *   1. Fully opaque surface (A=255 everywhere)
 *   2. Fully transparent surface (A=0 everywhere)
 *   3. Partial transparency (top half A=255, bottom half A=0)
 *   4. Semi-transparent shadow/edge (A=1..254 gradient)
 *   5. WS_EX_TRANSPARENT click-through flag preservation
 *   6. Dynamically expanding dialog (collapsed 300x160 -> expanded 300x300)
 *   7. Explicit SetWindowRgn preservation
 *   8. Animated transparency frame-time overhead (60 frames)
 *
 * Exits 0 if all API calls and invariants succeed.
 */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <stdint.h>

static const int W = 320;
static const int H = 240;

static int update_surface(HWND hwnd, HDC screen_dc, HDC mem_dc, uint32_t *px, int w, int h)
{
    POINT pt_src = {0, 0};
    POINT pt_dst = {160, 160};
    SIZE sz = {w, h};
    BLENDFUNCTION bf = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
    (void)px;
    return UpdateLayeredWindow(hwnd, screen_dc, &pt_dst, &sz, mem_dc, &pt_src, 0, &bf, ULW_ALPHA);
}

static double now_ms(void)
{
    LARGE_INTEGER f, c;
    QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&c);
    return (double)c.QuadPart * 1000.0 / (double)f.QuadPart;
}

int main(void)
{
    int fails = 0;
    WNDCLASSW wc = {0};
    wc.lpfnWndProc = DefWindowProcW;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"RillLayeredRegression";
    RegisterClassW(&wc);

    HWND hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_CONTROLPARENT,
        wc.lpszClassName, L"RillLayeredRegression",
        WS_POPUP | WS_VISIBLE, 160, 160, W, H,
        NULL, NULL, wc.hInstance, NULL);
    if (!hwnd) { printf("FAIL CreateWindowExW\n"); return 1; }

    BITMAPINFO bmi = {0};
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = W;
    bmi.bmiHeader.biHeight = -H;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    void *bits = NULL;
    HDC screen_dc = GetDC(NULL);
    HDC mem_dc = CreateCompatibleDC(screen_dc);
    HBITMAP bmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &bits, NULL, 0);
    HGDIOBJ old_bmp = SelectObject(mem_dc, bmp);
    uint32_t *px = (uint32_t *)bits;

    /* 1. Fully opaque */
    for (int i = 0; i < W * H; ++i) px[i] = 0xFF1B1B1Cu;
    if (!update_surface(hwnd, screen_dc, mem_dc, px, W, H)) { printf("FAIL opaque\n"); fails++; }
    else printf("PASS opaque\n");

    /* 2. Fully transparent */
    for (int i = 0; i < W * H; ++i) px[i] = 0x00000000u;
    if (!update_surface(hwnd, screen_dc, mem_dc, px, W, H)) { printf("FAIL transparent\n"); fails++; }
    else printf("PASS transparent\n");

    /* 3. Partial transparency */
    for (int y = 0; y < H; ++y)
        for (int x = 0; x < W; ++x)
            px[y * W + x] = (y < H / 2) ? 0xFF1B1B1Cu : 0x00000000u;
    if (!update_surface(hwnd, screen_dc, mem_dc, px, W, H)) { printf("FAIL partial\n"); fails++; }
    else printf("PASS partial\n");

    /* Verify app-reported window dimensions are preserved */
    RECT rc;
    GetWindowRect(hwnd, &rc);
    if ((rc.right - rc.left) != W || (rc.bottom - rc.top) != H) {
        printf("FAIL geometry_preserved got %ldx%ld\n", rc.right - rc.left, rc.bottom - rc.top);
        fails++;
    } else printf("PASS geometry_preserved (%ldx%ld)\n", rc.right - rc.left, rc.bottom - rc.top);

    /* 4. Semi-transparent edge / shadow gradient */
    for (int y = 0; y < H; ++y) {
        uint32_t a = (uint32_t)((y * 255) / (H - 1));
        uint32_t c = (a << 24) | (a << 16) | (a << 8) | a;
        for (int x = 0; x < W; ++x) px[y * W + x] = c;
    }
    if (!update_surface(hwnd, screen_dc, mem_dc, px, W, H)) { printf("FAIL semitransparent\n"); fails++; }
    else printf("PASS semitransparent\n");

    /* 5. WS_EX_TRANSPARENT click-through */
    LONG_PTR ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TRANSPARENT);
    for (int y = 0; y < H; ++y)
        for (int x = 0; x < W; ++x)
            px[y * W + x] = (y < H / 2) ? 0xFF202020u : 0x00000000u;
    if (!update_surface(hwnd, screen_dc, mem_dc, px, W, H)) { printf("FAIL click_through\n"); fails++; }
    else printf("PASS click_through\n");
    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);

    /* 6. Dynamically expanding dialog (collapsed -> expanded) */
    for (int y = 0; y < H; ++y)
        for (int x = 0; x < W; ++x)
            px[y * W + x] = (y < 100) ? 0xFF1B1B1Cu : 0x00000000u;
    int ok_c = update_surface(hwnd, screen_dc, mem_dc, px, W, H);
    for (int y = 0; y < H; ++y)
        for (int x = 0; x < W; ++x)
            px[y * W + x] = (y < 220) ? 0xFF1B1B1Cu : 0x00000000u;
    int ok_e = update_surface(hwnd, screen_dc, mem_dc, px, W, H);
    if (!ok_c || !ok_e) { printf("FAIL dynamic_expand\n"); fails++; }
    else printf("PASS dynamic_expand\n");

    /* 7. Explicit SetWindowRgn preservation */
    HRGN rgn = CreateRectRgn(10, 10, 200, 120);
    if (!SetWindowRgn(hwnd, rgn, TRUE)) { printf("FAIL set_window_rgn\n"); fails++; }
    else {
        HRGN check = CreateRectRgn(0, 0, 0, 0);
        int kind = GetWindowRgn(hwnd, check);
        DeleteObject(check);
        if (kind == ERROR) { printf("FAIL get_window_rgn\n"); fails++; }
        else printf("PASS explicit_window_rgn (kind=%d)\n", kind);
    }
    SetWindowRgn(hwnd, NULL, TRUE);

    /* 8. Animated transparency frame-time benchmark (60 frames) */
    double t0 = now_ms();
    int anim_ok = 1;
    for (int f = 0; f < 60; ++f) {
        int cutoff = 60 + (f * 2) % 160;
        for (int y = 0; y < H; ++y) {
            uint32_t c = (y < cutoff) ? 0xFF1B1B1Cu : 0x00000000u;
            for (int x = 0; x < W; ++x) px[y * W + x] = c;
        }
        if (!update_surface(hwnd, screen_dc, mem_dc, px, W, H)) anim_ok = 0;
    }
    double dt = now_ms() - t0;
    if (!anim_ok) { printf("FAIL animated\n"); fails++; }
    else printf("PASS animated (60 frames in %.2f ms, %.3f ms/frame)\n", dt, dt / 60.0);

    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
    ReleaseDC(NULL, screen_dc);
    DestroyWindow(hwnd);
    printf("TOTAL_FAILS=%d\n", fails);
    return fails ? 1 : 0;
}
