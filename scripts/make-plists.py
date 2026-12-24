#!/usr/bin/env python3
"""Writes the Info.plist files of the app and its two extensions.

usage: make-plists.py <version> <output directory>

The list of file types is needed in three places, so it is kept here once.
"""
import plistlib
import sys

# Only shown in the About window.
DEVELOPER = 'Furkan "Asil" Sarıboğa'
YEAR = 2026  # of this version

ID = "io.github.furkansariboga.DrawingQuickLook"

# The type identifiers that other apps are known or likely to declare for DXF
# files. Quick Look compares identifiers literally, and macOS picks one of the
# declarations. To find the one of a file: mdls -name kMDItemContentType <file>
OWN_TYPE = "io.github.furkansariboga.drawing"
OTHER_TYPES = ["io.github.furkansariboga.dxf", "com.autodesk.dxf", "com.autodesk.autocad.dxf", "com.autodesk.fusion360.dxf", "public.dxf", "com.adobe.dxf", "org.qcad.dxf", "org.librecad.dxf"]


def common(name, identifier, version, kind):
    return {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "Drawing Quick Look",
        "CFBundleExecutable": name,
        "CFBundleIdentifier": identifier,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Drawing Quick Look",
        "CFBundlePackageType": kind,
        "CFBundleShortVersionString": version,
        "CFBundleSupportedPlatforms": ["MacOSX"],
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "10.15",
        "NSHumanReadableCopyright": "MIT License",
    }


def extension(name, version, point, principal, attributes):
    info = common(name, f"{ID}.{name}", version, "XPC!")
    info["NSExtension"] = {
        "NSExtensionPointIdentifier": point,
        "NSExtensionPrincipalClass": principal,
        "NSExtensionAttributes": attributes,
    }
    return info


def main():
    version, output = sys.argv[1:]
    types = [OWN_TYPE] + OTHER_TYPES
    app = common("DrawingQuickLook", ID, version, "APPL")
    app.update({
        "CFBundleIconFile": "AppIcon",
        "NSHumanReadableCopyright": f"© {YEAR} {DEVELOPER}",
        "LSApplicationCategoryType": "public.app-category.utilities",
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
        "NSSupportsAutomaticGraphicsSwitching": True,
        "CFBundleDocumentTypes": [{
            "CFBundleTypeName": "DXF drawing",
            "CFBundleTypeRole": "Viewer",
            "LSHandlerRank": "Alternate",  # never becomes the default by itself
            "LSItemContentTypes": types,
        }],
        "UTImportedTypeDeclarations": [{
            "UTTypeIdentifier": OWN_TYPE,
            "UTTypeDescription": "DXF drawing",
            "UTTypeConformsTo": ["public.data"],
            "UTTypeTagSpecification": {"public.filename-extension": ["dxf"], "public.mime-type": ["image/vnd.dxf"]},
        }],
    })
    plists = {
        "App": app,
        "Preview": extension("Preview", version, "com.apple.quicklook.preview", "PreviewViewController",
                             {"QLSupportedContentTypes": types, "QLSupportsSearchableItems": False}),
        "Thumbnail": extension("Thumbnail", version, "com.apple.quicklook.thumbnail", "ThumbnailProvider",
                               {"QLSupportedContentTypes": types, "QLThumbnailMinimumDimension": 16}),
    }
    for name, content in plists.items():
        with open(f"{output}/{name}-Info.plist", "wb") as f:
            plistlib.dump(content, f)


main()
