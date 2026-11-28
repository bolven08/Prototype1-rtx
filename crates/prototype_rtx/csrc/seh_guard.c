#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <intrin.h>
#include <stdint.h>

typedef int (__cdecl *ProtoSehFn)(void* ctx);

int __cdecl proto_seh_try(ProtoSehFn fn, void* ctx) {
    __try {
        return fn(ctx);
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return 0;
    }
}

extern unsigned char __cdecl proto_rust_lighting_sphere(
    void* view, const float* center, float radius, uintptr_t caller);
extern unsigned int __cdecl proto_rust_create_visibility(
    void* owner, void* output, const float* planes, unsigned int plane_count,
    const float* eye, float size, unsigned int flags, uintptr_t caller);
extern unsigned int __cdecl proto_rust_create_combined_visibility(
    void* owner, void* output, void* persistent, const float* planes,
    unsigned int plane_count, const float* eye, void* occlusion_owner,
    float size, unsigned int flags, unsigned int arg9, unsigned int arg10,
    uintptr_t caller);
extern void __cdecl proto_rust_collect_frame_lights(
    void* lighting_mgr, void* render_ctx);

__declspec(noinline) unsigned char __fastcall proto_hook_lighting_sphere(
    void* view, void* edx, const float* center, float radius) {
    (void)edx;
    return proto_rust_lighting_sphere(view, center, radius, (uintptr_t)_ReturnAddress());
}

__declspec(noinline) unsigned int __fastcall proto_hook_create_visibility(
    void* owner, void* edx, void* output, const float* planes, unsigned int plane_count,
    const float* eye, float size, unsigned int flags) {
    (void)edx;
    return proto_rust_create_visibility(
        owner, output, planes, plane_count, eye, size, flags, (uintptr_t)_ReturnAddress());
}

__declspec(noinline) unsigned int __fastcall proto_hook_create_combined_visibility(
    void* owner, void* edx, void* output, void* persistent, const float* planes,
    unsigned int plane_count, const float* eye, void* occlusion_owner,
    float size, unsigned int flags, unsigned int arg9, unsigned int arg10) {
    (void)edx;
    return proto_rust_create_combined_visibility(
        owner, output, persistent, planes, plane_count, eye, occlusion_owner,
        size, flags, arg9, arg10, (uintptr_t)_ReturnAddress());
}

__declspec(noinline) void __fastcall proto_hook_collect_frame_lights(
    void* lighting_mgr, void* edx, void* render_ctx) {
    (void)edx;
    proto_rust_collect_frame_lights(lighting_mgr, render_ctx);
}
