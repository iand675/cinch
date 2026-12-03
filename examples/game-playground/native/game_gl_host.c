/*
 * Cinch Hotswapping Video Game Playground — OpenGL / EGL / SDL2 Native Shim.
 *
 * Supports two modes behind one tiny C ABI:
 *   - headless == 0: Interactive 60 FPS SDL2 + OpenGL window (WASD/Arrows move,
 *                    Space dash, R live rollback, Esc quit).
 *   - headless == 1: Headless Mesa EGL pbuffer offscreen rendering + PPM frame
 *                    capture + framebuffer pixel checksum for automated CI.
 */
#include <EGL/egl.h>
#include <GL/gl.h>
#include <SDL2/SDL.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int g_headless = 1;
static int g_w = 320;
static int g_h = 240;

/* Headless EGL state */
static EGLDisplay g_egl_dpy = EGL_NO_DISPLAY;
static EGLContext g_egl_ctx = EGL_NO_CONTEXT;
static EGLSurface g_egl_surf = EGL_NO_SURFACE;

/* Interactive SDL2 state */
static SDL_Window *g_win = NULL;
static SDL_GLContext g_sdl_ctx = NULL;

int64_t game_gfx_is_interactive(void) {
    const char *v = getenv("CINCH_GAME_INTERACTIVE");
    return (v && v[0] && v[0] != '0') ? 1 : 0;
}

int64_t game_gfx_init(int32_t width, int32_t height, int32_t headless) {
    g_w = width > 0 ? width : 320;
    g_h = height > 0 ? height : 240;
    g_headless = headless;

    if (headless) {
        g_egl_dpy = eglGetDisplay(EGL_DEFAULT_DISPLAY);
        if (g_egl_dpy == EGL_NO_DISPLAY) return -1;
        EGLint maj = 0, min = 0;
        if (!eglInitialize(g_egl_dpy, &maj, &min)) return -2;
        if (!eglBindAPI(EGL_OPENGL_API)) return -3;
        const EGLint cfg_attrs[] = {
            EGL_SURFACE_TYPE, EGL_PBUFFER_BIT,
            EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
            EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT,
            EGL_NONE
        };
        EGLConfig cfg;
        EGLint ncfg = 0;
        if (!eglChooseConfig(g_egl_dpy, cfg_attrs, &cfg, 1, &ncfg) || ncfg == 0) return -4;
        const EGLint pbuf[] = { EGL_WIDTH, g_w, EGL_HEIGHT, g_h, EGL_NONE };
        g_egl_surf = eglCreatePbufferSurface(g_egl_dpy, cfg, pbuf);
        if (g_egl_surf == EGL_NO_SURFACE) return -5;
        g_egl_ctx = eglCreateContext(g_egl_dpy, cfg, EGL_NO_CONTEXT, NULL);
        if (g_egl_ctx == EGL_NO_CONTEXT) return -6;
        if (!eglMakeCurrent(g_egl_dpy, g_egl_surf, g_egl_surf, g_egl_ctx)) return -7;
    } else {
        if (SDL_Init(SDL_INIT_VIDEO) != 0) return -10;
        SDL_GL_SetAttribute(SDL_GL_DOUBLEBUFFER, 1);
        g_win = SDL_CreateWindow(
            "Cinch Live-Hotpatch Arena (WASD move | Space dash | R rollback | Esc quit)",
            SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
            g_w, g_h, SDL_WINDOW_OPENGL | SDL_WINDOW_SHOWN
        );
        if (!g_win) return -11;
        g_sdl_ctx = SDL_GL_CreateContext(g_win);
        if (!g_sdl_ctx) return -12;
        SDL_GL_SetSwapInterval(1);
    }

    glViewport(0, 0, g_w, g_h);
    glMatrixMode(GL_PROJECTION);
    glLoadIdentity();
    glOrtho(-1.0, 1.0, -1.0, 1.0, -1.0, 1.0);
    glMatrixMode(GL_MODELVIEW);
    glLoadIdentity();
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    return 0;
}

