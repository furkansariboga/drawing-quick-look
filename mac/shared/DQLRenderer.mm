#import "DQLRenderer.h"

#import <simd/simd.h>

#include <algorithm>

const MTLPixelFormat DQLColorFormat = MTLPixelFormatBGRA8Unorm, DQLDepthFormat = MTLPixelFormatDepth32Float;
const NSUInteger DQLSampleCount = 4;

// Compiled when the first drawing is shown. This way the build needs no Metal
// compiler, and one source works on every macOS version and graphics card.
static NSString *const kShaders = @R"(
#include <metal_stdlib>
using namespace metal;

struct Uniforms {
    float4x4 matrix;
    float4 right, up, back;
    float2 size;    // of the picture, in pixels
    float width;    // of a line, in pixels
    float lift;     // in depth
};
struct Segment { packed_float3 a, b; uint color; };
struct Vertex { packed_float3 position; uint color; };
struct Out {
    float4 position [[position]];
    float4 color [[flat]];
    float3 place;
};

// A rectangle around each line, as wide as it shall appear on the screen.
vertex Out line_vertex(uint corner [[vertex_id]], uint i [[instance_id]], device const Segment *segments [[buffer(0)]],
                       constant Uniforms &u [[buffer(1)]], device const uchar4 *palette [[buffer(2)]]) {
    device const Segment &s = segments[i];
    float4 a = u.matrix * float4(float3(s.a), 1), b = u.matrix * float4(float3(s.b), 1);
    float2 v = (b.xy - a.xy) * u.size * 0.5;
    float l = length(v);
    v = l > 1e-6 ? v / l : float2(1, 0);
    float half_width = u.width * 0.5 * (s.color >> 16 & 1 ? 3.0 : 1.0);
    float2 side = float2(-v.y, v.x) * (corner & 1 ? half_width : -half_width);
    float2 end = v * (corner & 2 ? half_width : -half_width);
    Out out;
    out.position = corner & 2 ? b : a;
    out.position.xy += (side + end) * 2 / u.size;
    out.position.z -= u.lift;
    out.color = float4(palette[s.color & 0xFFFF]) / 255;
    out.place = 0;
    return out;
}
vertex Out area_vertex(uint i [[vertex_id]], device const Vertex *vertices [[buffer(0)]], constant Uniforms &u [[buffer(1)]],
                       device const uchar4 *palette [[buffer(2)]]) {
    float3 p = float3(vertices[i].position);
    Out out;
    out.position = u.matrix * float4(p, 1);
    out.position.z -= u.lift;
    out.color = float4(palette[vertices[i].color & 0xFFFF]) / 255;
    out.place = float3(dot(p, u.right.xyz), dot(p, u.up.xyz), dot(p, u.back.xyz)) * u.right.w;
    return out;
}
fragment float4 plain(Out in [[stage_in]]) { return in.color; }
fragment float4 shaded(Out in [[stage_in]]) {
    // The normal of the face, as seen by the viewer. Both sides are lit.
    float3 n = cross(dfdx(in.place), dfdy(in.place));
    n = length(n) > 0 ? normalize(n) : float3(0, 0, 1);
    if (n.z < 0) n = -n;
    float light = 0.45 + 0.6 * saturate(dot(n, float3(-0.35, 0.5, 0.79)));
    return float4(saturate(in.color.rgb * light), 1);
}
)";

namespace {
struct Uniforms {
    simd_float4x4 matrix;
    simd_float4 right, up, back;
    simd_float2 size;
    float width, lift;
};
}  // namespace

@implementation DQLRenderer {
    DQLDrawing *_drawing;
    id<MTLDevice> _device;
    id<MTLRenderPipelineState> _lines, _areas, _faces;
    id<MTLDepthStencilState> _depth;
    id<MTLBuffer> _segments, _vertices, _indices, _palettes[2];
}

