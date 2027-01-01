/*
 * Corrected Direct3D 11 graphical rendering benchmark for Rill-Wine.
 *
 * Fixes over v1:
 * - Checks EVERY HRESULT including Present, CreateVertexShader, CreatePixelShader,
 *   CreateBuffer, Map, and GetData.
 * - Tracks and reports failed/occluded presentations separately.
 * - Measures real GPU execution time via D3D11_QUERY_TIMESTAMP / TIMESTAMP_DISJOINT.
 * - Computes standard industry 1% low FPS (mean of the slowest 1% of frames).
 * - Supports sustained frame counts (default: 1000 frames).
 *
 * Compile:
 *   x86_64-w64-mingw32-gcc -O2 benchmarks/d3d11_render_bench.c \
 *       -o benchmarks/tmp/d3d11_render_bench_x64.exe \
 *       -ld3d11 -ldxgi -ld3dcompiler -lgdi32 -luser32 -lole32 -luuid
 */
#define COBJMACROS
#define INITGUID
#include <windows.h>
#include <d3d11.h>
#include <dxgi.h>
#include <d3dcompiler.h>
#include <stdio.h>
#include <stdlib.h>

static const char *VS_SRC =
    "struct VSOut { float4 pos : SV_POSITION; float2 uv : TEXCOORD0; };\n"
    "VSOut main(uint id : SV_VertexID) {\n"
    "  VSOut o;\n"
    "  o.uv = float2((id << 1) & 2, id & 2);\n"
    "  o.pos = float4(o.uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);\n"
    "  return o;\n"
    "}\n";

static const char *PS_SRC =
    "cbuffer FrameCB : register(b0) { float t; float3 pad; };\n"
    "float4 main(float4 pos : SV_POSITION, float2 uv : TEXCOORD0) : SV_TARGET {\n"
    "  float2 p = uv * 2.0 - 1.0;\n"
    "  float acc = 0.0;\n"
    "  for (int i = 0; i < 32; ++i) {\n"
    "    float a = t + (float)i * 0.1963;\n"
    "    float2 c = float2(cos(a), sin(a * 1.3)) * 0.6;\n"
    "    float d = length(p - c);\n"
    "    acc += 0.015 / (d + 0.05);\n"
    "  }\n"
    "  float3 col = 0.5 + 0.5 * cos(t + uv.xyx + float3(0.0, 2.0, 4.0));\n"
    "  return float4(col * saturate(acc * 0.25), 1.0);\n"
    "}\n";

static int cmp_double_desc(const void *a, const void *b) {
    double da = *(const double *)a, db = *(const double *)b;
    return (db > da) - (db < da);
}

static int cmp_double_asc(const void *a, const void *b) {
    double da = *(const double *)a, db = *(const double *)b;
    return (da > db) - (da < db);
}

static LRESULT CALLBACK wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    return DefWindowProcW(hwnd, msg, wp, lp);
}

#define CHECK_HR(expr, msg) do { \
    HRESULT _hr = (expr); \
    if (FAILED(_hr)) { \
        fprintf(stderr, "ERROR: %s failed hr=0x%08lx\n", (msg), (unsigned long)_hr); \
        rc = 1; \
        goto cleanup; \
    } \
} while (0)

