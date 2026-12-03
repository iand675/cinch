/* Minimal portable headless EGL + OpenGL 3.3 Core context helper for `cinch/opengl` examples.
 * Works headlessly on Linux via Mesa EGL pbuffer / surfaceless + llvmpipe or hardware GPU.
 */
#include <EGL/egl.h>
#include <GL/gl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static EGLDisplay g_dpy = EGL_NO_DISPLAY;
static EGLContext g_ctx = EGL_NO_CONTEXT;
static EGLSurface g_surf = EGL_NO_SURFACE;
static int g_w = 0;
static int g_h = 0;

int64_t cinch_gl_headless_init(int32_t width, int32_t height) {
    g_w = width;
    g_h = height;
    g_dpy = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    if (g_dpy == EGL_NO_DISPLAY) return -1;
    EGLint major = 0, minor = 0;
    if (!eglInitialize(g_dpy, &major, &minor)) return -2;
    if (!eglBindAPI(EGL_OPENGL_API)) return -3;

    const EGLint cfg_attrs[] = {
        EGL_SURFACE_TYPE, EGL_PBUFFER_BIT,
        EGL_BLUE_SIZE, 8,
        EGL_GREEN_SIZE, 8,
        EGL_RED_SIZE, 8,
        EGL_ALPHA_SIZE, 8,
        EGL_DEPTH_SIZE, 24,
        EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT,
        EGL_NONE
    };
    EGLConfig cfg;
    EGLint num_cfg = 0;
    if (!eglChooseConfig(g_dpy, cfg_attrs, &cfg, 1, &num_cfg) || num_cfg == 0) return -4;

    const EGLint pbuf_attrs[] = {
        EGL_WIDTH, width,
        EGL_HEIGHT, height,
        EGL_NONE
    };
    g_surf = eglCreatePbufferSurface(g_dpy, cfg, pbuf_attrs);
    if (g_surf == EGL_NO_SURFACE) return -5;

    const EGLint ctx_attrs[] = {
        EGL_CONTEXT_MAJOR_VERSION, 3,
        EGL_CONTEXT_MINOR_VERSION, 2,
        EGL_CONTEXT_OPENGL_PROFILE_MASK, EGL_CONTEXT_OPENGL_COMPATIBILITY_PROFILE_BIT,
        EGL_NONE
    };
    g_ctx = eglCreateContext(g_dpy, cfg, EGL_NO_CONTEXT, ctx_attrs);
    if (g_ctx == EGL_NO_CONTEXT) {
        g_ctx = eglCreateContext(g_dpy, cfg, EGL_NO_CONTEXT, NULL);
    }
    if (g_ctx == EGL_NO_CONTEXT) return -6;
    if (!eglMakeCurrent(g_dpy, g_surf, g_surf, g_ctx)) return -7;
    return 0;
}

int64_t cinch_gl_headless_sample_center_rgb(void) {
    unsigned char px[4] = {0, 0, 0, 0};
    glFinish();
    glReadPixels(g_w / 2, g_h / 2, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, px);
    return ((int64_t)px[0] << 16) | ((int64_t)px[1] << 8) | (int64_t)px[2];
}

int64_t cinch_gl_headless_dump_ppm(const uint8_t *path_ptr, int64_t path_len) {
    if (!path_ptr || path_len <= 0 || g_w <= 0 || g_h <= 0) return -1;
    char path[1024];
    int64_t n = path_len < 1023 ? path_len : 1023;
    for (int64_t i = 0; i < n; i++) path[i] = (char)path_ptr[i];
    path[n] = '\0';

    size_t sz = (size_t)g_w * (size_t)g_h * 3;
    unsigned char *buf = (unsigned char *)malloc(sz);
    if (!buf) return -2;
    glPixelStorei(GL_PACK_ALIGNMENT, 1);
    glReadPixels(0, 0, g_w, g_h, GL_RGB, GL_UNSIGNED_BYTE, buf);

    FILE *f = fopen(path, "wb");
    if (!f) { free(buf); return -3; }
    fprintf(f, "P6\n%d %d\n255\n", g_w, g_h);
    for (int y = g_h - 1; y >= 0; y--) {
        fwrite(buf + (size_t)y * (size_t)g_w * 3, 1, (size_t)g_w * 3, f);
    }
    fclose(f);
    free(buf);
    return 0;
}

void cinch_gl_headless_destroy(void) {
    if (g_dpy != EGL_NO_DISPLAY) {
        eglMakeCurrent(g_dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        if (g_ctx != EGL_NO_CONTEXT) eglDestroyContext(g_dpy, g_ctx);
        if (g_surf != EGL_NO_SURFACE) eglDestroySurface(g_dpy, g_surf);
        eglTerminate(g_dpy);
    }
    g_dpy = EGL_NO_DISPLAY;
    g_ctx = EGL_NO_CONTEXT;
    g_surf = EGL_NO_SURFACE;
}