static id<MTLRenderPipelineState> pipeline(id<MTLDevice> device, NSString *vertex, NSString *fragment) {
    static NSCache<NSString *, id> *known;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ known = [[NSCache alloc] init]; });
    NSString *key = [NSString stringWithFormat:@"%llu %@ %@", device.registryID, vertex, fragment];
    @synchronized(known) {
        id<MTLRenderPipelineState> state = [known objectForKey:key];
        if (state) return state;
        NSString *libraryKey = [NSString stringWithFormat:@"%llu", device.registryID];
        id<MTLLibrary> library = [known objectForKey:libraryKey];
        NSError *error = nil;
        if (!library) library = [device newLibraryWithSource:kShaders options:nil error:&error];
        if (!library) {
            NSLog(@"Drawing Quick Look: %@", error.localizedDescription);
            return nil;
        }
        [known setObject:library forKey:libraryKey];
        MTLRenderPipelineDescriptor *d = [[MTLRenderPipelineDescriptor alloc] init];
        d.vertexFunction = [library newFunctionWithName:vertex];
        d.fragmentFunction = [library newFunctionWithName:fragment];
        d.colorAttachments[0].pixelFormat = DQLColorFormat;
        d.depthAttachmentPixelFormat = DQLDepthFormat;
        d.sampleCount = DQLSampleCount;
        state = [device newRenderPipelineStateWithDescriptor:d error:&error];
        if (state) [known setObject:state forKey:key];
        else NSLog(@"Drawing Quick Look: %@", error.localizedDescription);
        return state;
    }
}

- (instancetype)initWithDrawing:(DQLDrawing *)drawing device:(id<MTLDevice>)device {
    if (!(self = [super init])) return nil;
    _drawing = drawing;
    _device = device;
    _lines = pipeline(device, @"line_vertex", @"plain");
    _areas = pipeline(device, @"area_vertex", @"plain");
    _faces = pipeline(device, @"area_vertex", @"shaded");
    DQLModelView v = drawing.view;
    MTLDepthStencilDescriptor *d = [[MTLDepthStencilDescriptor alloc] init];
    // In a flat drawing the order decides, not the depth.
    d.depthCompareFunction = v.is3D ? MTLCompareFunctionLessEqual : MTLCompareFunctionAlways;
    d.depthWriteEnabled = v.is3D;
    _depth = [device newDepthStencilStateWithDescriptor:d];
    __block BOOL ok = _lines && _areas && _faces && _depth;
    id<MTLBuffer> (^buffer)(const void *, size_t) = ^id<MTLBuffer>(const void *bytes, size_t length) {
        if (length == 0) return nil;
        id<MTLBuffer> b = length <= device.maxBufferLength ? [device newBufferWithBytes:bytes length:length options:MTLResourceStorageModeShared] : nil;
        if (!b) ok = NO;
        return b;
    };
    _segments = buffer(v.segments, v.segmentCount * sizeof(DQLSegment));
    _vertices = buffer(v.vertices, v.vertexCount * sizeof(DQLVertex));
    _indices = buffer(v.indices, v.indexCount * sizeof(uint32_t));
    for (int dark = 0; dark < 2; ++dark) {
        NSMutableData *colors = [NSMutableData dataWithLength:std::max<size_t>(1, v.paletteCount) * 4];
        dql_model_palette(drawing.handle, dark, (uint8_t *)colors.mutableBytes, v.paletteCount);
        _palettes[dark] = buffer(colors.bytes, colors.length);
    }
    return ok ? self : nil;
}

+ (MTLClearColor)backgroundForDark:(BOOL)dark {
    uint8_t c[3];
    dql_background(dark, c);
    return MTLClearColorMake(c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, 1);
}

