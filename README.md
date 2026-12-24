<img src="docs/icon.png" width="128" alt="">

# Drawing Quick Look

Select a DXF file in Finder, press Space, and look at the drawing. Zoom and move
it with a mouse or a trackpad, and rotate it if it is 3D. Free and open source.

![A drawing of a plate with dimensions, a hatch and center lines](docs/preview.png)

[Türkçe](#türkçe)

## What it shows

- Text and binary DXF files (`.dxf`), from old versions to new ones
- Lines, polylines with width, arcs, ellipses, splines, hatches, solids, text,
  dimensions, leaders, tables, blocks with attributes, 3D faces and meshes
- Colors, layers and line types. Layers that are off or frozen stay hidden
- The size in the unit of the file
- Text in Unicode and in older code pages
- Light and dark appearance: colors that are hard to see get more contrast
- Thumbnails in Finder

A line below the drawing says what the app cannot draw, such as ACIS solids and
images. See [Limits](#limits).

## Install

Needs macOS 10.15 or later. One app runs on both Intel and Apple Silicon Macs.

### If you have DXF Quick Look 1.0.0

Version 1.0.0 of this app was called DXF Quick Look. If it came from Homebrew,
this one command installs the new app and also removes the old one:

```bash
brew install --cask furkansariboga/tap/drawing-quick-look
```

If you used the zip, first move **DXF Quick Look** from the Applications folder to
the Trash. The new version does not replace it, and while both are installed, macOS
chooses one of them for each preview and thumbnail.

### With Homebrew

```bash
brew install --cask furkansariboga/tap/drawing-quick-look
```

```bash
open "/Applications/Drawing Quick Look.app"
```

Open the app once, as above. This tells macOS about the Quick Look extension.
Homebrew does not run on macOS 10.15. There, use the zip.

The app is not notarized. The [cask](https://github.com/furkansariboga/homebrew-tap)
removes the quarantine mark of the download from this app, so Gatekeeper does
not check it. If you do not want this, use the zip.

To update:

```bash
brew upgrade --cask drawing-quick-look
```

Open the app once after each upgrade too.

To uninstall:

```bash
brew uninstall --cask drawing-quick-look
```

### With the zip

1. Download `DrawingQuickLook-….zip` from the [releases](../../releases) and open it.
2. Move **Drawing Quick Look** to your Applications folder.
3. Open the app once. This tells macOS about the Quick Look extension.
4. Select a DXF file in Finder and press Space.

The app is not notarized, because that needs a paid Apple account. If macOS
refuses to open it, choose **Open Anyway** in System Settings > Privacy &
Security, or run this in Terminal:

```bash
xattr -dr com.apple.quarantine "/Applications/Drawing Quick Look.app"
```

## Controls

| | Trackpad | Mouse |
| --- | --- | --- |
| Move | Two fingers, or click and drag | Drag |
| Zoom | Pinch, or Option + two fingers | Wheel, or Option-drag |
| Show everything | Double-click, or double-tap with two fingers | Double-click |

In a 3D drawing, dragging rotates. To move it, use two fingers, right-drag,
middle-drag or Shift-drag. A twist with two fingers turns the picture.

## Limits

- Not drawn: ACIS solids, surfaces and regions, images, PDF and other underlays,
  OLE objects and external references. The app names what it left out.
- Text uses fonts of macOS, not the SHX fonts of CAD programs, so its width can differ.
- Lines have the same thickness on the screen, except polylines with a width.
- Only the model is shown. The layouts are used when the model is empty.
- Files over 1 GB are refused. Of a very large drawing, a part can be missing;
  the app then says so.

## If the preview does not appear

- Open the app. It says whether the extension is active.
- Another CAD app can give your files its own type. See which type macOS uses:

  ```bash
  mdls -name kMDItemContentType drawing.dxf
  ```

  If Drawing Quick Look does not know that type, please open an issue that names it.
- Restart Quick Look:

  ```bash
  qlmanage -r
  ```

## Privacy and safety

The app does not use the network. The extensions run in the macOS sandbox and
can only read the file that is shown. The reader is written in Rust, with unsafe
code only at the border to C. It has limits for time and memory, and the tests
also read damaged files.

## Build

Needs Xcode, Rust (with `rustup`) and CMake.

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

```bash
scripts/build.sh
```

This builds, runs the tests, and writes the app and the zip to `dist/`.
`scripts/install.sh` installs that app for your user account.
`scripts/uninstall.sh` removes it.

| Folder | What it holds |
| --- | --- |
| `core/` | DXF reader, camera and thumbnail drawing, in Rust |
| `mac/` | App, preview extension and thumbnail extension, in Objective-C++ |
| `packaging/icon/` | The app icon; `scripts/make-icon.sh` makes it |
| `tests/` | Tests of the parts above; `make_samples.py` makes all the drawings |

`tests/verify_quicklook.py` checks the installed extension inside the system's
Quick Look. It needs a build with `-DDQL_DIAGNOSTICS=ON`: then it checks that the
drawing stays still. With `-DDQL_SELF_TEST=ON` too, that build moves the drawing
by itself, to check zoom, move and rotate.

macOS 10.15 is the build target, but no test has run on a 10.15 machine yet.
Reports are welcome.

## Contact

Report problems in the [issues](../../issues), or write to furkansaribogaci@gmail.com.

## License

[MIT](LICENSE). The app includes some Rust libraries. Their licenses are in
[third_party/NOTICES.md](third_party/NOTICES.md), and in the app: choose
**About Drawing Quick Look**. `scripts/make-notices.py` writes that file.

Autodesk, AutoCAD and DXF are trademarks of Autodesk, Inc. This project is not
made, checked or supported by Autodesk. The names only say which files it reads.

## Türkçe

Finder'da bir DXF dosyası seçin ve boşluk tuşuna basın: çizim açılır. Fare veya
trackpad ile yakınlaştırabilir ve taşıyabilir, 3D ise döndürebilirsiniz.
Ücretsiz ve açık kaynaktır.

Metin ve binary DXF dosyalarını okur. Çizgileri, yayları, eğrileri, taramaları,
yazıları, ölçüleri, blokları, 3D yüzeyleri, katmanları, renkleri ve çizgi tiplerini
gösterir. Türkçe karakterleri ve eski kod sayfalarını tanır. Finder'da küçük
resimler de oluşur.

**Kurulum** (macOS 10.15 ve sonrası, Intel ve Apple Silicon için tek uygulama):

**DXF Quick Look 1.0.0 kuruluysa:** Bu uygulamanın 1.0.0 sürümünün adı DXF Quick Look
idi. Homebrew ile kurduysanız şu tek komut yenisini kurar, eskisini de kaldırır:

```bash
brew install --cask furkansariboga/tap/drawing-quick-look
```

Zip ile kurduysanız önce **DXF Quick Look** uygulamasını Uygulamalar klasöründen Çöp
Sepeti'ne taşıyın. Yeni sürüm onun yerine geçmez. İkisi birlikte kuruluyken her
önizleme ve küçük resim için hangisinin çalışacağını macOS seçer.

Homebrew ile:

```bash
brew install --cask furkansariboga/tap/drawing-quick-look
```

```bash
open "/Applications/Drawing Quick Look.app"
```

Uygulamayı yukarıdaki gibi bir kez açın. macOS, Quick Look eklentisini böyle bulur.
Homebrew macOS 10.15'te çalışmaz, orada zip dosyasını kullanın.

Uygulama Apple tarafından onaylanmış (notarized) değildir.
[Cask](https://github.com/furkansariboga/homebrew-tap), indirme sırasında konan
karantina işaretini bu uygulamadan kaldırır, bu yüzden Gatekeeper onu denetlemez.
Bunu istemiyorsanız zip dosyasını kullanın.

- Güncelleme: `brew upgrade --cask drawing-quick-look`
  Her güncellemeden sonra da uygulamayı bir kez açın.
- Kaldırma: `brew uninstall --cask drawing-quick-look`

Zip ile:

1. [Sürümler](../../releases) sayfasından zip dosyasını indirip açın.
2. **Drawing Quick Look** uygulamasını Uygulamalar klasörüne taşıyın.
3. Uygulamayı bir kez açın. macOS izin vermezse Sistem Ayarları > Gizlilik ve
   Güvenlik bölümünde **Yine de Aç** seçeneğini kullanın.
4. Finder'da bir DXF dosyası seçip boşluk tuşuna basın.

**Kullanım:** Taşımak için sürükleyin ya da trackpad'de iki parmağınızı kaydırın.
Yakınlaştırmak için iki parmağınızı açıp kapatın ya da fare tekerleğini çevirin.
Çift tıklama tüm çizimi gösterir. 3D çizimde sürüklemek döndürür; taşımak için
farede sağ tuşla sürükleyin.

**Sınırlar:** ACIS katıları, yüzeyler, region nesneleri, resimler, PDF altlıkları,
OLE nesneleri ve dış referanslar çizilmez. Uygulama neyi çizmediğini yazar. Yazılar
CAD programlarının SHX fontlarıyla değil, macOS fontlarıyla gösterilir.

**Lisans:** [MIT](LICENSE). Autodesk, AutoCAD ve DXF, Autodesk, Inc. şirketinin
ticari markalarıdır. Bu projenin Autodesk ile bir ilgisi yoktur.

**İletişim:** [Issues](../../issues) sayfası veya furkansaribogaci@gmail.com
