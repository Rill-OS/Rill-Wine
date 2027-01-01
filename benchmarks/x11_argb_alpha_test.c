/*
 * Minimal native X11 ARGB (depth=32) transparency test WITHOUT Wine.
 *
 * Creates a single 400x300 InputOutput window with a 32-bit TrueColor ARGB visual:
 *   - Top half (y = 0..149):    opaque dark gray 0xFF1B1B1C
 *   - Bottom half (y = 150..299): fully transparent 0x00000000
 *
 * Used to determine whether an XWayland compositor defect affects native X11
 * ARGB windows directly (independent of Wine).
 */

#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <unistd.h>

static const int WIN_W = 400;
static const int WIN_H = 300;

int main(void)
{
    Display *dpy = XOpenDisplay(NULL);
    if (!dpy) {
        fprintf(stderr, "XOpenDisplay failed\n");
        return 1;
    }
    int screen = DefaultScreen(dpy);
    XVisualInfo vinfo;
    if (!XMatchVisualInfo(dpy, screen, 32, TrueColor, &vinfo)) {
        fprintf(stderr, "No 32-bit TrueColor ARGB visual available\n");
        XCloseDisplay(dpy);
        return 2;
    }

    Colormap cmap = XCreateColormap(dpy, RootWindow(dpy, screen), vinfo.visual, AllocNone);
    XSetWindowAttributes attrs;
    memset(&attrs, 0, sizeof(attrs));
    attrs.colormap = cmap;
    attrs.border_pixel = 0;
    attrs.background_pixel = 0;

    Window win = XCreateWindow(
        dpy, RootWindow(dpy, screen),
        200, 200, WIN_W, WIN_H, 0,
        vinfo.depth, InputOutput, vinfo.visual,
        CWColormap | CWBorderPixel | CWBackPixel, &attrs);
    XStoreName(dpy, win, "RillNativeX11ArgbTest");

    XClassHint hint = { "RillNativeX11ArgbTest", "RillNativeX11ArgbTest" };
    XSetClassHint(dpy, win, &hint);

    XSelectInput(dpy, win, ExposureMask | KeyPressMask);
    XMapWindow(dpy, win);

    GC gc = XCreateGC(dpy, win, 0, NULL);
    uint32_t *pixels = malloc((size_t)WIN_W * WIN_H * 4);
    if (!pixels) {
        fprintf(stderr, "malloc failed\n");
        return 3;
    }
    for (int y = 0; y < WIN_H; ++y) {
        uint32_t c = (y < WIN_H / 2) ? 0xFF1B1B1Cu : 0x00000000u;
        for (int x = 0; x < WIN_W; ++x) {
            pixels[y * WIN_W + x] = c;
        }
    }
    XImage *img = XCreateImage(
        dpy, vinfo.visual, 32, ZPixmap, 0, (char *)pixels,
        WIN_W, WIN_H, 32, WIN_W * 4);

    XPutImage(dpy, win, gc, img, 0, 0, 0, 0, WIN_W, WIN_H);
    XFlush(dpy);

    /* Keep mapped for 6 seconds while exposing/redrawing so test harnesses can sample pixels. */
    for (int i = 0; i < 60; ++i) {
        while (XPending(dpy) > 0) {
            XEvent ev;
            XNextEvent(dpy, &ev);
            if (ev.type == Expose) {
                XPutImage(dpy, win, gc, img, 0, 0, 0, 0, WIN_W, WIN_H);
                XFlush(dpy);
            } else if (ev.type == KeyPress) {
                i = 60;
                break;
            }
        }
        usleep(100000);
    }

    XDestroyImage(img); /* frees pixels */
    XFreeGC(dpy, gc);
    XDestroyWindow(dpy, win);
    XFreeColormap(dpy, cmap);
    XCloseDisplay(dpy);
    return 0;
}
