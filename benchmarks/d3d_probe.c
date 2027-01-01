/*
 * Repeatable D3D9 / D3D11 / D3D12 + DXGI host GPU probe & clear-loop benchmark.
 * Tests real device creation, adapter enumeration, and command submission timing
 * against the Wine build's graphics stack (wined3d / Vulkan / DXVK / vkd3d).
 *
 * Compile:
 *   x86_64-w64-mingw32-gcc -O2 benchmarks/d3d_probe.c \
 *       -o benchmarks/tmp/d3d_probe_x64.exe -ld3d9 -ld3d11 -ldxgi -ld3d12 -lole32 -luuid
 */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <d3d9.h>
#include <d3d11.h>
#include <dxgi.h>
#include <d3d12.h>
#include <stdio.h>

static double now_ms(LARGE_INTEGER freq, LARGE_INTEGER t0, LARGE_INTEGER t1) {
    return (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
}

static int probe_dxgi(void) {
    IDXGIFactory1 *factory = NULL;
    IDXGIAdapter1 *adapter = NULL;
    HRESULT hr = CreateDXGIFactory1(&IID_IDXGIFactory1, (void **)&factory);
    UINT i = 0;
    if (FAILED(hr) || !factory) {
        printf("DXGI=FAIL hr=0x%08lx\n", (unsigned long)hr);
        return 1;
    }
    while (IDXGIFactory1_EnumAdapters1(factory, i, &adapter) == S_OK) {
        DXGI_ADAPTER_DESC1 desc;
        if (SUCCEEDED(IDXGIAdapter1_GetDesc1(adapter, &desc))) {
            printf("DXGI_ADAPTER[%u] vendor=0x%04x device=0x%04x vram_mib=%llu desc=\"%ls\"\n",
                   i, desc.VendorId, desc.DeviceId,
                   (unsigned long long)(desc.DedicatedVideoMemory / (1024 * 1024)),
                   desc.Description);
        }
        IDXGIAdapter1_Release(adapter);
        i++;
    }
    IDXGIFactory1_Release(factory);
    printf("DXGI=OK adapters=%u\n", i);
    return 0;
}

static int probe_d3d9(LARGE_INTEGER freq) {
    LARGE_INTEGER t0, t1;
    IDirect3D9 *d3d;
    D3DADAPTER_IDENTIFIER9 ident;
    HRESULT hr;
    QueryPerformanceCounter(&t0);
    d3d = Direct3DCreate9(D3D_SDK_VERSION);
    QueryPerformanceCounter(&t1);
    if (!d3d) {
        printf("D3D9=FAIL Direct3DCreate9 returned NULL\n");
        return 1;
    }
    hr = IDirect3D9_GetAdapterIdentifier(d3d, D3DADAPTER_DEFAULT, 0, &ident);
    if (SUCCEEDED(hr)) {
        printf("D3D9=OK init_ms=%.2f vendor=0x%04lx device=0x%04lx desc=\"%s\"\n",
               now_ms(freq, t0, t1),
               (unsigned long)ident.VendorId,
               (unsigned long)ident.DeviceId,
               ident.Description);
    } else {
        printf("D3D9=PARTIAL init_ms=%.2f ident_hr=0x%08lx\n",
               now_ms(freq, t0, t1), (unsigned long)hr);
    }
    IDirect3D9_Release(d3d);
    return 0;
}

static int probe_d3d11(LARGE_INTEGER freq) {
    LARGE_INTEGER t0, t1;
    ID3D11Device *dev = NULL;
    ID3D11DeviceContext *ctx = NULL;
    D3D_FEATURE_LEVEL fl = 0;
    D3D_FEATURE_LEVEL levels[] = { D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1 };
    HRESULT hr;
    QueryPerformanceCounter(&t0);
    hr = D3D11CreateDevice(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0, levels, 3,
                           D3D11_SDK_VERSION, &dev, &fl, &ctx);
    QueryPerformanceCounter(&t1);
    if (FAILED(hr) || !dev) {
        printf("D3D11=FAIL hr=0x%08lx init_ms=%.2f\n", (unsigned long)hr, now_ms(freq, t0, t1));
        return 1;
    }
    /* Measure offscreen render-target clear loop on host GPU */
    {
        D3D11_TEXTURE2D_DESC td = {0};
        ID3D11Texture2D *tex = NULL;
        ID3D11RenderTargetView *rtv = NULL;
        LARGE_INTEGER c0, c1;
        int i;
        const int ITERS = 200;
        FLOAT color[4] = { 0.1f, 0.4f, 0.8f, 1.0f };
        td.Width = 1280;
        td.Height = 720;
        td.MipLevels = 1;
        td.ArraySize = 1;
        td.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        td.SampleDesc.Count = 1;
        td.Usage = D3D11_USAGE_DEFAULT;
        td.BindFlags = D3D11_BIND_RENDER_TARGET;
        if (SUCCEEDED(ID3D11Device_CreateTexture2D(dev, &td, NULL, &tex)) &&
            SUCCEEDED(ID3D11Device_CreateRenderTargetView(dev, (ID3D11Resource *)tex, NULL, &rtv))) {
            ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv, color);
            ID3D11DeviceContext_Flush(ctx);
            QueryPerformanceCounter(&c0);
            for (i = 0; i < ITERS; ++i) {
                color[0] = (FLOAT)(i & 255) / 255.0f;
                ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv, color);
            }
            ID3D11DeviceContext_Flush(ctx);
            QueryPerformanceCounter(&c1);
            printf("D3D11=OK init_ms=%.2f feature_level=0x%x clear_200x1280x720_ms=%.2f\n",
                   now_ms(freq, t0, t1), (unsigned)fl, now_ms(freq, c0, c1));
        } else {
            printf("D3D11=OK init_ms=%.2f feature_level=0x%x clear_bench=SKIPPED\n",
                   now_ms(freq, t0, t1), (unsigned)fl);
        }
        if (rtv) ID3D11RenderTargetView_Release(rtv);
        if (tex) ID3D11Texture2D_Release(tex);
    }
    if (ctx) ID3D11DeviceContext_Release(ctx);
    ID3D11Device_Release(dev);
    return 0;
}

static int probe_d3d12(LARGE_INTEGER freq) {
    LARGE_INTEGER t0, t1;
    ID3D12Device *dev = NULL;
    HRESULT hr;
    QueryPerformanceCounter(&t0);
    hr = D3D12CreateDevice(NULL, D3D_FEATURE_LEVEL_11_0, &IID_ID3D12Device, (void **)&dev);
    QueryPerformanceCounter(&t1);
    if (FAILED(hr) || !dev) {
        printf("D3D12=FAIL hr=0x%08lx init_ms=%.2f\n", (unsigned long)hr, now_ms(freq, t0, t1));
        return 1;
    }
    printf("D3D12=OK init_ms=%.2f\n", now_ms(freq, t0, t1));
    ID3D12Device_Release(dev);
    return 0;
}

int main(void) {
    LARGE_INTEGER freq;
    QueryPerformanceFrequency(&freq);
    probe_dxgi();
    probe_d3d9(freq);
    probe_d3d11(freq);
    probe_d3d12(freq);
    return 0;
}
