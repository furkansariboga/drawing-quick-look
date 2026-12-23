#import "DQLDrawing.h"

#import <CoreText/CoreText.h>

#include <algorithm>
#include <cmath>

static bool isCancelled(void *context) {
    return ((__bridge BOOL (^)(void))context)();
}

#pragma mark Characters

namespace {
struct Outline {
    float *points;
    size_t count, capacity;
    double scale;
    CGPoint last;
    bool full;

    void add(double x, double y) {
        if (count + 2 > capacity) {
            full = true;
            return;
        }
        points[count++] = (float)(x * scale);
        points[count++] = (float)(y * scale);
    }
};
}  // namespace

static void addElement(void *info, const CGPathElement *e) {
    Outline &out = *(Outline *)info;
    const CGPoint *p = e->points;
    auto curve = [&](CGPoint a, CGPoint b, CGPoint c, CGPoint d) {
        const int steps = 6;
        for (int i = 1; i <= steps; ++i) {
            double t = (double)i / steps, u = 1 - t;
            double wa = u * u * u, wb = 3 * u * u * t, wc = 3 * u * t * t, wd = t * t * t;
            out.add(wa * a.x + wb * b.x + wc * c.x + wd * d.x, wa * a.y + wb * b.y + wc * c.y + wd * d.y);
        }
    };
    CGPoint from = out.last;
    switch (e->type) {
        case kCGPathElementMoveToPoint:
            out.add(p[0].x, p[0].y);
            out.last = p[0];
            break;
        case kCGPathElementAddLineToPoint:
            out.add(p[0].x, p[0].y);
            out.last = p[0];
            break;
        case kCGPathElementAddQuadCurveToPoint: {
            CGPoint b = CGPointMake(from.x + (p[0].x - from.x) * 2 / 3, from.y + (p[0].y - from.y) * 2 / 3);
            CGPoint c = CGPointMake(p[1].x + (p[0].x - p[1].x) * 2 / 3, p[1].y + (p[0].y - p[1].y) * 2 / 3);
            curve(from, b, c, p[1]);
            out.last = p[1];
            break;
        }
        case kCGPathElementAddCurveToPoint:
            curve(from, p[0], p[1], p[2]);
            out.last = p[2];
            break;
        case kCGPathElementCloseSubpath: out.add(NAN, NAN); break;
    }
}

static size_t glyphSource(uint32_t character, uint32_t style, float *points, size_t capacity, float *advance) {
    static CTFontRef fonts[16];
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        // These exist on every Mac since long before macOS 10.15.
        NSArray *names = @[ @"HelveticaNeue", @"HelveticaNeue-Light", @"TimesNewRomanPSMT", @"Menlo-Regular" ];
        for (uint32_t i = 0; i < 16; ++i) {
            CTFontRef plain = CTFontCreateWithName((__bridge CFStringRef)names[i & 3], 1000, nullptr);
            CTFontSymbolicTraits traits = (i & 4 ? kCTFontTraitBold : 0) | (i & 8 ? kCTFontTraitItalic : 0);
            CTFontRef styled = traits ? CTFontCreateCopyWithSymbolicTraits(plain, 1000, nullptr, traits, traits) : nullptr;
            fonts[i] = styled ?: (CTFontRef)CFRetain(plain);
            CFRelease(plain);
        }
    });
    *advance = 0;
    CTFontRef font = fonts[(style & 3) | (style & 256 ? 4 : 0) | (style & 512 ? 8 : 0)];
    double capital = CTFontGetCapHeight(font);
    if (!(capital > 0)) return 0;
    UniChar text[2];
    CFIndex length = 1;
    if (character >= 0x10000) {
        text[0] = (UniChar)(0xD800 + ((character - 0x10000) >> 10));
        text[1] = (UniChar)(0xDC00 + ((character - 0x10000) & 0x3FF));
        length = 2;
    } else {
        text[0] = (UniChar)character;
    }
    CGGlyph glyphs[2] = {0, 0};
    id other = nil;
    if (!CTFontGetGlyphsForCharacters(font, text, glyphs, length)) {
        NSString *string = [NSString stringWithCharacters:text length:(NSUInteger)length];
        CTFontRef substitute = CTFontCreateForString(font, (__bridge CFStringRef)string, CFRangeMake(0, length));
        if (!substitute) return 0;
        other = CFBridgingRelease(substitute);
        font = (__bridge CTFontRef)other;
        if (!CTFontGetGlyphsForCharacters(font, text, glyphs, length)) return 0;
    }
    CGSize size = CGSizeZero;
    CTFontGetAdvancesForGlyphs(font, kCTFontOrientationHorizontal, glyphs, &size, 1);
    Outline out = {points, 0, capacity, 1 / capital, CGPointZero, false};
    if (CGPathRef path = CTFontCreatePathForGlyph(font, glyphs[0], nullptr)) {
        CGPathApply(path, &out, addElement);
        CGPathRelease(path);
    }
    *advance = (float)(size.width / capital);
    return out.full ? 0 : out.count;
}

