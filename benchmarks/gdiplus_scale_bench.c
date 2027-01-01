/*
 * Deterministic Win64/Win32 GDI+ bilinear scaling benchmark & correctness probe.
 *
 * Improvements over v1:
 * - Deterministic non-blank ARGB source image (gradient + checkerboard + alpha)
 * - Checks every GDI+ API return status (fails non-zero on any error)
 * - Computes a 64-bit FNV-1a checksum of the rendered output bitmap to compare
 *   pixel-for-pixel equivalence between unmodified and patched gdiplus.dll
 * - Supports configurable iterations via argv[1] (default: 20)
 *
 * Compile:
 *   x86_64-w64-mingw32-gcc -O2 benchmarks/gdiplus_scale_bench.c \
 *       -o benchmarks/tmp/gdiplus_scale_bench_x64.exe -lgdiplus -lgdi32 -lole32
 *   i686-w64-mingw32-gcc -O2 benchmarks/gdiplus_scale_bench.c \
 *       -o benchmarks/tmp/gdiplus_scale_bench_x86.exe -lgdiplus -lgdi32 -lole32
 */
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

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

static uint64_t fnv1a_64(const uint8_t *data, size_t len) {
    uint64_t hash = 14695981039346656037ULL;
    size_t i;
    for (i = 0; i < len; ++i) {
        hash ^= (uint64_t)data[i];
        hash *= 1099511628211ULL;
    }
    return hash;
}

static void fill_deterministic_image(uint32_t *buf, int w, int h) {
    int x, y;
    for (y = 0; y < h; ++y) {
        for (x = 0; x < w; ++x) {
            uint8_t r = (uint8_t)((x * 255) / (w - 1));
            uint8_t g = (uint8_t)((y * 255) / (h - 1));
            uint8_t b = (uint8_t)(((x ^ y) * 17) & 0xff);
            uint8_t a = (uint8_t)(((x / 32) + (y / 32)) % 2 == 0 ? 255 : 192);
            buf[y * w + x] = ((uint32_t)a << 24) | ((uint32_t)r << 16) | ((uint32_t)g << 8) | b;
        }
    }
}

#define CHECK_GP(expr, msg) do { \
    GpStatus _st = (expr); \
    if (_st != 0) { \
        fprintf(stderr, "ERROR: %s failed with GpStatus=%d\n", (msg), _st); \
        rc = 1; \
        goto cleanup; \
    } \
} while (0)

int main(int argc, char **argv) {
    const int SW = 512, SH = 512, DW = 1024, DH = 1024;
    const int iters = (argc > 1 && atoi(argv[1]) > 0) ? atoi(argv[1]) : 20;
    const size_t src_bytes = (size_t)SW * SH * 4;
    const size_t dst_bytes = (size_t)DW * DH * 4;
    uint32_t *src_buf = NULL, *dst_buf = NULL;
    GdiplusStartupInput in = { 1, NULL, FALSE, FALSE };
    GdiplusToken tok = 0;
    GpBitmap *src = NULL, *dst = NULL;
    GpGraphics *gfx = NULL;
    LARGE_INTEGER freq, t0, t1;
    double elapsed_ms;
    uint64_t out_hash;
    int i, rc = 0;

    src_buf = (uint32_t *)calloc(1, src_bytes);
    dst_buf = (uint32_t *)calloc(1, dst_bytes);
    if (!src_buf || !dst_buf) {
        fprintf(stderr, "ERROR: Out of memory\n");
        free(src_buf);
        free(dst_buf);
        return 2;
    }

    fill_deterministic_image(src_buf, SW, SH);

    if (GdiplusStartup(&tok, &in, NULL) != 0) {
        fprintf(stderr, "ERROR: GdiplusStartup failed\n");
        free(src_buf);
        free(dst_buf);
        return 1;
    }

    CHECK_GP(GdipCreateBitmapFromScan0(SW, SH, SW * 4, PixelFormat32bppARGB, (BYTE *)src_buf, &src),
             "GdipCreateBitmapFromScan0(src)");
    CHECK_GP(GdipCreateBitmapFromScan0(DW, DH, DW * 4, PixelFormat32bppARGB, (BYTE *)dst_buf, &dst),
             "GdipCreateBitmapFromScan0(dst)");
    CHECK_GP(GdipGetImageGraphicsContext(dst, &gfx), "GdipGetImageGraphicsContext");
    CHECK_GP(GdipSetInterpolationMode(gfx, InterpolationModeBilinear), "GdipSetInterpolationMode");

    /* Warmup pass */
    CHECK_GP(GdipDrawImageRectRectI(gfx, src, 0, 0, DW, DH, 0, 0, SW, SH, UnitPixel, NULL, NULL, NULL),
             "GdipDrawImageRectRectI(warmup)");

    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&t0);
    for (i = 0; i < iters; ++i) {
        CHECK_GP(GdipDrawImageRectRectI(gfx, src, 0, 0, DW, DH, 0, 0, SW, SH, UnitPixel, NULL, NULL, NULL),
                 "GdipDrawImageRectRectI(loop)");
    }
    QueryPerformanceCounter(&t1);

    elapsed_ms = (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
    out_hash = fnv1a_64((const uint8_t *)dst_buf, dst_bytes);

    printf("GDIPLUS_BILINEAR_MS=%.2f ITERS=%d SRC=%dx%d DST=%dx%d OUT_FNV1A64=%016llx\n",
           elapsed_ms, iters, SW, SH, DW, DH, (unsigned long long)out_hash);

cleanup:
    if (gfx) GdipDeleteGraphics(gfx);
    if (dst) GdipDisposeImage(dst);
    if (src) GdipDisposeImage(src);
    GdiplusShutdown(tok);
    free(src_buf);
    free(dst_buf);
    return rc;
}