- (void)drawInPass:(MTLRenderPassDescriptor *)pass
             queue:(id<MTLCommandQueue>)queue
            camera:(const DQLCameraState &)camera
              size:(CGSize)size
             scale:(CGFloat)scale
           present:(id<MTLDrawable>)drawable {
    DQLModelView v = _drawing.view;
    simd_quatd q = simd_quaternion(camera.quaternion[0], camera.quaternion[1], camera.quaternion[2], camera.quaternion[3]);
    simd_double3 right = simd_act(q, simd_make_double3(1, 0, 0)), up = simd_act(q, simd_make_double3(0, 1, 0)),
                 back = simd_act(q, simd_make_double3(0, 0, 1)), eye = {camera.eye[0], camera.eye[1], camera.eye[2]};
    double y = 1 / camera.halfHeight, x = y * size.height / size.width, z = 1 / (camera.farPlane - camera.nearPlane);
    auto row = [&](simd_double3 axis, double factor, double offset) {
        simd_double3 a = axis * factor;
        return simd_make_float4((float)a.x, (float)a.y, (float)a.z, (float)(offset - simd_dot(axis, eye) * factor));
    };
    Uniforms u;
    u.matrix = simd_matrix_from_rows(row(right, x, 0), row(up, y, 0), row(back, -z, -camera.nearPlane * z), simd_make_float4(0, 0, 0, 1));
    u.right = simd_make_float4(simd_float(right), (float)y);
    u.up = simd_make_float4(simd_float(up), 0);
    u.back = simd_make_float4(simd_float(back), 0);
    u.size = simd_make_float2((float)size.width, (float)size.height);
    u.width = (float)std::max(1.0, 1.1 * scale);
    float lift = (float)(std::min(camera.radius * 0.004, camera.halfHeight * 0.01) * z);

    id<MTLCommandBuffer> commands = [queue commandBuffer];
    id<MTLRenderCommandEncoder> encoder = [commands renderCommandEncoderWithDescriptor:pass];
    [encoder setDepthStencilState:_depth];
    [encoder setVertexBuffer:_palettes[_dark ? 1 : 0] offset:0 atIndex:2];
    void (^areas)(id<MTLRenderPipelineState>, size_t, size_t, float) = ^(id<MTLRenderPipelineState> state, size_t first, size_t count, float up) {
        if (count == 0) return;
        Uniforms own = u;
        own.lift = up;
        [encoder setRenderPipelineState:state];
        [encoder setVertexBuffer:self->_vertices offset:0 atIndex:0];
        [encoder setVertexBytes:&own length:sizeof own atIndex:1];
        [encoder drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:count indexType:MTLIndexTypeUInt32
                           indexBuffer:self->_indices indexBufferOffset:first * sizeof(uint32_t)];
    };
    areas(_faces, 0, v.faceIndexCount, 0);
    areas(_areas, v.faceIndexCount, v.fillIndexCount, lift / 2);
    if (v.segmentCount) {
        u.lift = lift;
        [encoder setRenderPipelineState:_lines];
        [encoder setVertexBuffer:_segments offset:0 atIndex:0];
        [encoder setVertexBytes:&u length:sizeof u atIndex:1];
        [encoder drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:v.segmentCount];
    }
    size_t texts = v.faceIndexCount + v.fillIndexCount;
    areas(_areas, texts, v.indexCount - texts, lift);
    [encoder endEncoding];
    if (drawable) [commands presentDrawable:drawable];
    [commands commit];
    if (!drawable) [commands waitUntilCompleted];
}

- (CGImageRef)newImageWithQueue:(id<MTLCommandQueue>)queue camera:(const DQLCameraState &)camera size:(CGSize)size scale:(CGFloat)scale {
    NSUInteger w = (NSUInteger)size.width, h = (NSUInteger)size.height;
    if (w == 0 || h == 0) return nil;
    id<MTLTexture> (^texture)(MTLPixelFormat, NSUInteger) = ^(MTLPixelFormat format, NSUInteger samples) {
        MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
        d.usage = MTLTextureUsageRenderTarget;
        d.storageMode = MTLStorageModePrivate;
        d.sampleCount = samples;
        if (samples > 1) d.textureType = MTLTextureType2DMultisample;
        return [self->_device newTextureWithDescriptor:d];
    };
    id<MTLTexture> result = texture(DQLColorFormat, 1);
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = texture(DQLColorFormat, DQLSampleCount);
    pass.colorAttachments[0].resolveTexture = result;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].storeAction = MTLStoreActionMultisampleResolve;
    pass.colorAttachments[0].clearColor = [DQLRenderer backgroundForDark:_dark];
    pass.depthAttachment.texture = texture(DQLDepthFormat, DQLSampleCount);
    pass.depthAttachment.loadAction = MTLLoadActionClear;
    pass.depthAttachment.storeAction = MTLStoreActionDontCare;
    pass.depthAttachment.clearDepth = 1;
    [self drawInPass:pass queue:queue camera:camera size:size scale:scale present:nil];

    id<MTLBuffer> bytes = [_device newBufferWithLength:w * h * 4 options:MTLResourceStorageModeShared];
    if (!bytes || !result) return nil;
    id<MTLCommandBuffer> commands = [queue commandBuffer];
    id<MTLBlitCommandEncoder> copy = [commands blitCommandEncoder];
    [copy copyFromTexture:result sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(w, h, 1)
                 toBuffer:bytes destinationOffset:0 destinationBytesPerRow:w * 4 destinationBytesPerImage:w * h * 4];
    [copy endEncoding];
    [commands commit];
    [commands waitUntilCompleted];
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)[NSData dataWithBytes:bytes.contents length:w * h * 4]);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(w, h, 8, 32, w * 4, space, (CGBitmapInfo)kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little,
                                     provider, nullptr, true, kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    return image;
}

@end
