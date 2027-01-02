/*
 * Minimal GPU-rendered (D3D11 + DXGI) transparent overlay reproducer.
 *
 * Tests D3D11 backbuffer alpha preservation through:
 *   1. D3D11 render target / backbuffer (staging readback)
 *   2. DXGI swapchain (DXGI_FORMAT_B8G8R8A8_UNORM)
 *   3. DwmEnableBlurBehindWindow + DwmExtendFrameIntoClientArea
 *   4. X11 window visual depth (queried externally via xwininfo / XGetImage)
 *
 * Usage: win32_dwm_d3d11_alpha_test.exe [hold_ms]
 * Does NOT assume black pixels are transparent; prints exact RGBA readback.
 */

#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#include <windows.h>
#include <dwmapi.h>
#include <d3d11.h>
#include <dxgi1_2.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>

static LRESULT CALLBACK wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

static void print_alpha_mode(const char *label, DXGI_ALPHA_MODE mode)
{
    const char *name = "UNKNOWN";
    switch (mode) {
    case DXGI_ALPHA_MODE_UNSPECIFIED: name = "UNSPECIFIED"; break;
    case DXGI_ALPHA_MODE_PREMULTIPLIED: name = "PREMULTIPLIED"; break;
    case DXGI_ALPHA_MODE_STRAIGHT: name = "STRAIGHT"; break;
    case DXGI_ALPHA_MODE_IGNORE: name = "IGNORE"; break;
    default: break;
    }
    printf("%s: %s (%d)\n", label, name, (int)mode);
}

