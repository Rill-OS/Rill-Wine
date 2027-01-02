/*
 * Problem B: DXGI AlphaMode & Swapchain Creation Matrix
 *
 * Tests:
 *   - CreateSwapChain (legacy DXGI_SWAP_CHAIN_DESC)
 *   - CreateSwapChainForHwnd (UNSPECIFIED, IGNORE, PREMULTIPLIED, STRAIGHT)
 *   - CreateSwapChainForComposition (UNSPECIFIED, IGNORE, PREMULTIPLIED, STRAIGHT)
 *
 * Writes three exact regions into a 256x128 DXGI_FORMAT_B8G8R8A8_UNORM backbuffer:
 *   - (32, 32)   : genuine opaque black   BGRA = (0, 0, 0, 255)
 *   - (192, 32)  : fully transparent      BGRA = (0, 0, 0, 0)
 *   - (128, 96)  : semi-transparent red   BGRA = (0, 0, 128, 128) (premultiplied)
 *
 * Reports requested AlphaMode, returned AlphaMode, HRESULTs, and backbuffer readback.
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
#include <string.h>

static const char *alpha_name(DXGI_ALPHA_MODE m)
{
    switch (m) {
    case DXGI_ALPHA_MODE_UNSPECIFIED:   return "UNSPECIFIED(0)";
    case DXGI_ALPHA_MODE_PREMULTIPLIED: return "PREMULTIPLIED(1)";
    case DXGI_ALPHA_MODE_STRAIGHT:      return "STRAIGHT(2)";
    case DXGI_ALPHA_MODE_IGNORE:        return "IGNORE(3)";
    default:                            return "UNKNOWN";
    }
}

static LRESULT CALLBACK wp(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return DefWindowProcW(h, m, w, l);
}

static void fill_and_verify(ID3D11Device *dev, ID3D11DeviceContext *ctx, IDXGISwapChain *sc, const char *tag)
{
    ID3D11Texture2D *bbuf = NULL;
    HRESULT hr = IDXGISwapChain_GetBuffer(sc, 0, &IID_ID3D11Texture2D, (void **)&bbuf);
    if (FAILED(hr) || !bbuf) {
        printf("  [%s] GetBuffer failed hr=0x%08lx\n", tag, (unsigned long)hr);
        return;
    }

    D3D11_TEXTURE2D_DESC td;
    ID3D11Texture2D_GetDesc(bbuf, &td);

    /* CPU-side BGRA pattern */
    uint8_t *buf = (uint8_t *)malloc(td.Width * td.Height * 4);
    if (buf) {
        for (UINT y = 0; y < td.Height; ++y) {
            for (UINT x = 0; x < td.Width; ++x) {
                uint8_t *p = buf + (y * td.Width + x) * 4;
                if (y < td.Height / 2) {
                    if (x < td.Width / 2) {
                        /* Opaque black */
                        p[0] = 0; p[1] = 0; p[2] = 0; p[3] = 255;
                    } else {
                        /* Fully transparent */
                        p[0] = 0; p[1] = 0; p[2] = 0; p[3] = 0;
                    }
                } else {
                    /* Premultiplied semi-transparent red */
                    p[0] = 0; p[1] = 0; p[2] = 128; p[3] = 128;
                }
            }
        }
        ID3D11DeviceContext_UpdateSubresource(ctx, (ID3D11Resource *)bbuf, 0, NULL, buf, td.Width * 4, 0);
        free(buf);
    }

    /* Staging readback */
    td.Usage = D3D11_USAGE_STAGING;
    td.BindFlags = 0;
    td.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    td.MiscFlags = 0;
    ID3D11Texture2D *stg = NULL;
    if (SUCCEEDED(ID3D11Device_CreateTexture2D(dev, &td, NULL, &stg)) && stg) {
        ID3D11DeviceContext_CopyResource(ctx, (ID3D11Resource *)stg, (ID3D11Resource *)bbuf);
        D3D11_MAPPED_SUBRESOURCE map;
        if (SUCCEEDED(ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)stg, 0, D3D11_MAP_READ, 0, &map))) {
            const uint8_t *p1 = (const uint8_t *)map.pData + 32 * map.RowPitch + 32 * 4;
            const uint8_t *p2 = (const uint8_t *)map.pData + 32 * map.RowPitch + 192 * 4;
            const uint8_t *p3 = (const uint8_t *)map.pData + 96 * map.RowPitch + 128 * 4;
            printf("  [%s] readback: black=(%u,%u,%u,A=%u) transp=(%u,%u,%u,A=%u) red50=(%u,%u,%u,A=%u)\n",
                   tag,
                   p1[2], p1[1], p1[0], p1[3],
                   p2[2], p2[1], p2[0], p2[3],
                   p3[2], p3[1], p3[0], p3[3]);
            ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)stg, 0);
        }
        ID3D11Texture2D_Release(stg);
    }

    HRESULT hr_p = IDXGISwapChain_Present(sc, 0, 0);
    printf("  [%s] Present hr=0x%08lx\n", tag, (unsigned long)hr_p);
    ID3D11Texture2D_Release(bbuf);
}