#pragma mark -

@implementation DQLDrawing {
    DQLModel *_model;
}

+ (instancetype)drawingWithContentsOfURL:(NSURL *)url
                                 seconds:(NSTimeInterval)seconds
                               cancelled:(BOOL (^)(void))cancelled
                                   error:(NSError **)error {
    char message[1024] = "";
    DQLModel *model = nullptr;
    BOOL scoped = [url startAccessingSecurityScopedResource];
    DQLStatus status = dql_model_load(url.fileSystemRepresentation, seconds, glyphSource, cancelled ? isCancelled : nullptr,
                                      (__bridge void *)cancelled, &model, message, sizeof message);
    if (scoped) [url stopAccessingSecurityScopedResource];
    if (status != DQLLoaded) {
        if (error) {
            NSString *text = @(message) ?: @"The file can't be read.";
            *error = status == DQLCancelledByCaller
                         ? [NSError errorWithDomain:NSCocoaErrorDomain code:NSUserCancelledError userInfo:nil]
                         : [NSError errorWithDomain:NSCocoaErrorDomain
                                               code:NSFileReadCorruptFileError
                                           userInfo:@{NSLocalizedDescriptionKey : text}];
        }
        return nil;
    }
    DQLDrawing *result = [[self alloc] init];
    result->_model = model;
    dql_model_view(model, &result->_view);
    return result;
}

- (void)dealloc {
    dql_model_free(_model);
}

- (const DQLModel *)handle { return _model; }
- (NSString *)note { return @(_view.note) ?: @""; }

- (NSString *)sizeDescription {
    NSNumberFormatter *format = [[NSNumberFormatter alloc] init];
    format.numberStyle = NSNumberFormatterDecimalStyle;
    double largest = std::max({_view.size[0], _view.size[1], _view.size[2]});
    format.maximumFractionDigits = largest >= 1000 ? 1 : largest >= 10 ? 2 : 4;
    NSMutableArray<NSString *> *parts = [NSMutableArray array];
    for (int i = 0; i < (_view.is3D ? 3 : 2); ++i) [parts addObject:[format stringFromNumber:@(_view.size[i])]];
    NSString *size = [parts componentsJoinedByString:@" × "];
    return _view.unit[0] ? [size stringByAppendingFormat:@" %@", @(_view.unit)] : size;
}

- (NSString *)countDescription {
    NSString * (^count)(size_t, NSString *) = ^(size_t n, NSString *name) {
        NSString *number = [NSNumberFormatter localizedStringFromNumber:@(n) numberStyle:NSNumberFormatterDecimalStyle];
        return [NSString stringWithFormat:n == 1 ? @"%@ %@" : @"%@ %@s", number, name];
    };
    return [NSString stringWithFormat:@"%@  ·  %@", count(_view.objectCount, @"object"), count(_view.layerCount, @"layer")];
}

- (CGImageRef)newThumbnailWithWidth:(uint32_t)width height:(uint32_t)height {
    NSMutableData *pixels = [NSMutableData dataWithLength:(size_t)width * height * 4];
    if (!dql_model_thumbnail(_model, width, height, (uint8_t *)pixels.mutableBytes, pixels.length)) return nil;
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)pixels);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(width, height, 8, 32, (size_t)width * 4, space,
                                     (CGBitmapInfo)kCGImageAlphaPremultipliedLast, provider, nullptr, true, kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    return image;
}

@end