/* Input bitmask: 1=left, 2=right, 4=up, 8=down, 16=dash, 32=rollback, 64=quit */
int64_t game_gfx_poll_input(int64_t frame_num) {
    if (g_headless) {
        /* Deterministic synthetic steering for headless verification */
        int64_t mask = 0;
        if ((frame_num / 4) % 2 == 0) mask |= 2; else mask |= 4;
        if (frame_num % 3 == 0) mask |= 16;
        return mask;
    }
    SDL_Event ev;
    int64_t mask = 0;
    while (SDL_PollEvent(&ev)) {
        if (ev.type == SDL_QUIT) mask |= 64;
        if (ev.type == SDL_KEYDOWN) {
            if (ev.key.keysym.sym == SDLK_ESCAPE) mask |= 64;
            if (ev.key.keysym.sym == SDLK_r) mask |= 32;
        }
    }
    const Uint8 *keys = SDL_GetKeyboardState(NULL);
    if (keys[SDL_SCANCODE_A] || keys[SDL_SCANCODE_LEFT]) mask |= 1;
    if (keys[SDL_SCANCODE_D] || keys[SDL_SCANCODE_RIGHT]) mask |= 2;
    if (keys[SDL_SCANCODE_W] || keys[SDL_SCANCODE_UP]) mask |= 4;
    if (keys[SDL_SCANCODE_S] || keys[SDL_SCANCODE_DOWN]) mask |= 8;
    if (keys[SDL_SCANCODE_SPACE]) mask |= 16;
    return mask;
}

void game_gfx_draw_grid(float r, float g, float b, float alpha) {
    glLineWidth(1.0f);
    glColor4f(r, g, b, alpha);
    glBegin(GL_LINES);
    for (int i = -8; i <= 8; i++) {
        float c = (float)i * 0.125f;
        glVertex2f(c, -1.0f); glVertex2f(c, 1.0f);
        glVertex2f(-1.0f, c); glVertex2f(1.0f, c);
    }
    glEnd();
}

void game_gfx_draw_orb(float cx, float cy, float radius, float r, float g, float b) {
    glColor4f(r, g, b, 0.92f);
    glBegin(GL_TRIANGLE_FAN);
    glVertex2f(cx, cy);
    for (int i = 0; i <= 20; i++) {
        float ang = (float)i * (6.2831853f / 20.0f);
        glVertex2f(cx + cosf(ang) * radius, cy + sinf(ang) * radius);
    }
    glEnd();
}

void game_gfx_draw_ship(
    float x, float y, float heading_rad,
    float r, float g, float b,
    float shield_radius, float trail_len
) {
    glPushMatrix();
    glTranslatef(x, y, 0.0f);
    glRotatef(heading_rad * 57.2957795f, 0.0f, 0.0f, 1.0f);

    /* Thruster trail */
    if (trail_len > 0.001f) {
        glBegin(GL_TRIANGLES);
        glColor4f(1.0f, 0.55f, 0.15f, 0.85f);
        glVertex2f(-0.07f,  0.035f);
        glVertex2f(-0.07f, -0.035f);
        glColor4f(1.0f, 0.15f, 0.65f, 0.0f);
        glVertex2f(-0.07f - trail_len, 0.0f);
        glEnd();
    }

    /* Neon delta-wing ship hull */
    glBegin(GL_TRIANGLES);
    glColor4f(r, g, b, 1.0f);
    glVertex2f( 0.11f,  0.0f);
    glColor4f(r * 0.6f, g * 0.8f, b, 1.0f);
    glVertex2f(-0.08f,  0.07f);
    glVertex2f(-0.08f, -0.07f);
    glEnd();

    /* Bright cockpit core */
    glBegin(GL_TRIANGLES);
    glColor4f(1.0f, 1.0f, 1.0f, 0.95f);
    glVertex2f( 0.05f,  0.0f);
    glVertex2f(-0.03f,  0.025f);
    glVertex2f(-0.03f, -0.025f);
    glEnd();

    /* Optional V3 hexagonal energy shield ring */
    if (shield_radius > 0.01f) {
        glLineWidth(2.5f);
        glColor4f(1.0f, 0.88f, 0.25f, 0.9f);
        glBegin(GL_LINE_LOOP);
        for (int i = 0; i < 6; i++) {
            float ang = (float)i * (6.2831853f / 6.0f);
            glVertex2f(cosf(ang) * shield_radius, sinf(ang) * shield_radius);
        }
        glEnd();
    }

    glPopMatrix();
}