int main(void)
{
    WNDCLASSW wc = {0};
    wc.lpfnWndProc = wp;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"RillDxgiAlphaMatrix";
    RegisterClassW(&wc);

    HWND hwnd = CreateWindowExW(0, wc.lpszClassName, L"RILL_ALPHA_MATRIX",
                                WS_POPUP | WS_VISIBLE, 100, 100, 256, 128,
                                NULL, NULL, wc.hInstance, NULL);
    DWM_BLURBEHIND bb = { DWM_BB_ENABLE, TRUE, NULL, FALSE };
    DwmEnableBlurBehindWindow(hwnd, &bb);

    ID3D11Device *dev = NULL;
    ID3D11DeviceContext *ctx = NULL;
    D3D_FEATURE_LEVEL fl = 0;
    D3D_DRIVER_TYPE drv_type = D3D_DRIVER_TYPE_HARDWARE;
    const char *warp_env = getenv("RILL_USE_WARP");
    if (warp_env && warp_env[0] == '1') {
        drv_type = D3D_DRIVER_TYPE_WARP;
        printf("Renderer: D3D_DRIVER_TYPE_WARP (software)\n");
    } else {
        printf("Renderer: D3D_DRIVER_TYPE_HARDWARE\n");
    }
    HRESULT hr = D3D11CreateDevice(NULL, drv_type, NULL, 0,
                                   NULL, 0, D3D11_SDK_VERSION, &dev, &fl, &ctx);
    if (FAILED(hr) || !dev) {
        fprintf(stderr, "D3D11CreateDevice failed hr=0x%08lx\n", (unsigned long)hr);
        return 1;
    }

    IDXGIDevice *dxgidev = NULL;
    IDXGIAdapter *adapter = NULL;
    IDXGIFactory2 *fac2 = NULL;
    ID3D11Device_QueryInterface(dev, &IID_IDXGIDevice, (void **)&dxgidev);
    IDXGIDevice_GetAdapter(dxgidev, &adapter);
    IDXGIAdapter_GetParent(adapter, &IID_IDXGIFactory2, (void **)&fac2);

    printf("=== 1. Legacy CreateSwapChain ===\n");
    {
        DXGI_SWAP_CHAIN_DESC sd;
        ZeroMemory(&sd, sizeof(sd));
        sd.BufferCount = 2;
        sd.BufferDesc.Width = 256;
        sd.BufferDesc.Height = 128;
        sd.BufferDesc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        sd.OutputWindow = hwnd;
        sd.SampleDesc.Count = 1;
        sd.Windowed = TRUE;
        sd.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
        IDXGISwapChain *sc = NULL;
        hr = IDXGIFactory2_CreateSwapChain(fac2, (IUnknown *)dev, &sd, &sc);
        printf("CreateSwapChain: hr=0x%08lx\n", (unsigned long)hr);
        if (SUCCEEDED(hr) && sc) {
            IDXGISwapChain1 *sc1 = NULL;
            if (SUCCEEDED(IDXGISwapChain_QueryInterface(sc, &IID_IDXGISwapChain1, (void **)&sc1)) && sc1) {
                DXGI_SWAP_CHAIN_DESC1 d1;
                if (SUCCEEDED(IDXGISwapChain1_GetDesc1(sc1, &d1)))
                    printf("  returned AlphaMode=%s Format=%d\n", alpha_name(d1.AlphaMode), (int)d1.Format);
                IDXGISwapChain1_Release(sc1);
            }
            fill_and_verify(dev, ctx, sc, "Legacy");
            IDXGISwapChain_Release(sc);
        }
    }

    DXGI_ALPHA_MODE modes[] = {
        DXGI_ALPHA_MODE_UNSPECIFIED,
        DXGI_ALPHA_MODE_IGNORE,
        DXGI_ALPHA_MODE_PREMULTIPLIED,
        DXGI_ALPHA_MODE_STRAIGHT,
    };

    printf("=== 2. CreateSwapChainForHwnd ===\n");
    for (int i = 0; i < 4; ++i) {
        DXGI_SWAP_CHAIN_DESC1 d1;
        ZeroMemory(&d1, sizeof(d1));
        d1.Width = 256;
        d1.Height = 128;
        d1.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        d1.SampleDesc.Count = 1;
        d1.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        d1.BufferCount = 2;
        d1.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
        d1.AlphaMode = modes[i];
        IDXGISwapChain1 *sc1 = NULL;
        hr = IDXGIFactory2_CreateSwapChainForHwnd(fac2, (IUnknown *)dev, hwnd, &d1, NULL, NULL, &sc1);
        printf("ForHwnd req=%s -> hr=0x%08lx", alpha_name(modes[i]), (unsigned long)hr);
        if (SUCCEEDED(hr) && sc1) {
            DXGI_SWAP_CHAIN_DESC1 out;
            if (SUCCEEDED(IDXGISwapChain1_GetDesc1(sc1, &out)))
                printf(" ret=%s Format=%d\n", alpha_name(out.AlphaMode), (int)out.Format);
            else
                printf("\n");
            fill_and_verify(dev, ctx, (IDXGISwapChain *)sc1, alpha_name(modes[i]));
            IDXGISwapChain1_Release(sc1);
        } else {
            printf("\n");
        }
    }

    printf("=== 3. CreateSwapChainForComposition ===\n");
    for (int i = 0; i < 4; ++i) {
        DXGI_SWAP_CHAIN_DESC1 d1;
        ZeroMemory(&d1, sizeof(d1));
        d1.Width = 256;
        d1.Height = 128;
        d1.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        d1.SampleDesc.Count = 1;
        d1.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        d1.BufferCount = 2;
        d1.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
        d1.AlphaMode = modes[i];
        IDXGISwapChain1 *sc1 = NULL;
        hr = IDXGIFactory2_CreateSwapChainForComposition(fac2, (IUnknown *)dev, &d1, NULL, &sc1);
        printf("ForComp req=%s -> hr=0x%08lx", alpha_name(modes[i]), (unsigned long)hr);
        if (SUCCEEDED(hr) && sc1) {
            DXGI_SWAP_CHAIN_DESC1 out;
            if (SUCCEEDED(IDXGISwapChain1_GetDesc1(sc1, &out)))
                printf(" ret=%s Format=%d\n", alpha_name(out.AlphaMode), (int)out.Format);
            else
                printf("\n");
            fill_and_verify(dev, ctx, (IDXGISwapChain *)sc1, alpha_name(modes[i]));
            IDXGISwapChain1_Release(sc1);
        } else {
            printf("\n");
        }
    }

    IDXGIFactory2_Release(fac2);
    IDXGIAdapter_Release(adapter);
    IDXGIDevice_Release(dxgidev);
    ID3D11DeviceContext_Release(ctx);
    ID3D11Device_Release(dev);
    DestroyWindow(hwnd);
    return 0;
}
