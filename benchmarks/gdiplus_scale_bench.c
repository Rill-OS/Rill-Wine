/*
 * Minimal Win64/Win32 GDI+ bilinear scaling micro-benchmark.
 * Used to measure unmodified WineHQ wine-11.23 vs patched Rill-Wine
 * (0001-staging-gdiplus-remove-ceilf-floorf-bilinear.patch).
 *
 * Compile:
 *   x86_64-w64-mingw32-gcc -O2 benchmarks/gdiplus_scale_bench.c \
 *       -o benchmarks/bin/gdiplus_scale_bench_x64.exe -lgdiplus -lgdi32 -lole32
 *   i686-w64-mingw32-gcc -O2 benchmarks/gdiplus_scale_bench.c \
 *       -o benchmarks/bin/gdiplus_scale_bench_x86.exe -lgdiplus -lgdi32 -lole32
 */
#include <windows.h>
#include <stdio.h>

typedef ULONG_PTR GdiplusToken;
typedef int GpStatus;

typedef struct {
    UINT32 GdiplusVersion;
    void *DebugEventCallback;
    BOOL SuppressBackgroundThread;
    BOOL SuppressExternalCodecs;
} GdiplusStartupInput;

typedef void GpBitmap;
typedef void GpGraphics;

#define PixelFormat32bppARGB 0x26200A
#define InterpolationModeBilinear 3
#define UnitPixel 2

extern GpStatus WINAPI GdiplusStartup(GdiplusToken*, const GdiplusStartupInput*, void*);
extern void WINAPI GdiplusShutdown(GdiplusToken);
extern GpStatus WINAPI GdipCreateBitmapFromScan0(INT, INT, INT, INT, BYTE*, GpBitmap**);
extern GpStatus WINAPI GdipGetImageGraphicsContext(GpBitmap*, GpGraphics**);
extern GpStatus WINAPI GdipSetInterpolationMode(GpGraphics*, INT);
extern GpStatus WINAPI GdipDrawImageRectRectI(GpGraphics*, GpBitmap*, INT, INT, INT, INT, INT, INT, INT, INT, INT, void*, void*, void*);
extern GpStatus WINAPI GdipDeleteGraphics(GpGraphics*);
extern GpStatus WINAPI GdipDisposeImage(GpBitmap*);

int main(void) {
    GdiplusStartupInput in = { 1, NULL, FALSE, FALSE };
    GdiplusToken tok = 0;
    GpBitmap *src = NULL, *dst = NULL;
    GpGraphics *gfx = NULL;
    const int SW = 512, SH = 512, DW = 1024, DH = 1024, ITERS = 20;
    DWORD t0, t1;
    int i;

    if (GdiplusStartup(&tok, &in, NULL) != 0) {
        fprintf(stderr, "GdiplusStartup failed\n");
        return 1;
    }

    if (GdipCreateBitmapFromScan0(SW, SH, 0, PixelFormat32bppARGB, NULL, &src) != 0 ||
        GdipCreateBitmapFromScan0(DW, DH, 0, PixelFormat32bppARGB, NULL, &dst) != 0 ||
        GdipGetImageGraphicsContext(dst, &gfx) != 0) {
        fprintf(stderr, "Bitmap/Graphics creation failed\n");
        GdiplusShutdown(tok);
        return 2;
    }

    GdipSetInterpolationMode(gfx, InterpolationModeBilinear);

    /* Warmup */
    GdipDrawImageRectRectI(gfx, src, 0, 0, DW, DH, 0, 0, SW, SH, UnitPixel, NULL, NULL, NULL);

    t0 = GetTickCount();
    for (i = 0; i < ITERS; ++i) {
        GdipDrawImageRectRectI(gfx, src, 0, 0, DW, DH, 0, 0, SW, SH, UnitPixel, NULL, NULL, NULL);
    }
    t1 = GetTickCount();

    printf("GDIPLUS_BILINEAR_MS=%lu ITERS=%d SRC=%dx%d DST=%dx%d\n",
           (unsigned long)(t1 - t0), ITERS, SW, SH, DW, DH);

    GdipDeleteGraphics(gfx);
    GdipDisposeImage(dst);
    GdipDisposeImage(src);
    GdiplusShutdown(tok);
    return 0;
}
