#!/usr/bin/env python3
"""Package a locked release build for Linux or macOS with native system tools."""
import argparse
from xml.sax.saxutils import escape
import hashlib
from pathlib import Path
import platform
import plistlib
import re
import shutil
import struct
import subprocess
import tempfile
import time
import tomllib

ROOT = Path(__file__).resolve().parents[1]
BRAND = tomllib.loads((ROOT / "branding.toml").read_text())
PROJECT = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]
SLUG = BRAND["identity"]["slug"]
NAME = BRAND["identity"]["display_name"]
LABEL = BRAND["identity"]["product_label"]
APP_ID = BRAND["distribution"]["app_id"]
HOMEPAGE = BRAND["distribution"]["repository_url"]
PUBLISHER = BRAND["distribution"]["publisher"]
MAINTAINER = f'{BRAND["distribution"]["author"]} <{BRAND["distribution"]["maintainer_email"]}>'
VERSION = PROJECT["version"]
LICENSE = PROJECT["license"]
DESKTOP = SLUG + "-desktop"
LOGO = ROOT / "crates" / DESKTOP / "assets/logo.svg"
DOCS = ("LICENSE", "NOTICE", "THIRD_PARTY_NOTICES.md", "README.md")
# The picture formats offered in "Open with".
FILE_TYPES = tomllib.loads((ROOT / "scripts/file-types.toml").read_text(encoding="utf-8"))["type"]
MACHINES = {"x86_64": ("amd64", 62), "aarch64": ("arm64", 183)}
RUNTIME_VERSION = "20251108"
RUNTIME_SHA256 = {
    "x86_64": "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
    "aarch64": "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
}


def run(*args, cwd=None):
    subprocess.run(args, cwd=cwd, check=True)


def render_svg(svg, png, width, height=None):
    """Render with rsvg-convert (Linux packages) or resvg (macOS CI)."""
    size = ["-w", str(width)] + (["-h", str(height)] if height else [])
    if shutil.which("rsvg-convert"):
        run("rsvg-convert", *size, "-o", png, svg)
    else:
        run("resvg", *size, svg, png)


def write(path, text, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    path.chmod(mode)


def copy(source, destination, mode=0o644):
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, destination)
    destination.chmod(mode)


def payload(binaries, destination, docs):
    for binary in (SLUG, DESKTOP):
        copy(binaries / binary, destination / binary, 0o755)
    for name in DOCS:
        copy(ROOT / name, docs / name)
    copy(LOGO, docs / LOGO.relative_to(ROOT))


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def fetch(url, destination, sha256):
    run("curl", "-fsSL", "--retry", "3", "--proto", "=https", url, "-o", destination)
    if digest(destination) != sha256:
        raise ValueError(f"Unexpected SHA-256 for {url}")


def check_elf(path, machine):
    with path.open("rb") as stream:
        header = stream.read(20)
    if header[:6] != b"\x7fELF\x02\x01" or int.from_bytes(header[18:20], "little") != MACHINES[machine][1]:
        raise ValueError(f"Expected a 64-bit {machine} ELF file at {path}")


def embed_update_information(runtime, information):
    """Fill the runtime's reserved .upd_info section, as appimagetool -u does."""
    data = bytearray(runtime.read_bytes())
    # ELF64 little-endian, already checked by check_elf.
    table, = struct.unpack_from("<Q", data, 0x28)
    entry_size, count, names_index = struct.unpack_from("<HHH", data, 0x3A)
    # Per section: name offset, file offset, size.
    sections = [struct.unpack_from("<I20xQQ", data, table + i * entry_size) for i in range(count)]
    names = sections[names_index][1]
    found = [(offset, size) for name, offset, size in sections
             if data[names + name:].startswith(b".upd_info\0")]
    if len(found) != 1:
        raise ValueError("Expected one .upd_info section in the AppImage runtime")
    offset, size = found[0]
    value = information.encode("ascii")
    if len(value) >= size or any(data[offset:offset + size]):
        raise ValueError("The .upd_info section is too small or already filled")
    data[offset:offset + len(value)] = value
    runtime.write_bytes(data)