int main(int argc, char **argv) {
    const int W = 1280, H = 720;
    const int FRAMES = (argc > 1 && atoi(argv[1]) > 0) ? atoi(argv[1]) : 1000;
    WNDCLASSW wc = {0};
    HWND hwnd = NULL;
    DXGI_SWAP_CHAIN_DESC scd = {0};
    IDXGISwapChain *swap = NULL;
    ID3D11Device *dev = NULL;
    ID3D11DeviceContext *ctx = NULL;
    ID3D11Texture2D *backbuf = NULL;
    ID3D11RenderTargetView *rtv = NULL;
    ID3DBlob *vsb = NULL, *psb = NULL, *err = NULL;
    ID3D11VertexShader *vs = NULL;
    ID3D11PixelShader *ps = NULL;
    ID3D11Buffer *cb = NULL;
    ID3D11Query *q_disjoint = NULL, *q_start = NULL, *q_end = NULL;
    IDXGIDevice *dxgi_dev = NULL;
    IDXGIAdapter *adapter = NULL;
    DXGI_ADAPTER_DESC adesc = {0};
    D3D_FEATURE_LEVEL fl = 0;
    D3D11_VIEWPORT vp = { 0, 0, (FLOAT)W, (FLOAT)H, 0.0f, 1.0f };
    D3D11_BUFFER_DESC cbd = { 16, D3D11_USAGE_DYNAMIC, D3D11_BIND_CONSTANT_BUFFER, D3D11_CPU_ACCESS_WRITE, 0, 0 };
    LARGE_INTEGER freq, init0, init1, f0, f1;
    double *frame_ms = NULL;
    unsigned long present_failures = 0, present_occluded = 0, map_failures = 0;
    double gpu_total_ms = -1.0;
    int gpu_disjoint = -1;
    int i, rc = 0;

    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&init0);

    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"RillD3D11BenchV2";
    if (!RegisterClassW(&wc)) { fprintf(stderr, "RegisterClassW failed\n"); return 1; }
    hwnd = CreateWindowExW(0, wc.lpszClassName, L"Rill-Wine D3D11 Bench v2",
                           WS_OVERLAPPEDWINDOW, 0, 0, W, H, NULL, NULL, wc.hInstance, NULL);
    if (!hwnd) { fprintf(stderr, "CreateWindowExW failed\n"); return 1; }
    ShowWindow(hwnd, SW_SHOW);

    scd.BufferCount = 2;
    scd.BufferDesc.Width = W;
    scd.BufferDesc.Height = H;
    scd.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    scd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    scd.OutputWindow = hwnd;
    scd.SampleDesc.Count = 1;
    scd.Windowed = TRUE;
    scd.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;

    CHECK_HR(D3D11CreateDeviceAndSwapChain(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0,
                                           NULL, 0, D3D11_SDK_VERSION, &scd,
                                           &swap, &dev, &fl, &ctx),
             "D3D11CreateDeviceAndSwapChain");

    if (SUCCEEDED(ID3D11Device_QueryInterface(dev, &IID_IDXGIDevice, (void **)&dxgi_dev)) &&
        SUCCEEDED(IDXGIDevice_GetAdapter(dxgi_dev, &adapter)) &&
        SUCCEEDED(IDXGIAdapter_GetDesc(adapter, &adesc))) {
        printf("ADAPTER_VENDOR=0x%04x ADAPTER_DEVICE=0x%04x ADAPTER_VRAM_MIB=%llu ADAPTER_DESC=\"%ls\"\n",
               adesc.VendorId, adesc.DeviceId,
               (unsigned long long)(adesc.DedicatedVideoMemory / (1024 * 1024)),
               adesc.Description);
    }

    CHECK_HR(IDXGISwapChain_GetBuffer(swap, 0, &IID_ID3D11Texture2D, (void **)&backbuf), "GetBuffer");
    CHECK_HR(ID3D11Device_CreateRenderTargetView(dev, (ID3D11Resource *)backbuf, NULL, &rtv), "CreateRTV");
    CHECK_HR(D3DCompile(VS_SRC, strlen(VS_SRC), "vs", NULL, NULL, "main", "vs_4_0", 0, 0, &vsb, &err), "D3DCompile(vs)");
    CHECK_HR(D3DCompile(PS_SRC, strlen(PS_SRC), "ps", NULL, NULL, "main", "ps_4_0", 0, 0, &psb, &err), "D3DCompile(ps)");
    CHECK_HR(ID3D11Device_CreateVertexShader(dev, ID3D10Blob_GetBufferPointer(vsb), ID3D10Blob_GetBufferSize(vsb), NULL, &vs), "CreateVS");
    CHECK_HR(ID3D11Device_CreatePixelShader(dev, ID3D10Blob_GetBufferPointer(psb), ID3D10Blob_GetBufferSize(psb), NULL, &ps), "CreatePS");
    CHECK_HR(ID3D11Device_CreateBuffer(dev, &cbd, NULL, &cb), "CreateBuffer");

    {
        D3D11_QUERY_DESC qd_dis = { D3D11_QUERY_TIMESTAMP_DISJOINT, 0 };
        D3D11_QUERY_DESC qd_ts  = { D3D11_QUERY_TIMESTAMP, 0 };
        ID3D11Device_CreateQuery(dev, &qd_dis, &q_disjoint);
        ID3D11Device_CreateQuery(dev, &qd_ts, &q_start);
        ID3D11Device_CreateQuery(dev, &qd_ts, &q_end);
    }

    ID3D11DeviceContext_OMSetRenderTargets(ctx, 1, &rtv, NULL);
    ID3D11DeviceContext_RSSetViewports(ctx, 1, &vp);
    ID3D11DeviceContext_IASetPrimitiveTopology(ctx, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    ID3D11DeviceContext_VSSetShader(ctx, vs, NULL, 0);
    ID3D11DeviceContext_PSSetShader(ctx, ps, NULL, 0);
    ID3D11DeviceContext_PSSetConstantBuffers(ctx, 0, 1, &cb);

    QueryPerformanceCounter(&init1);
    printf("INIT_MS=%.2f FEATURE_LEVEL=0x%x FRAMES=%d RES=%dx%d\n",
           (double)(init1.QuadPart - init0.QuadPart) * 1000.0 / (double)freq.QuadPart,
           (unsigned)fl, FRAMES, W, H);

    /* Warmup 30 frames to settle shader compilation and GPU clocks */
    for (i = 0; i < 30; ++i) {
        ID3D11DeviceContext_Draw(ctx, 3, 0);
        HRESULT pr = IDXGISwapChain_Present(swap, 0, 0);
        if (FAILED(pr)) present_failures++;
    }

    frame_ms = (double *)calloc((size_t)FRAMES, sizeof(double));
    if (!frame_ms) { rc = 2; goto cleanup; }

    if (q_disjoint && q_start && q_end) {
        ID3D11DeviceContext_Begin(ctx, (ID3D11Asynchronous *)q_disjoint);
        ID3D11DeviceContext_End(ctx, (ID3D11Asynchronous *)q_start);
    }

    for (i = 0; i < FRAMES; ++i) {
        D3D11_MAPPED_SUBRESOURCE ms;
        FLOAT data[4] = { (FLOAT)i * 0.03f, 0, 0, 0 };
        MSG msg;
        HRESULT hr_map, hr_pres;
        while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        QueryPerformanceCounter(&f0);
        hr_map = ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)cb, 0, D3D11_MAP_WRITE_DISCARD, 0, &ms);
        if (SUCCEEDED(hr_map)) {
            memcpy(ms.pData, data, sizeof(data));
            ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)cb, 0);
        } else {
            map_failures++;
        }
        ID3D11DeviceContext_Draw(ctx, 3, 0);
        hr_pres = IDXGISwapChain_Present(swap, 0, 0);
        QueryPerformanceCounter(&f1);
        if (FAILED(hr_pres)) {
            present_failures++;
        } else if (hr_pres == DXGI_STATUS_OCCLUDED) {
            present_occluded++;
        }
        frame_ms[i] = (double)(f1.QuadPart - f0.QuadPart) * 1000.0 / (double)freq.QuadPart;
    }

    if (q_disjoint && q_start && q_end) {
        D3D11_QUERY_DATA_TIMESTAMP_DISJOINT dis = {0};
        UINT64 ts0 = 0, ts1 = 0;
        ID3D11DeviceContext_End(ctx, (ID3D11Asynchronous *)q_end);
        ID3D11DeviceContext_End(ctx, (ID3D11Asynchronous *)q_disjoint);
        ID3D11DeviceContext_Flush(ctx);
        for (i = 0; i < 5000; ++i) {
            if (ID3D11DeviceContext_GetData(ctx, (ID3D11Asynchronous *)q_disjoint, &dis, sizeof(dis), 0) == S_OK &&
                ID3D11DeviceContext_GetData(ctx, (ID3D11Asynchronous *)q_start, &ts0, sizeof(ts0), 0) == S_OK &&
                ID3D11DeviceContext_GetData(ctx, (ID3D11Asynchronous *)q_end, &ts1, sizeof(ts1), 0) == S_OK) {
                gpu_disjoint = dis.Disjoint ? 1 : 0;
                if (!dis.Disjoint && dis.Frequency > 0 && ts1 >= ts0) {
                    gpu_total_ms = (double)(ts1 - ts0) * 1000.0 / (double)dis.Frequency;
                }
                break;
            }
            Sleep(1);
        }
    }

    {
        double sum = 0.0, slow_sum = 0.0;
        int slow_count = (FRAMES / 100) > 0 ? (FRAMES / 100) : 1;
        double *sorted_desc = (double *)malloc((size_t)FRAMES * sizeof(double));
        for (i = 0; i < FRAMES; ++i) sum += frame_ms[i];
        memcpy(sorted_desc, frame_ms, (size_t)FRAMES * sizeof(double));
        qsort(sorted_desc, (size_t)FRAMES, sizeof(double), cmp_double_desc);
        for (i = 0; i < slow_count; ++i) slow_sum += sorted_desc[i];
        free(sorted_desc);

        qsort(frame_ms, (size_t)FRAMES, sizeof(double), cmp_double_asc);
        double p50 = frame_ms[FRAMES / 2];
        double p95 = frame_ms[(int)(FRAMES * 0.95)];
        double p99 = frame_ms[(int)(FRAMES * 0.99)];
        double avg_ms = sum / (double)FRAMES;
        double avg_fps = avg_ms > 0 ? 1000.0 / avg_ms : 0.0;
        double slow_avg_ms = slow_sum / (double)slow_count;
        double low1_fps = slow_avg_ms > 0 ? 1000.0 / slow_avg_ms : 0.0;
        printf("AVG_FPS=%.2f LOW_1PCT_FPS=%.2f P50_MS=%.3f P95_MS=%.3f P99_MS=%.3f TOTAL_MS=%.2f GPU_TOTAL_MS=%.2f GPU_DISJOINT=%d PRESENT_FAILURES=%lu PRESENT_OCCLUDED=%lu MAP_FAILURES=%lu\n",
               avg_fps, low1_fps, p50, p95, p99, sum, gpu_total_ms, gpu_disjoint,
               present_failures, present_occluded, map_failures);
    }

cleanup:
    free(frame_ms);
    if (q_end) ID3D11Query_Release(q_end);
    if (q_start) ID3D11Query_Release(q_start);
    if (q_disjoint) ID3D11Query_Release(q_disjoint);
    if (cb) ID3D11Buffer_Release(cb);
    if (ps) ID3D11PixelShader_Release(ps);
    if (vs) ID3D11VertexShader_Release(vs);
    if (psb) ID3D10Blob_Release(psb);
    if (vsb) ID3D10Blob_Release(vsb);
    if (rtv) ID3D11RenderTargetView_Release(rtv);
    if (backbuf) ID3D11Texture2D_Release(backbuf);
    if (ctx) ID3D11DeviceContext_Release(ctx);
    if (dev) ID3D11Device_Release(dev);
    if (swap) IDXGISwapChain_Release(swap);
    if (adapter) IDXGIAdapter_Release(adapter);
    if (dxgi_dev) IDXGIDevice_Release(dxgi_dev);
    if (hwnd) DestroyWindow(hwnd);
    return rc;
}