void game_gfx_draw_hud_bar(float fraction, float r, float g, float b, float y_top) {
    float f = fraction < 0.0f ? 0.0f : (fraction > 1.0f ? 1.0f : fraction);
    float x0 = -0.92f;
    float x1 = x0 + 0.55f * f;
    float y0 = y_top - 0.05f;
    glColor4f(0.08f, 0.08f, 0.12f, 0.75f);
    glBegin(GL_QUADS);
    glVertex2f(x0, y0); glVertex2f(x0 + 0.55f, y0);
    glVertex2f(x0 + 0.55f, y_top); glVertex2f(x0, y_top);
    glEnd();
    glColor4f(r, g, b, 0.95f);
    glBegin(GL_QUADS);
    glVertex2f(x0, y0); glVertex2f(x1, y0);
    glVertex2f(x1, y_top); glVertex2f(x0, y_top);
    glEnd();
}

void game_gfx_present(void) {
    glFinish();
    if (!g_headless && g_win) {
        SDL_GL_SwapWindow(g_win);
        SDL_Delay(16);
    }
}

int64_t game_gfx_framebuffer_hash(void) {
    size_t sz = (size_t)g_w * (size_t)g_h * 3;
    unsigned char *buf = (unsigned char *)malloc(sz);
    if (!buf) return -1;
    glPixelStorei(GL_PACK_ALIGNMENT, 1);
    glReadPixels(0, 0, g_w, g_h, GL_RGB, GL_UNSIGNED_BYTE, buf);
    uint64_t h = 14695981039346656037ULL;
    for (size_t i = 0; i < sz; i += 3) {
        h ^= (uint64_t)buf[i]; h *= 1099511628211ULL;
        h ^= (uint64_t)buf[i + 1]; h *= 1099511628211ULL;
        h ^= (uint64_t)buf[i + 2]; h *= 1099511628211ULL;
    }
    free(buf);
    return (int64_t)(h & 0x7FFFFFFFFFFFFFFFULL);
}

int64_t game_gfx_dump_ppm(const uint8_t *path_ptr, int64_t path_len) {
    if (!path_ptr || path_len <= 0) return -1;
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

void game_gfx_shutdown(void) {
    if (g_headless) {
        if (g_egl_dpy != EGL_NO_DISPLAY) {
            eglMakeCurrent(g_egl_dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
            if (g_egl_ctx != EGL_NO_CONTEXT) eglDestroyContext(g_egl_dpy, g_egl_ctx);
            if (g_egl_surf != EGL_NO_SURFACE) eglDestroySurface(g_egl_dpy, g_egl_surf);
            eglTerminate(g_egl_dpy);
        }
        g_egl_dpy = EGL_NO_DISPLAY;
        g_egl_ctx = EGL_NO_CONTEXT;
        g_egl_surf = EGL_NO_SURFACE;
    } else {
        if (g_sdl_ctx) SDL_GL_DeleteContext(g_sdl_ctx);
        if (g_win) SDL_DestroyWindow(g_win);
        SDL_Quit();
        g_sdl_ctx = NULL;
        g_win = NULL;
    }
}