def release_date():
    """The CHANGELOG date of this version, or None while it is unreleased."""
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    match = re.search(rf"^## \[{re.escape(VERSION)}\] - (\d{{4}}-\d{{2}}-\d{{2}})$", changelog, re.M)
    return match.group(1) if match else None


def metainfo(path):
    """AppStream metadata for software centres and the AppImage catalog."""
    raw = HOMEPAGE.replace("https://github.com/", "https://raw.githubusercontent.com/") + "/main/media/screenshots/"
    date = release_date()
    release = f'<release version="{VERSION}" date="{date}"/>' if date else f'<release version="{VERSION}"/>'
    e = lambda text: escape(text, {'"': "&quot;"})
    write(path, f"""<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>{e(APP_ID)}</id>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>{e(LICENSE)}</project_license>
  <name>{e(NAME)}</name>
  <summary>{e(BRAND["identity"]["tagline"])}</summary>
  <developer id="{e(".".join(APP_ID.split(".")[:2]))}">
    <name>{e(PUBLISHER)}</name>
  </developer>
  <description>
    <p>{e(NAME)} makes JPEG photos smaller without visible quality loss, offline. For each
    photo it first tries lossless rewrites, then re-encodings measured with the SSIMULACRA2
    perceptual metric, and keeps the smallest result that passes the chosen profile.</p>
    <ul>
      <li>Originals are never modified unless you ask; replacing keeps a verified backup</li>
      <li>Ultra HDR gain maps and Motion Photo videos are kept byte-for-byte</li>
      <li>EXIF, ICC profiles and XMP are preserved</li>
      <li>Lossless, maximum quality, balanced and maximum compression profiles</li>
      <li>Desktop app, command line tool and local MCP server for AI agents</li>
    </ul>
  </description>
  <launchable type="desktop-id">{e(APP_ID)}.desktop</launchable>
  <url type="homepage">{e(HOMEPAGE)}</url>
  <url type="bugtracker">{e(HOMEPAGE)}/issues</url>
  <url type="vcs-browser">{e(HOMEPAGE)}</url>
  <screenshots>
    <screenshot type="default">
      <caption>Queue with profiles and output options</caption>
      <image>{e(raw)}desktop-01-main.png</image>
    </screenshot>
    <screenshot>
      <caption>Queue after optimizing a batch of photos</caption>
      <image>{e(raw)}desktop-02-optimize.png</image>
    </screenshot>
    <screenshot>
      <caption>Converting images to another format</caption>
      <image>{e(raw)}desktop-04-convert2.png</image>
    </screenshot>
    <screenshot>
      <caption>Comparing output formats by file size and quality</caption>
      <image>{e(raw)}desktop-05-compare-formats.png</image>
    </screenshot>
    <screenshot>
      <caption>Session and history statistics</caption>
      <image>{e(raw)}desktop-07-statistics.png</image>
    </screenshot>
    <screenshot>
      <caption>Before and after comparison</caption>
      <image>{e(raw)}desktop-08-compare-quality1.jpg</image>
    </screenshot>
  </screenshots>
  <content_rating type="oars-1.1"/>
  <provides>
    <binary>{e(SLUG)}</binary>
    <binary>{e(DESKTOP)}</binary>
  </provides>
  <releases>
    {release}
  </releases>
</component>
""")
    if shutil.which("appstreamcli"):
        run("appstreamcli", "validate", "--no-net", "--explain", path)


def desktop_entry():
    """The application menu entry. Its MIME types add the app to "Open with";
    nothing here makes it the default for them."""
    mime = dict.fromkeys(name for kind in FILE_TYPES for name in kind["mime"])
    return f"""[Desktop Entry]
Type=Application
Name={NAME}
Comment={LABEL}
Exec={DESKTOP} %F
Icon={APP_ID}
Terminal=false
StartupWMClass={APP_ID}
Categories=Graphics;Photography;
MimeType={";".join(mime)};
"""


