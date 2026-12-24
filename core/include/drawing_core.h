// The C interface of the Rust core. Nothing here throws or unwinds.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct DQLModel DQLModel;
typedef struct DQLCamera DQLCamera;

// Colors are an index into the palette (lower 16 bits), and flags.
enum { DQLColorMask = 0xFFFF, DQLDotFlag = 1 << 16 };

typedef struct {
    float a[3], b[3];
    uint32_t color;
} DQLSegment;

typedef struct {
    float position[3];
    uint32_t color;
} DQLVertex;

// Borrowed from the model: valid until dql_model_free. Positions are relative to
// the center of the drawing.
typedef struct {
    const DQLSegment *segments;
    size_t segmentCount;
    const DQLVertex *vertices;
    size_t vertexCount;
    // Triangles: first shaded faces, then areas below the lines, then text above them.
    const uint32_t *indices;
    size_t indexCount, faceIndexCount, fillIndexCount;
    size_t paletteCount;
    double size[3];
    const char *unit;  // UTF-8, never NULL
    const char *note;  // What is not shown, for the user. Can be empty, never NULL.
    size_t objectCount, layerCount;
    bool is3D;  // false: seen from above, and rotation does nothing
} DQLModelView;

// Can be called on any thread.
typedef bool (*DQLCancelled)(void *context);

// Writes the outline of a character: x and y of each point, capital letters being
// 1 high, and a NaN pair after each contour. Returns how many numbers it wrote, at
// most `capacity`. An advance of 0 means that there is no such character.
// `style`: 0 sans, 1 thin, 2 serif, 3 mono; plus 256 for bold and 512 for italic.
typedef size_t (*DQLGlyphSource)(uint32_t character, uint32_t style, float *points, size_t capacity, float *advance);

typedef enum { DQLLoaded = 0, DQLFailed = 1, DQLCancelledByCaller = 2 } DQLStatus;

// Writes a message for the user to `error` when it fails. After `maxSeconds`, it
// returns what it has. `glyphs` and `cancelled` can be NULL.
DQLStatus dql_model_load(const char *path, double maxSeconds, DQLGlyphSource glyphs, DQLCancelled cancelled, void *context,
                         DQLModel **model, char *error, size_t errorSize);
void dql_model_view(const DQLModel *model, DQLModelView *view);
void dql_model_free(DQLModel *model);

// Colors that are readable on the background. `rgba` has `count` * 4 bytes.
void dql_model_palette(const DQLModel *model, bool dark, uint8_t *rgba, size_t count);
void dql_background(bool dark, uint8_t rgb[3]);

// Fills width * height * 4 bytes with RGBA on a light background, top row first.
bool dql_model_thumbnail(const DQLModel *model, uint32_t width, uint32_t height, uint8_t *pixels, size_t size);

typedef enum { DQLViewIso, DQLViewFront, DQLViewBack, DQLViewLeft, DQLViewRight, DQLViewTop, DQLViewBottom } DQLStandardView;

// Screen coordinates are in points from the center of the view, y pointing up.
DQLCamera *dql_camera_new(void);
void dql_camera_free(DQLCamera *camera);
void dql_camera_set_model(DQLCamera *camera, const DQLModel *model);
void dql_camera_set_viewport(DQLCamera *camera, double width, double height);
void dql_camera_set_standard_view(DQLCamera *camera, DQLStandardView view);
void dql_camera_fit(DQLCamera *camera);
// Decides what the next rotations turn around: the surface under the pointer
// when the model is enlarged, otherwise its center.
void dql_camera_begin_rotation(DQLCamera *camera, const DQLModel *model, double x, double y);
void dql_camera_rotate(DQLCamera *camera, double dx, double dy);
void dql_camera_roll(DQLCamera *camera, double radians);
void dql_camera_pan(DQLCamera *camera, double dx, double dy);
void dql_camera_zoom(DQLCamera *camera, double factor, double x, double y);

typedef struct {
    double quaternion[4];  // x y z w
    double eye[3];
    double halfHeight;  // of the visible area, in drawing units
    double nearPlane, farPlane;
    double radius;
    double magnification;  // about 1 when the model fits
} DQLCameraState;
void dql_camera_state(const DQLCamera *camera, DQLCameraState *state);

#ifdef __cplusplus
}
#endif