int main(int argc, char **argv)
{
    DWORD hold_ms = (argc > 1) ? (DWORD)strtoul(argv[1], NULL, 10) : 2500;

    WNDCLASSW wc = {0};
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"RillDwmD3D11AlphaTest";
    wc.hbrBackground = CreateSolidBrush(RGB(0, 180, 216)); /* cyan backdrop helper */
    RegisterClassW(&wc);

    /* Solid cyan backdrop behind the overlay */
    HWND h_bg = CreateWindowExW(
        0, wc.lpszClassName, L"RILL_D3D11_BACKDROP",
        WS_POPUP | WS_VISIBLE,
        100, 100, 320, 240, NULL, NULL, wc.hInstance, NULL);

    /* Overlay window with DWM transparency requested */
    HWND h_ov = CreateWindowExW(
        WS_EX_TOPMOST, wc.lpszClassName, L"RILL_D3D11_OVERLAY",
        WS_POPUP | WS_VISIBLE,
        140, 140, 240, 160, NULL, NULL, wc.hInstance, NULL);

    DWM_BLURBEHIND bb = { DWM_BB_ENABLE, TRUE, NULL, FALSE };
    HRESULT hr_bb = DwmEnableBlurBehindWindow(h_ov, &bb);
    MARGINS m = { -1, -1, -1, -1 };
    HRESULT hr_ext = DwmExtendFrameIntoClientArea(h_ov, &m);
    printf("DwmEnableBlurBehindWindow: hr=0x%08lx\n", (unsigned long)hr_bb);
    printf("DwmExtendFrameIntoClientArea(-1): hr=0x%08lx\n", (unsigned long)hr_ext);

    /* Create D3D11 device + swapchain for overlay */
    DXGI_SWAP_CHAIN_DESC sd;
    ZeroMemory(&sd, sizeof(sd));
    sd.BufferCount = 2;
    sd.BufferDesc.Width = 240;
    sd.BufferDesc.Height = 160;
    sd.BufferDesc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
    sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    sd.OutputWindow = h_ov;
    sd.SampleDesc.Count = 1;
    sd.Windowed = TRUE;
    sd.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;

    D3D_DRIVER_TYPE drv_type = D3D_DRIVER_TYPE_HARDWARE;
    const char *warp_env = getenv("RILL_USE_WARP");
    if (warp_env && warp_env[0] == '1') {
        drv_type = D3D_DRIVER_TYPE_WARP;
        printf("Renderer: D3D_DRIVER_TYPE_WARP (software)\n");
    } else {
        printf("Renderer: D3D_DRIVER_TYPE_HARDWARE\n");
    }

    D3D_FEATURE_LEVEL fl_out = 0;
    ID3D11Device *dev = NULL;
    ID3D11DeviceContext *ctx = NULL;
    IDXGISwapChain *sc = NULL;

    HRESULT hr = D3D11CreateDeviceAndSwapChain(
        NULL, drv_type, NULL, 0, NULL, 0,
        D3D11_SDK_VERSION, &sd, &sc, &dev, &fl_out, &ctx);
    printf("D3D11CreateDeviceAndSwapChain: hr=0x%08lx fl=0x%x\n",
           (unsigned long)hr, (unsigned)fl_out);
    if (FAILED(hr) || !sc || !dev || !ctx) {
        fprintf(stderr, "FATAL: failed to create D3D11 device/swapchain\n");
        return 1;
    }

    /* Check DXGI_SWAP_CHAIN_DESC1 if supported */
    IDXGISwapChain1 *sc1 = NULL;
    if (SUCCEEDED(IDXGISwapChain_QueryInterface(sc, &IID_IDXGISwapChain1, (void **)&sc1)) && sc1) {
        DXGI_SWAP_CHAIN_DESC1 sd1;
        if (SUCCEEDED(IDXGISwapChain1_GetDesc1(sc1, &sd1))) {
            printf("DXGI Format: %d (B8G8R8A8_UNORM=%d)\n",
                   (int)sd1.Format, (int)DXGI_FORMAT_B8G8R8A8_UNORM);
            print_alpha_mode("DXGI AlphaMode", sd1.AlphaMode);
        }
        IDXGISwapChain1_Release(sc1);
    }

    /* Clear backbuffer to completely transparent (RGBA = 0,0,0,0) */
    ID3D11Texture2D *bbuf = NULL;
    ID3D11RenderTargetView *rtv = NULL;
    hr = IDXGISwapChain_GetBuffer(sc, 0, &IID_ID3D11Texture2D, (void **)&bbuf);
    if (FAILED(hr)) {
        fprintf(stderr, "FATAL: GetBuffer hr=0x%08lx\n", (unsigned long)hr);
        return 1;
    }
    hr = ID3D11Device_CreateRenderTargetView(dev, (ID3D11Resource *)bbuf, NULL, &rtv);
    if (FAILED(hr)) {
        fprintf(stderr, "FATAL: CreateRenderTargetView hr=0x%08lx\n", (unsigned long)hr);
        return 1;
    }

    float clear_transparent[4] = { 0.0f, 0.0f, 0.0f, 0.0f };
    ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv, clear_transparent);

    /* Read back backbuffer pixel (120, 80) via staging texture BEFORE Present */
    D3D11_TEXTURE2D_DESC td;
    ID3D11Texture2D_GetDesc(bbuf, &td);
    td.Usage = D3D11_USAGE_STAGING;
    td.BindFlags = 0;
    td.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    td.MiscFlags = 0;
    ID3D11Texture2D *staging = NULL;
    hr = ID3D11Device_CreateTexture2D(dev, &td, NULL, &staging);
    if (SUCCEEDED(hr) && staging) {
        ID3D11DeviceContext_CopyResource(ctx, (ID3D11Resource *)staging, (ID3D11Resource *)bbuf);
        D3D11_MAPPED_SUBRESOURCE map;
        hr = ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)staging, 0, D3D11_MAP_READ, 0, &map);
        if (SUCCEEDED(hr)) {
            const uint8_t *p = (const uint8_t *)map.pData + 80 * map.RowPitch + 120 * 4;
            printf("BACKBUFFER_READBACK(120,80): B=%u G=%u R=%u A=%u\n",
                   p[0], p[1], p[2], p[3]);
            ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)staging, 0);
        }
        ID3D11Texture2D_Release(staging);
    }

    HRESULT hr_pres = IDXGISwapChain_Present(sc, 1, 0);
    printf("Present(transparent clear): hr=0x%08lx\n", (unsigned long)hr_pres);
    fflush(stdout);

    DWORD start = GetTickCount();
    MSG msg;
    while (GetTickCount() - start < hold_ms) {
        while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        /* Re-present periodically so compositor has live frames */
        ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv, clear_transparent);
        IDXGISwapChain_Present(sc, 1, 0);
        Sleep(16);
    }

    ID3D11RenderTargetView_Release(rtv);
    ID3D11Texture2D_Release(bbuf);
    IDXGISwapChain_Release(sc);
    ID3D11DeviceContext_Release(ctx);
    ID3D11Device_Release(dev);
    DestroyWindow(h_ov);
    DestroyWindow(h_bg);
    return 0;
}