def mime_definitions():
    """shared-mime-info definitions for the types some distributions lack."""
    types = "".join(
        f"""  <mime-type type="{escape(kind["mime"][0])}">
    <comment>{escape(kind["define"])}</comment>
""" + "".join(f'    <glob pattern="*.{extension}"/>\n' for extension in kind["extensions"])
        + "  </mime-type>\n"
        for kind in FILE_TYPES if "define" in kind)
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
{types}</mime-info>
"""


def linux_tree(root, binaries, machine):
    for binary in (SLUG, DESKTOP):
        check_elf(binaries / binary, machine)
    share = root / "usr/share"
    payload(binaries, root / "usr/bin", share / "doc" / SLUG)
    desktop = share / "applications" / f"{APP_ID}.desktop"
    write(desktop, desktop_entry())
    run("desktop-file-validate", desktop)
    write(share / "mime/packages" / f"{APP_ID}.xml", mime_definitions())
    metainfo(share / "metainfo" / f"{APP_ID}.metainfo.xml")
    icons = share / "icons/hicolor"
    copy(LOGO, icons / f"scalable/apps/{APP_ID}.svg")
    png = icons / f"256x256/apps/{APP_ID}.png"
    png.parent.mkdir(parents=True)
    render_svg(LOGO, png, 256, 256)


def deb(root, out, machine):
    arch = MACHINES[machine][0]
    target = out / f"{SLUG}_{VERSION}-1_{arch}.deb"
    write(root / "DEBIAN/control", f"""Package: {SLUG}
Version: {VERSION}-1
Section: graphics
Priority: optional
Architecture: {arch}
Maintainer: {MAINTAINER}
Depends: libc6 (>= 2.35), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libvulkan1, libwayland-client0, libfontconfig1
Recommends: xdg-desktop-portal, libheif1, libheif-plugin-libde265, libheif-plugin-x265
Homepage: {HOMEPAGE}
Description: {LABEL}
""")
    run("dpkg-deb", "--build", "--root-owner-group", "-Zzstd", root, target)
    run("dpkg-deb", "--info", target)
    return target


def rpm(root, out, machine):
    top = root.parent / "rpm"
    spec = top / f"{SLUG}.spec"
    # Preserve the Rust binaries and retain RPM's automatic ELF dependencies.
    write(spec, f"""%global debug_package %{{nil}}
Name: {SLUG}
Version: {VERSION}
Release: 1
Summary: {LABEL}
License: {LICENSE}
URL: {HOMEPAGE}
Vendor: {PUBLISHER}
Packager: {MAINTAINER}
Requires: vulkan-loader, libwayland-client.so.0()(64bit), fontconfig
Recommends: xdg-desktop-portal
# HEIC uses the system libheif when installed (ADR 0017); HEVC may need a
# distribution-specific build such as RPM Fusion's libheif-freeworld.
Recommends: libheif.so.1()(64bit)

%description
{LABEL}

%install
mkdir -p "%{{buildroot}}"
cp -a "{root}/usr" "%{{buildroot}}/"

