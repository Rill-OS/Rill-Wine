#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <stdint.h>

static double now_ms(void) {
    LARGE_INTEGER f, c;
    QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&c);
    return (double)c.QuadPart * 1000.0 / (double)f.QuadPart;
}

static void bench_res(int W, int H, int frames, const char *label) {
    WNDCLASSW wc = {0};
    wc.lpfnWndProc = DefWindowProcW;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"RillLayeredPerf";
    RegisterClassW(&wc);

    HWND hwnd = CreateWindowExW(WS_EX_LAYERED, wc.lpszClassName, L"RillLayeredPerf",
        WS_POPUP | WS_VISIBLE, 0, 0, W, H, NULL, NULL, wc.hInstance, NULL);
    BITMAPINFO bmi = {0};
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = W;
    bmi.bmiHeader.biHeight = -H;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    void *bits = NULL;
    HDC sdc = GetDC(NULL);
    HDC mdc = CreateCompatibleDC(sdc);
    HBITMAP bmp = CreateDIBSection(sdc, &bmi, DIB_RGB_COLORS, &bits, NULL, 0);
    HGDIOBJ old = SelectObject(mdc, bmp);
    uint32_t *px = (uint32_t *)bits;

    /* Fill opaque frame with an interior transparent hole (tests hole preservation) */
    for (int y = 0; y < H; ++y) {
        for (int x = 0; x < W; ++x) {
            int in_hole = (x > W/3 && x < 2*W/3 && y > H/3 && y < 2*H/3);
            px[y * W + x] = in_hole ? 0x00000000u : 0xFF1B1B1Cu;
        }
    }

    POINT src = {0, 0}, dst = {0, 0};
    SIZE sz = {W, H};
    BLENDFUNCTION bf = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};

    double t0 = now_ms();
    for (int i = 0; i < frames; ++i) {
        UpdateLayeredWindow(hwnd, sdc, &dst, &sz, mdc, &src, 0, &bf, ULW_ALPHA);
    }
    double dt = now_ms() - t0;
    printf("%s (%dx%d, %d frames, hole): total=%.2f ms avg=%.3f ms/frame\n",
        label, W, H, frames, dt, dt / frames);

    SelectObject(mdc, old);
    DeleteObject(bmp);
    DeleteDC(mdc);
    ReleaseDC(NULL, sdc);
    DestroyWindow(hwnd);
}

int main(void) {
    bench_res(1920, 1080, 10, "1080p");
    bench_res(3840, 2160, 5, "4K");
    return 0;
}