%files
/usr/bin/{SLUG}
/usr/bin/{DESKTOP}
/usr/share/applications/{APP_ID}.desktop
/usr/share/metainfo/{APP_ID}.metainfo.xml
/usr/share/mime/packages/{APP_ID}.xml
/usr/share/icons/hicolor/*/apps/{APP_ID}.*
/usr/share/doc/{SLUG}
""")
    tools = []
    if platform.machine() != machine:
        for tool in ("strip", "objdump"):
            path = shutil.which(f"{machine}-linux-gnu-{tool}")
            if not path:
                raise ValueError(f"Missing {machine} binutils ({tool})")
            tools.extend(["--define", f"__{tool} {path}"])
    run("rpmbuild", "-bb", "--target", machine, "--define", f"_topdir {top}", *tools, spec)
    package, = (top / "RPMS" / machine).glob("*.rpm")
    run("rpm", "-qpR", package)
    target = out / package.name
    copy(package, target)
    return target


def archlinux(root, out, machine):
    target = out / f"{SLUG}-{VERSION}-1-{machine}.pkg.tar.zst"
    size = sum(p.stat().st_size for p in (root / "usr").rglob("*") if p.is_file())
    write(root / ".PKGINFO", f"""pkgname = {SLUG}
pkgver = {VERSION}-1
pkgdesc = {LABEL}
url = {HOMEPAGE}
builddate = {int(time.time())}
packager = {MAINTAINER}
size = {size}
arch = {machine}
license = {LICENSE}
depend = glibc
depend = gcc-libs
depend = libxcb
depend = libxkbcommon
depend = libxkbcommon-x11
depend = vulkan-icd-loader
depend = wayland
depend = fontconfig
optdepend = xdg-desktop-portal: desktop file picker
optdepend = libheif: HEIC optimization
""")
    owner = ["--uid", "0", "--gid", "0", "--uname", "root", "--gname", "root"]
    run("bsdtar", "-czf", ".MTREE", "--format=mtree",
        "--options=!all,use-set,type,uid,gid,mode,time,size,sha256", *owner,
        ".PKGINFO", "usr", cwd=root)
    run("bsdtar", "--zstd", "-cf", target, *owner, ".PKGINFO", ".MTREE", "usr", cwd=root)
    run("bsdtar", "-tf", target)
    return target


def appimage(root, out, machine):
    work = root.parent
    runtime = work / "runtime"
    fetch(f"https://github.com/AppImage/type2-runtime/releases/download/{RUNTIME_VERSION}/runtime-{machine}",
          runtime, RUNTIME_SHA256[machine])
    check_elf(runtime, machine)
    # AppImageUpdate and similar tools look up this .zsync in the latest release.
    repository = HOMEPAGE.removeprefix("https://github.com/").replace("/", "|")
    embed_update_information(
        runtime, f"gh-releases-zsync|{repository}|latest|{SLUG}-*-{machine}.AppImage.zsync")
    share = root / "usr/share"
    docs = share / "doc" / SLUG
    fetch(f"https://raw.githubusercontent.com/AppImage/type2-runtime/{RUNTIME_VERSION}/LICENSE",
          docs / "AppImage-runtime.LICENSE", "aa154fc9070614bbe7921f89db11efd1dba7a1f3a41685958110e2230f9c0ca1")
    # Keep Vulkan, drivers and the windowing stack on the host. Bundle the
    # keyboard libraries that are often absent on Wayland-only installations.
    for package, soname in (("libxkbcommon0", "libxkbcommon.so.0"),
                            ("libxkbcommon-x11-0", "libxkbcommon-x11.so.0"),
                            ("libxcb-xkb1", "libxcb-xkb.so.1")):
        lib = Path("/usr/lib") / f"{machine}-linux-gnu" / soname
        check_elf(lib, machine)
        copy(lib, root / "usr/lib" / soname)
        copy(Path("/usr/share/doc") / package / "copyright", docs / (package + ".copyright"))
    copy(share / f"applications/{APP_ID}.desktop", root / f"{APP_ID}.desktop")
    copy(share / f"icons/hicolor/256x256/apps/{APP_ID}.png", root / f"{APP_ID}.png")
    (root / ".DirIcon").symlink_to(f"{APP_ID}.png")
    write(root / "AppRun", f"""#!/bin/sh
set -eu
export LD_LIBRARY_PATH="$APPDIR/usr/lib${{LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}}"
exec "$APPDIR/usr/bin/{DESKTOP}" "$@"
""", 0o755)
    squash = work / "filesystem.squashfs"
    run("mksquashfs", root, squash, "-all-root", "-noappend", "-no-progress", "-comp", "zstd")
    target = out / f"{SLUG}-{VERSION}-{machine}.AppImage"
    with target.open("wb") as stream:
        for part in (runtime, squash):
            with part.open("rb") as source:
                shutil.copyfileobj(source, stream)
    target.chmod(0o755)
    run("unsquashfs", "-s", "-o", str(runtime.stat().st_size), target)
    return target


def zsync(image):
    """Block checksums for delta updates; the AppImage must be next to it."""
    target = image.with_name(image.name + ".zsync")
    run("zsyncmake", "-u", image.name, "-o", target, image)
    return target


def info_plist():
    """The bundle's Info.plist. "Alternate" adds the app to "Open with"
    without making it the default."""
    identifiers = lambda kind: kind.get("utis") or [f'{APP_ID}.{kind["extensions"][0]}']
    numeric = VERSION.split("-")[0]
    return {
        "CFBundleName": NAME, "CFBundleDisplayName": NAME,
        "CFBundleIdentifier": APP_ID, "CFBundleExecutable": DESKTOP,
        "CFBundleIconFile": SLUG + ".icns", "CFBundlePackageType": "APPL",
        "CFBundleVersion": numeric, "CFBundleShortVersionString": numeric,
        "NSHighResolutionCapable": True,
        "CFBundleDocumentTypes": [{
            "CFBundleTypeRole": "Viewer", "LSHandlerRank": "Alternate",
            "LSItemContentTypes": list(dict.fromkeys(
                name for kind in FILE_TYPES for name in identifiers(kind))),
        }],
        "UTImportedTypeDeclarations": [{
            "UTTypeIdentifier": identifiers(kind)[0],
            "UTTypeDescription": kind["declare"],
            "UTTypeConformsTo": kind.get("conforms", ["public.image", "public.data"]),
            "UTTypeTagSpecification": {
                "public.filename-extension": kind["extensions"],
                "public.mime-type": kind["mime"],
            },
        } for kind in FILE_TYPES if "declare" in kind],
    }


def macos(work, out, machine, binaries):
    arch = "arm64" if machine == "aarch64" else "x86_64"
    for binary in (SLUG, DESKTOP):
        run("lipo", binaries / binary, "-verify_arch", arch)
    volume = work / "volume"
    app = volume / f"{NAME}.app"
    contents = app / "Contents"
    resources = contents / "Resources"
    payload(binaries, contents / "MacOS", resources / "Documentation")
    iconset = work / f"{SLUG}.iconset"
    iconset.mkdir()
    for points in (16, 32, 128, 256, 512):
        for factor, suffix in ((1, ""), (2, "@2x")):
            icon = iconset / f"icon_{points}x{points}{suffix}.png"
            render_svg(LOGO, icon, points * factor)
    run("iconutil", "-c", "icns", iconset, "-o", resources / f"{SLUG}.icns")
    (contents / "Info.plist").write_bytes(plistlib.dumps(info_plist()))
    run("plutil", "-lint", contents / "Info.plist")
    run("codesign", "--force", "--sign", "-", contents / "MacOS" / SLUG)
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", "--deep", "--strict", app)
    (volume / "Applications").symlink_to("/Applications")
    target = out / f"{SLUG}-{VERSION}-macos-{arch}.dmg"
    run("hdiutil", "create", "-volname", NAME, "-srcfolder", volume, "-format", "UDZO", target)
    run("hdiutil", "verify", target)
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", default=VERSION, help="expected Cargo workspace version")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/release")
    parser.add_argument("--out-dir", type=Path, default=ROOT / "dist")
    native = platform.machine()
    parser.add_argument("--arch", choices=MACHINES, default="aarch64" if native == "arm64" else native)
    args = parser.parse_args()
    if args.version != VERSION:
        parser.error(f"Expected version {VERSION}")
    if args.arch not in MACHINES or platform.system() not in ("Linux", "Darwin"):
        parser.error("Build on Linux or macOS for x86_64 or aarch64")
    out = args.out_dir.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f"{SLUG}-packages-") as directory:
        work = Path(directory)
        if platform.system() == "Darwin":
            packages = [macos(work, work, args.arch, args.bin_dir)]
        else:
            root = work / "tree"
            linux_tree(root, args.bin_dir, args.arch)
            packages = []
            for package in (deb, rpm, archlinux, appimage):
                # Package-specific metadata must never leak into another format.
                stage = work / package.__name__ / "root"
                shutil.copytree(root, stage)
                packages.append(package(stage, work, args.arch))
            packages.append(zsync(packages[-1]))  # the AppImage
        for package in packages:
            destination = out / package.name
            copy(package, destination, package.stat().st_mode & 0o777)
            write(out / (package.name + ".sha256"), f"{digest(destination)}  {package.name}\n")
            print(destination)


if __name__ == "__main__":
    main()
