"""Prepare verifiable Melcora external tool packages from official upstream sources."""
from __future__ import annotations
import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

REPOSITORY = 'Menely/Melcora'

for stream in (sys.stdout, sys.stderr):
    if hasattr(stream, 'reconfigure'):
        stream.reconfigure(encoding='utf-8', errors='replace')


def fetch(url: str) -> bytes:
    """Download URL payload using GitHub token when querying api.github.com."""
    accept = (
        'application/vnd.github+json'
        if 'api.github.com' in url
        else '*/*'
    )
    headers = {'User-Agent': 'Melcora-tool-packager/1', 'Accept': accept}
    host = urllib.parse.urlparse(url).hostname
    if os.environ.get('GH_TOKEN') and host == 'api.github.com':
        headers['Authorization'] = 'Bearer ' + os.environ['GH_TOKEN']
    request = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(request, timeout=180) as response:
        return response.read()


def text(url: str) -> str:
    """Fetch UTF-8 decoded text from URL."""
    return fetch(url).decode('utf-8')


def release(repo: str, pattern: str) -> tuple[str, str]:
    """Resolve the latest stable GitHub release version and matching asset URL."""
    data = json.loads(text('https://api.github.com/repos/' + repo + '/releases/latest'))
    if data['prerelease'] or data['draft']:
        raise ValueError('Expected a stable GitHub release')
    found = [a for a in data['assets'] if re.fullmatch(pattern, a['name'])]
    if len(found) != 1:
        raise ValueError(
            f'Ambiguous release asset in {repo}: {[a["name"] for a in found]}'
        )
    return data['tag_name'].lstrip('v'), found[0]['browser_download_url']


def safe_name(name: str) -> str:
    """Validate that an archive entry path is relative and cannot traverse directories."""
    name = name.replace('\\', '/')
    path = PurePosixPath(name)
    if path.is_absolute() or '..' in path.parts or ':' in name or not path.parts:
        raise ValueError('Unsafe archive path: ' + name)
    return name


def unpack(archive: Path, dest: Path, resolve_symlinks: bool = False) -> None:
    """Safely extract zip/tar/tar.xz archive while enforcing path and symlink policies."""
    dest.mkdir(parents=True, exist_ok=True)
    if zipfile.is_zipfile(archive):
        with zipfile.ZipFile(archive) as z:
            total = 0
            symlinks: list[str] = []
            for info in z.infolist():
                normalized = safe_name(info.filename)
                if stat.S_ISLNK(info.external_attr >> 16):
                    if not resolve_symlinks:
                        raise ValueError('Symbolic link found in archive')
                    symlinks.append(normalized)
                total += info.file_size
            if total > 4 * 1024**3:
                raise ValueError('Archive uncompressed size exceeds 4 GiB limit')
            z.extractall(dest)
            dest_root = dest.resolve()
            for link_name in symlinks:
                link_path = dest / link_name
                raw_target = link_path.read_text(encoding='utf-8').strip()
                target_rel = PurePosixPath(raw_target.replace('\\', '/'))
                if not raw_target or target_rel.is_absolute() or ':' in raw_target:
                    raise ValueError('Unsafe symbolic link in archive: ' + link_name)
                resolved_target = (link_path.parent / raw_target).resolve()
                if not resolved_target.is_relative_to(dest_root) or not resolved_target.is_file():
                    raise ValueError('Symbolic link target escapes package: ' + link_name)
                link_path.unlink()
                shutil.copy2(resolved_target, link_path)
    elif tarfile.is_tarfile(archive):
        with tarfile.open(archive) as source:
            for member in source.getmembers():
                safe_name(member.name)
                if member.issym() or member.islnk():
                    raise ValueError('Link entry found in source archive')
            source.extractall(dest, filter='data')
    else:
        names = subprocess.check_output(['tar', '-tf', str(archive)], text=True).splitlines()
        for name in names:
            safe_name(name)
        subprocess.run(['tar', '-xf', str(archive), '-C', str(dest)], check=True)
        for path in dest.rglob('*'):
            if path.is_symlink():
                raise ValueError('Symbolic link found in extracted archive')


def flatten(dest: Path, executable: str) -> None:
    """Move the directory containing `executable` to package root and preserve root docs."""
    matches = [p for p in dest.rglob('*') if p.is_file() and p.name == executable]
    if not matches:
        lowered = executable.lower()
        matches = [p for p in dest.rglob('*') if p.is_file() and p.name.lower() == lowered]
    if len(matches) != 1:
        raise ValueError(f'Expected single {executable}, found {len(matches)}')
    root = matches[0].parent
    if root == dest:
        return
    # Keep runtime layout in package root and preserve only external license/README files.
    work = dest.parent / (dest.name + '-flat')
    shutil.copytree(root, work)
    doc_keywords = ['license', 'copying', 'notice', 'readme']
    for path in dest.rglob('*'):
        if (
            path.is_file()
            and not path.is_relative_to(root)
            and any(x in path.name.lower() for x in doc_keywords)
        ):
            target = work / 'upstream-docs' / path.relative_to(dest)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)
    shutil.rmtree(dest)
    work.rename(dest)


def resolve_spec(identifier: str, platform: str):
    """Resolve upstream version, download URL, license, and primary binary for a tool."""
    win = platform == 'windows-x64'
    if identifier == 'deno':
        suffix = {
            'windows-x64': 'x86_64-pc-windows-msvc',
            'linux-x64': 'x86_64-unknown-linux-gnu',
            'macos-x64': 'x86_64-apple-darwin',
            'macos-arm64': 'aarch64-apple-darwin',
        }[platform]
        version, url = release('denoland/deno', 'deno-' + suffix + r'\.zip')
        return identifier, version, url, 'MIT', 'deno.exe' if win else 'deno'
    if identifier == 'yt-dlp':
        name = 'yt-dlp.exe' if win else 'yt-dlp_linux' if platform == 'linux-x64' else 'yt-dlp_macos'
        version, url = release('yt-dlp/yt-dlp', re.escape(name))
        return identifier, version, url, 'Unlicense', name
    if identifier == 'qpdf':
        pattern = {
            'windows-x64': r'qpdf-.*-mingw64\.zip',
            'linux-x64': r'qpdf-.*-bin-linux-x86_64\.zip',
            'macos-x64': r'qpdf-.*-bin-macos-x86_64\.zip',
            'macos-arm64': r'qpdf-.*-bin-macos-arm64\.zip',
        }[platform]
        version, url = release('qpdf/qpdf', pattern)
        return identifier, version, url, 'Apache-2.0', 'qpdf.exe' if win else 'qpdf'
    if identifier == 'ffmpeg':
        if win:
            version = text('https://www.gyan.dev/ffmpeg/builds/release-version').strip()
            url = 'https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-full.7z'
            return identifier, version, url, 'GPL-3.0-or-later', 'ffmpeg.exe'
        page = text('https://ffmpeg.org/releases/')
        version = max(
            re.findall(r'href="ffmpeg-([0-9]+\.[0-9]+(?:\.[0-9]+)?)\.tar\.xz"', page),
            key=lambda v: tuple(map(int, v.split('.'))),
        )
        url = f'https://ffmpeg.org/releases/ffmpeg-{version}.tar.xz'
        return identifier, version, url, 'GPL-3.0-or-later', '@build-ffmpeg'
    if identifier == 'mediainfo':
        if not win:
            latest = json.loads(
                text('https://api.github.com/repos/MediaArea/MediaInfoLib/releases/latest')
            )
            version = latest['tag_name'].lstrip('v')
            url = f'https://github.com/MediaArea/MediaInfoLib/archive/refs/tags/v{version}.tar.gz'
            return identifier, version, url, 'BSD-2-Clause', '@build-mediainfo'
        page = text('https://mediaarea.net/en/MediaInfo/Download/Windows')
        match = re.search(
            r'href="(//mediaarea.net/download/binary/libmediainfo0/[^"]+Windows_x64_WithoutInstaller.zip)"',
            page,
        )
        url = 'https:' + match[1]
        version = re.search(r'libmediainfo0/([^/]+)/', url)[1]
        return identifier, version, url, 'BSD-2-Clause', 'MediaInfo.dll'
    if identifier == 'mkvmerge':
        page = text('https://mkvtoolnix.download/windows/releases/')
        version = max(
            re.findall(r'href="\./([0-9.]+)/"', page),
            key=lambda v: tuple(map(int, v.split('.'))),
        )
        url = f'https://mkvtoolnix.download/windows/releases/{version}/mkvtoolnix-64-bit-{version}.zip'
        return identifier, version, url, 'GPL-2.0-or-later', 'mkvmerge.exe'
    if identifier == 'imagemagick':
        version, url = release('ImageMagick/ImageMagick', r'ImageMagick-.*-portable-Q16-x64\.7z')
        return identifier, version, url, 'ImageMagick', 'magick.exe'
    if identifier == 'qaac':
        version, url = release('nu774/qaac', r'qaac_.*\.zip')
        return identifier, version, url, 'MIT', 'qaac64.exe'
    if identifier == 'exiftool':
        page = text('https://exiftool.org/')
        if not win:
            url = re.search(
                r'href="(https://sourceforge.net/projects/exiftool/files/Image-ExifTool-[0-9.]+.tar.gz/download)"',
                page,
            )[1]
            version = re.search(r'Image-ExifTool-([0-9.]+).tar', url)[1]
            return identifier, version, url, 'Artistic-1.0-Perl OR GPL-1.0-or-later', 'exiftool'
        url = re.search(
            r'href="(https://sourceforge.net/projects/exiftool/files/exiftool-[0-9.]+_64.zip/download)"',
            page,
        )[1]
        version = re.search(r'exiftool-([0-9.]+)_64', url)[1]
        return identifier, version, url, 'Artistic-1.0-Perl OR GPL-1.0-or-later', 'exiftool(-k).exe'
    if identifier == 'libreoffice':
        page = text('https://portableapps.com/apps/office/libreoffice_portable')
        found = re.search(
            r'p=(https://download.documentfoundation.org/libreoffice/portable/[^&]+).*?f=(LibreOfficePortable_[^&"\s]+MultilingualStandard.paf.exe)',
            page,
        )
        url = found[1] + found[2]
        version = re.search(r'LibreOfficePortable_([0-9.]+)_', url)[1]
        return identifier, version, url, 'MPL-2.0', 'soffice.exe'
    if identifier == 'rembg':
        data = json.loads(text('https://pypi.org/pypi/rembg/json'))
        version = str(data['info']['version']).strip()
        if not version:
            raise ValueError('Failed to resolve latest rembg version from PyPI')
        if not re.fullmatch(r'[0-9]+(?:\.[0-9]+)*(?:\.post[0-9]+)?', version):
            raise ValueError(f'Expected stable rembg release, got: {version}')
        return identifier, version, 'https://pypi.org/pypi/rembg/json', 'MIT', '@build-rembg'
    raise ValueError('Unknown tool identifier: ' + identifier)


def specs(platform: str, only: str | None, failures: list[str], report: list[str]):
    """Yield resolved package specs for the given platform, recording any resolution errors."""
    identifiers = ['deno', 'yt-dlp', 'qpdf', 'ffmpeg', 'mediainfo', 'exiftool', 'rembg']
    if platform == 'windows-x64':
        identifiers += ['mkvmerge', 'imagemagick', 'qaac', 'libreoffice']
    selected = set(only.split(',')) if only else set(identifiers)
    unknown = selected - set(identifiers)
    if unknown:
        failures.extend(sorted(unknown))
        report.append('| Catalog | — | Unavailable: ' + ', '.join(sorted(unknown)) + ' |')
    for identifier in identifiers:
        if identifier not in selected:
            continue
        try:
            yield resolve_spec(identifier, platform)
        except Exception as error:
            failures.append(identifier)
            report.append(f'| {identifier} | — | Resolution error: {error} |')
            print(f'{identifier}: {error}', flush=True)


def build_video_libraries(work: Path, prefix: Path) -> list[Path]:
    """Download and statically build open audio/video codec libraries for Unix FFmpeg."""
    archives = []

    def source(name, url):
        archive = work / (name + '.tar.gz')
        archive.write_bytes(fetch(url))
        archives.append(archive)
        folder = work / (name + '-source')
        unpack(archive, folder)
        return next(folder.iterdir())

    opus_page = text('https://downloads.xiph.org/releases/opus/')
    opus_version = max(
        re.findall(r'href="opus-([0-9]+\.[0-9]+(?:\.[0-9]+)?)\.tar\.gz"', opus_page),
        key=lambda v: tuple(map(int, v.split('.'))),
    )
    opus = source('opus', 'https://downloads.xiph.org/releases/opus/opus-' + opus_version + '.tar.gz')
    lame = source('lame', 'https://downloads.sourceforge.net/project/lame/lame/3.100/lame-3.100.tar.gz')
    for root in [opus, lame]:
        subprocess.run(
            [
                'sh', 'configure',
                '--prefix=' + str(prefix),
                '--disable-shared',
                '--enable-static',
                '--with-pic',
                '--disable-dependency-tracking',
            ],
            cwd=root,
            check=True,
        )
        subprocess.run(['make', '-j' + str(os.cpu_count() or 2)], cwd=root, check=True)
        subprocess.run(['make', 'install'], cwd=root, check=True)
    x264 = source('x264', 'https://code.videolan.org/videolan/x264/-/archive/stable/x264-stable.tar.bz2')
    subprocess.run(
        [
            'sh', 'configure',
            '--prefix=' + str(prefix),
            '--enable-static',
            '--disable-cli',
            '--enable-pic',
            '--disable-asm',
        ],
        cwd=x264,
        check=True,
    )
    subprocess.run(['make', '-j' + str(os.cpu_count() or 2)], cwd=x264, check=True)
    subprocess.run(['make', 'install'], cwd=x264, check=True)
    tags = json.loads(
        text('https://api.bitbucket.org/2.0/repositories/multicoreware/x265_git/refs/tags?sort=-target.date&pagelen=100')
    )['values']
    version = max(
        (t['name'] for t in tags if re.fullmatch(r'[0-9]+\.[0-9]+(?:\.[0-9]+)?', t['name'])),
        key=lambda v: tuple(map(int, v.split('.'))),
    )
    x265 = source('x265', 'https://bitbucket.org/multicoreware/x265_git/get/' + version + '.tar.gz')
    svt_release = json.loads(
        text('https://gitlab.com/api/v4/projects/AOMediaCodec%2FSVT-AV1/releases/permalink/latest')
    )['tag_name']
    svt = source(
        'svt-av1',
        'https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/' + svt_release + '/SVT-AV1-' + svt_release + '.tar.gz',
    )
    cmake_targets = [
        ('x265', x265 / 'source', ['-DENABLE_SHARED=OFF', '-DENABLE_CLI=OFF', '-DENABLE_ASSEMBLY=OFF']),
        ('svt-av1', svt, ['-DBUILD_SHARED_LIBS=OFF', '-DBUILD_APPS=OFF', '-DBUILD_TESTING=OFF']),
    ]
    for name, root, options in cmake_targets:
        output = work / (name + '-build')
        subprocess.run(
            [
                'cmake', '-S', str(root), '-B', str(output),
                '-DCMAKE_BUILD_TYPE=Release',
                '-DCMAKE_POSITION_INDEPENDENT_CODE=ON',
                '-DCMAKE_INSTALL_PREFIX=' + str(prefix),
                *options,
            ],
            check=True,
        )
        subprocess.run(['cmake', '--build', str(output), '--parallel', str(os.cpu_count() or 2)], check=True)
        subprocess.run(['cmake', '--install', str(output)], check=True)
    return archives


def build_mediainfo_library(source: Path, zenroot: Path, work: Path, prefix: Path) -> None:
    """Build static ZenLib and shared MediaInfoLib via CMake without autotools."""
    parallel = str(os.cpu_count() or 2)
    zen_build = work / 'zenlib-build'
    media_build = work / 'mediainfo-build'
    builds = [
        (
            zenroot / 'Project/CMake',
            zen_build,
            [
                '-DCMAKE_POLICY_VERSION_MINIMUM=3.5',
                '-DCMAKE_INSTALL_LIBDIR=lib',
                '-DBUILD_SHARED_LIBS=OFF',
                '-DENABLE_UNICODE=ON',
            ],
        ),
        (
            source / 'Project/CMake',
            media_build,
            [
                '-DCMAKE_POLICY_VERSION_MINIMUM=3.5',
                '-DCMAKE_PREFIX_PATH=' + str(prefix),
                '-DBUILD_SHARED_LIBS=ON',
                '-DBUILD_ZENLIB=OFF',
                '-DBUILD_ZLIB=OFF',
                '-DCMAKE_DISABLE_FIND_PACKAGE_CURL=ON',
                '-DCMAKE_DISABLE_FIND_PACKAGE_TinyXML=ON',
            ],
        ),
    ]
    for project_dir, build_dir, options in builds:
        subprocess.run(
            [
                'cmake',
                '-S', str(project_dir),
                '-B', str(build_dir),
                '-DCMAKE_BUILD_TYPE=Release',
                '-DCMAKE_POSITION_INDEPENDENT_CODE=ON',
                '-DCMAKE_INSTALL_PREFIX=' + str(prefix),
                *options,
            ],
            check=True,
        )
        subprocess.run(['cmake', '--build', str(build_dir), '--parallel', parallel], check=True)
        subprocess.run(['cmake', '--install', str(build_dir)], check=True)


def ensure_seven_zip(work: Path) -> Path:
    """Download and extract standalone 7z.exe locally for unpacking Windows installers."""
    seven = work / '7zip-bootstrap/full/7z.exe'
    if seven.is_file():
        return seven
    bootstrap = work / '7zip-bootstrap'
    if bootstrap.exists():
        shutil.rmtree(bootstrap)
    bootstrap.mkdir(parents=True)
    page = text('https://www.7-zip.org/download.html')
    setup_url = re.search(r'href="(https://github.com/ip7z/7zip/releases/download/[^"]+/7z[0-9]+-x64.exe)"', page)[1]
    folder = setup_url.rsplit('/', 1)[0]
    minimal = bootstrap / '7zr.exe'
    minimal.write_bytes(fetch(folder + '/7zr.exe'))
    setup = bootstrap / '7zip.exe'
    setup.write_bytes(fetch(setup_url))
    full = bootstrap / 'full'
    subprocess.run([str(minimal), 'x', str(setup), '-o' + str(full), '-y'], check=True, capture_output=True)
    if not seven.is_file():
        raise ValueError('Failed to prepare 7z.exe for extraction')
    return seven


def extract_portable_office(archive: Path, dest: Path, work: Path) -> None:
    """Verify and unpack LibreOffice Portable installer without running the installer UI."""
    seven = ensure_seven_zip(work)
    listing = subprocess.check_output(
        [str(seven), 'l', '-slt', str(archive)], text=True, encoding='utf-8', errors='replace'
    )
    entries = listing.split('----------', 1)[-1]
    for name in re.findall(r'^Path = (.+)$', entries, re.M):
        safe_name(name)
    if 'Symbolic Link =' in entries or 'Hard Link =' in entries:
        raise ValueError('Link entry detected in portable archive')
    subprocess.run([str(seven), 'x', str(archive), '-o' + str(dest), '-y'], check=True, capture_output=True)


def remove_path(path: Path) -> None:
    """Remove a file or directory tree if it exists."""
    if path.is_dir():
        shutil.rmtree(path)
    elif path.exists():
        path.unlink()


def trim_mediainfo_windows(dest: Path) -> None:
    """Keep only MediaInfo.dll and required license/readme files."""
    license_src = dest / 'Developers' / 'License.html'
    if license_src.is_file():
        shutil.copy2(license_src, dest / 'License.html')
    for entry in list(dest.iterdir()):
        if entry.name in {'MediaInfo.dll', 'ReadMe.txt', 'License.html'}:
            continue
        remove_path(entry)


def trim_tool_package(identifier: str, platform: str, dest: Path) -> None:
    """Strip unused GUI binaries, help docs, dictionaries, and tests from a package."""
    win = platform == 'windows-x64'
    if identifier == 'mediainfo' and win:
        trim_mediainfo_windows(dest)
    elif identifier == 'ffmpeg':
        remove_path(dest / ('ffplay.exe' if win else 'ffplay'))
    elif identifier == 'imagemagick' and win:
        keep_names = {'magick.exe', 'LICENSE.txt', 'NOTICE.txt', 'upstream-docs'}
        for entry in list(dest.iterdir()):
            if entry.name in keep_names or entry.suffix.lower() in {'.xml', '.icc'}:
                continue
            remove_path(entry)
    elif identifier == 'mkvmerge' and win:
        keep_names = {'mkvmerge.exe', 'mkvextract.exe', 'mkvpropedit.exe', 'upstream-docs'}
        for entry in list(dest.iterdir()):
            if entry.name in keep_names:
                continue
            remove_path(entry)
    elif identifier == 'qpdf':
        unused = ['fix-qdf.exe', 'zlib-flate.exe'] if win else ['bin/fix-qdf', 'bin/zlib-flate', 'fix-qdf', 'zlib-flate']
        for name in unused:
            remove_path(dest / name)
        for pattern in ('*.lib', '*.pdb'):
            for extra in dest.glob(pattern):
                remove_path(extra)
    elif identifier == 'exiftool':
        perl_lib = dest / ('exiftool_files/lib' if win else 'lib')
        for unused_dir in ('TAP', 'Test', 'CPAN', 'ExtUtils'):
            remove_path(perl_lib / unused_dir)
        remove_path(perl_lib / 'Benchmark.pm')
        if win:
            for extra in ('readme_windows.txt', 'windows_exiftool.txt'):
                remove_path(dest / 'exiftool_files' / extra)
            remove_path(dest / 'upstream-docs')
        else:
            for extra_dir in ('t', 'html'):
                remove_path(dest / extra_dir)
    elif identifier == 'libreoffice' and win:
        for root_extra in ('help', 'readmes', 'CREDITS.fodt', 'extra_languages_removed.txt', 'update-settings.ini'):
            remove_path(dest / root_extra)
        share = dest / 'share'
        for share_extra in ('extensions', 'gallery', 'template', 'tipoftheday', 'toolbarmode', 'wizards', 'Scripts'):
            remove_path(share / share_extra)
        for icons_pack in (share / 'config').glob('images_*.zip'):
            remove_path(icons_pack)
        resource_dir = dest / 'program/resource'
        if resource_dir.is_dir():
            for locale_dir in list(resource_dir.iterdir()):
                if locale_dir.is_dir() and locale_dir.name not in {'common', 'ru', 'en_GB', 'en_US'}:
                    remove_path(locale_dir)
        for unused_exe in (
            'gengal.exe', 'minidump_upload.exe', 'odbcconfig.exe', 'opencltest.exe',
            'regview.exe', 'sbase.exe', 'scalc.exe', 'sdraw.exe', 'senddoc.exe',
            'simpress.exe', 'smath.exe', 'soffice_safe.exe', 'spsupp_helper.exe',
            'sweb.exe', 'swriter.exe', 'twain32shim.exe',
        ):
            remove_path(dest / 'program' / unused_exe)


def update_installed_registry(install_root: Path, updates: dict[str, dict]) -> None:
    """Atomically update the unified tools/packages.json registry."""
    registry_path = install_root / 'packages.json'
    registry = {'schema_version': 1, 'packages': {}}
    if registry_path.is_file():
        try:
            loaded = json.loads(registry_path.read_text(encoding='utf-8'))
            if isinstance(loaded, dict) and isinstance(loaded.get('packages'), dict):
                registry['packages'] = loaded['packages']
        except Exception as error:
            print(f'Warning: failed to read existing registry {registry_path}: {error}', flush=True)
    registry['packages'].update(updates)
    staging = install_root / f'.packages-{os.getpid()}.json.tmp'
    staging.write_text(json.dumps(registry, ensure_ascii=False, indent=2), encoding='utf-8')
    staging.replace(registry_path)


def populate_qaac_runtime(dest: Path, work: Path) -> None:
    """Extract Apple CoreAudio DLLs (QTfiles64) from official iTunes installer without system install."""
    seven = ensure_seven_zip(work)
    stage = work / 'qaac-itunes'
    if stage.exists():
        shutil.rmtree(stage)
    stage.mkdir(parents=True)
    installer = stage / 'iTunes64Setup.exe'
    installer.write_bytes(fetch('https://www.apple.com/itunes/download/win64'))
    unpacked = stage / 'unpacked'
    unpacked.mkdir()
    subprocess.run([str(seven), 'x', str(installer), '-o' + str(unpacked), '-y'], check=True, capture_output=True)
    msi_candidates = sorted(unpacked.rglob('AppleApplicationSupport64.msi')) or sorted(unpacked.rglob('iTunes64.msi'))
    if not msi_candidates:
        raise ValueError('AppleApplicationSupport64.msi not found inside Apple installer')
    msi_out = stage / 'msi-out'
    msi_out.mkdir()
    subprocess.run(['msiexec', '/a', str(msi_candidates[0]), '/qn', f'TARGETDIR={msi_out}'], check=True, capture_output=True)
    core_dlls = list(msi_out.rglob('CoreAudioToolbox.dll'))
    if not core_dlls:
        raise ValueError('Failed to extract CoreAudioToolbox.dll from AppleApplicationSupport64.msi')
    runtime_dir = dest / 'QTfiles64'
    runtime_dir.mkdir(exist_ok=True)
    for dll in core_dlls[0].parent.glob('*.dll'):
        shutil.copy2(dll, runtime_dir / dll.name)
    shutil.rmtree(stage)


def install_copy(source: Path, target: Path) -> None:
    """Atomically install a prepared tool directory, preserving existing QTfiles64 when needed."""
    target.parent.mkdir(parents=True, exist_ok=True)
    backup = target.with_name(target.name + '.previous')
    if backup.exists():
        raise ValueError('Check leftover backup directory before installing: ' + str(backup))
    if target.name == 'qaac' and target.exists():
        # Preserve Apple runtime from an existing installation if already present.
        for path in source.rglob('*'):
            if path.is_file():
                destination = target / path.relative_to(source)
                destination.parent.mkdir(parents=True, exist_ok=True)
                staged = destination.with_suffix(destination.suffix + '.new')
                shutil.copy2(path, staged)
                staged.replace(destination)
        return
    if target.exists():
        target.rename(backup)
    try:
        shutil.copytree(source, target)
        if target.name == 'qaac' and (backup / 'QTfiles64').exists():
            shutil.copytree(backup / 'QTfiles64', target / 'QTfiles64', dirs_exist_ok=True)
    except Exception:
        if target.exists():
            shutil.rmtree(target)
        if backup.exists():
            backup.rename(target)
        raise
    if backup.exists():
        shutil.rmtree(backup)


def rembg_install_packages(platform: str, version: str) -> list[str]:
    """Return pip package requirements for building CPU-only `rembg` on the target platform."""
    packages = [f'rembg[cpu,cli]=={version}', 'pyinstaller']
    # Upstream macosx_x86_64 wheels stopped at onnxruntime 1.23.2, numba 0.62.1, and
    # llvmlite 0.45.1; numba 0.62.1 also constrains numpy below 2.4 for rembg.
    if platform == 'macos-x64':
        packages[0:0] = [
            'onnxruntime==1.23.2',
            'numba==0.62.1',
            'llvmlite==0.45.1',
        ]
    return packages


def is_matching_host_platform(target_platform: str) -> bool:
    """Return True when the current OS and CPU architecture match `target_platform`."""
    import platform as host_platform

    machine = host_platform.machine().lower()
    is_x64 = machine in {'amd64', 'x86_64', 'x64'}
    is_arm64 = machine in {'arm64', 'aarch64'}
    if target_platform == 'windows-x64':
        return os.name == 'nt' and is_x64
    if target_platform == 'linux-x64':
        return sys.platform.startswith('linux') and is_x64
    if target_platform == 'macos-x64':
        return sys.platform == 'darwin' and is_x64
    if target_platform == 'macos-arm64':
        return sys.platform == 'darwin' and is_arm64
    return False


def build_rembg_package(dest: Path, work: Path, platform: str, version: str) -> str:
    """Build a standalone CPU-only `rembg` CLI bundle via PyInstaller without ONNX weights."""
    win = platform == 'windows-x64'
    exe_name = 'rembg.exe' if win else 'rembg'
    venv_dir = work / 'rembg-venv'
    if venv_dir.exists():
        shutil.rmtree(venv_dir)
    subprocess.run([sys.executable, '-m', 'venv', str(venv_dir)], check=True)
    venv_python = venv_dir / ('Scripts/python.exe' if win else 'bin/python')
    subprocess.run([str(venv_python), '-m', 'pip', 'install', '--upgrade', 'pip'], check=True)
    pip_cmd = [str(venv_python), '-m', 'pip', 'install', '--no-cache-dir']
    if platform == 'macos-x64':
        # Fail fast instead of compiling LLVM/numba/onnxruntime from source on Intel macOS.
        pip_cmd.append('--only-binary=onnxruntime,numba,llvmlite')
    pip_cmd.extend(rembg_install_packages(platform, version))
    subprocess.run(pip_cmd, check=True)
    entry_script = work / 'rembg_entry.py'
    entry_script.write_text(
        'from rembg.cli import main\n\nif __name__ == "__main__":\n    main()\n',
        encoding='utf-8',
    )
    dist_dir = work / 'rembg-dist'
    build_dir = work / 'rembg-build'
    spec_dir = work / 'rembg-spec'
    for folder in (dist_dir, build_dir, spec_dir):
        if folder.exists():
            shutil.rmtree(folder)
    pyinstaller_cmd = [
        str(venv_python), '-m', 'PyInstaller',
        '--onedir', '--noconfirm', '--clean', '--noupx', '--console',
        '--name', 'rembg',
        '--distpath', str(dist_dir),
        '--workpath', str(build_dir),
        '--specpath', str(spec_dir),
        '--collect-all', 'rembg',
        '--collect-all', 'onnxruntime',
        '--collect-all', 'pymatting',
        '--collect-all', 'skimage',
        '--hidden-import', 'onnxruntime.capi.onnxruntime_pybind11_state',
        '--hidden-import', 'PIL',
        '--hidden-import', 'numpy',
        '--hidden-import', 'tqdm',
        '--hidden-import', 'pooch',
        '--hidden-import', 'filetype',
        '--hidden-import', 'click',
        '--copy-metadata', 'rembg',
        '--copy-metadata', 'onnxruntime',
        '--copy-metadata', 'pymatting',
        '--copy-metadata', 'jsonschema',
        '--exclude-module', 'gradio',
        '--exclude-module', 'tkinter',
        '--exclude-module', 'matplotlib',
        '--exclude-module', 'IPython',
        '--exclude-module', 'pytest',
        str(entry_script),
    ]
    subprocess.run(pyinstaller_cmd, check=True)
    bundle_dir = dist_dir / 'rembg'
    if not (bundle_dir / exe_name).is_file():
        raise ValueError(f'PyInstaller did not produce expected executable: {exe_name}')
    if dest.exists():
        shutil.rmtree(dest)
    shutil.copytree(bundle_dir, dest)
    (dest / 'LICENSE-rembg.txt').write_text(
        f'rembg {version} (MIT License)\nSource: https://github.com/danielgatis/rembg\n'
        'Bundled as a standalone CPU CLI with PyInstaller. ONNX model weights are downloaded separately.\n',
        encoding='utf-8',
    )
    return exe_name


def build(args):
    """Download, verify, trim, package, and optionally install tools for the target platform."""
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    started = datetime.datetime.now(datetime.timezone.utc).isoformat()
    manifest = {'schema_version': 1, 'generated_at': started, 'repository': REPOSITORY, 'packages': []}
    report = [
        f'### {args.platform}',
        '',
        f'Started (UTC): `{started}`',
        '',
        '| Tool | Version | Status |',
        '|---|---|---|',
    ]
    failures = []
    installed_updates = {}
    with tempfile.TemporaryDirectory(prefix='melcora-tools-', dir=out) as temporary:
        work = Path(temporary)
        for identifier, version, url, license_name, exe in specs(args.platform, args.only, failures, report):
            if args.only and identifier not in args.only.split(','):
                continue
            try:
                if identifier == 'rembg':
                    print(f'{identifier}: {version} - building standalone CLI', flush=True)
                    data = fetch(url)
                    dest = work / identifier
                    exe = build_rembg_package(dest, work, args.platform, version)
                elif identifier == 'yt-dlp':
                    print(f'{identifier}: {version} - downloading', flush=True)
                    data = fetch(url)
                    archive = work / (identifier + '.archive')
                    archive.write_bytes(data)
                    dest = work / identifier
                    dest.mkdir()
                    (dest / exe).write_bytes(data)
                    if args.platform != 'windows-x64':
                        (dest / exe).chmod(0o755)
                else:
                    print(f'{identifier}: {version} - downloading', flush=True)
                    data = fetch(url)
                    archive = work / (identifier + '.archive')
                    archive.write_bytes(data)
                    dest = work / identifier
                    if identifier == 'libreoffice':
                        extract_portable_office(archive, dest, work)
                        root = next(p.parent for p in dest.rglob('soffice.exe') if p.parent.name == 'program')
                        flat = work / 'libreoffice-native'
                        shutil.copytree(root.parent, flat)
                        shutil.rmtree(dest)
                        flat.rename(dest)
                        exe = 'program/soffice.exe'
                    elif identifier == 'qpdf' and args.platform != 'windows-x64':
                        unpack(archive, dest, resolve_symlinks=True)
                        exe = 'bin/qpdf'
                    else:
                        unpack(archive, dest)
                        if exe == '@build-ffmpeg':
                            source = next(dest.iterdir())
                            prefix = work / 'ffmpeg-native'
                            dependencies = build_video_libraries(work, prefix)
                            env = os.environ.copy()
                            env['PKG_CONFIG_PATH'] = (
                                str(prefix / 'lib/pkgconfig') + os.pathsep + str(prefix / 'lib64/pkgconfig')
                            )
                            subprocess.run(
                                [
                                    str(source / 'configure'),
                                    '--prefix=' + str(prefix),
                                    '--disable-doc',
                                    '--disable-autodetect',
                                    '--enable-gpl',
                                    '--enable-version3',
                                    '--disable-shared',
                                    '--enable-static',
                                    '--disable-x86asm',
                                    '--enable-libx264',
                                    '--enable-libx265',
                                    '--enable-libsvtav1',
                                    '--enable-libmp3lame',
                                    '--enable-libopus',
                                    '--pkg-config-flags=--static',
                                    '--extra-cflags=-I' + str(prefix / 'include'),
                                    '--extra-ldflags=-L' + str(prefix / 'lib'),
                                ],
                                cwd=source,
                                env=env,
                                check=True,
                            )
                            subprocess.run(['make', '-j' + str(os.cpu_count() or 2)], cwd=source, check=True)
                            subprocess.run(['make', 'install'], cwd=source, check=True)
                            shutil.rmtree(dest)
                            shutil.copytree(prefix / 'bin', dest)
                            shutil.copy2(archive, dest / 'corresponding-source.tar.xz')
                            for dependency in dependencies:
                                shutil.copy2(dependency, dest / dependency.name)
                            exe = 'ffmpeg'
                            (dest / exe).rename(dest / 'm-ffmpeg')
                            (dest / 'ffprobe').rename(dest / 'm-ffprobe')
                            exe = 'm-ffmpeg'
                        elif exe == '@build-mediainfo':
                            source = next(dest.iterdir())
                            zen = work / 'zen'
                            zen.mkdir()
                            d = json.loads(text('https://api.github.com/repos/MediaArea/ZenLib/releases/latest'))
                            zenarchive = work / 'zen.tar.gz'
                            zenarchive.write_bytes(
                                fetch('https://github.com/MediaArea/ZenLib/archive/refs/tags/' + d['tag_name'] + '.tar.gz')
                            )
                            unpack(zenarchive, zen)
                            zenroot = next(zen.iterdir())
                            prefix = work / 'media-native'
                            build_mediainfo_library(source, zenroot, work, prefix)
                            legal = prefix / 'legal'
                            legal.mkdir()
                            for label, upstream in [('MediaInfoLib', source), ('ZenLib', zenroot)]:
                                for item in upstream.glob('*'):
                                    if item.is_file() and any(word in item.name.lower() for word in ['license', 'copying', 'notice']):
                                        shutil.copy2(item, legal / (label + '-' + item.name))
                            shutil.rmtree(dest)
                            dest.mkdir()
                            shutil.copytree(legal, dest / 'licenses')
                            exe = 'libmediainfo.0.dylib' if args.platform.startswith('macos') else 'libmediainfo.so.0'
                            shutil.copy2(prefix / 'lib' / exe, dest / exe)
                        else:
                            flatten(dest, exe)
                if identifier == 'ffmpeg' and args.platform == 'windows-x64':
                    (dest / 'ffmpeg.exe').rename(dest / 'm-ffmpeg.exe')
                    (dest / 'ffprobe.exe').rename(dest / 'm-ffprobe.exe')
                    exe = 'm-ffmpeg.exe'
                elif identifier == 'exiftool' and args.platform == 'windows-x64':
                    (dest / exe).rename(dest / 'exiftool.exe')
                    exe = 'exiftool.exe'
                elif identifier == 'qaac' and args.platform == 'windows-x64':
                    populate_qaac_runtime(dest, work)
                elif identifier == 'yt-dlp' and args.platform != 'windows-x64':
                    (dest / exe).rename(dest / 'yt-dlp')
                    exe = 'yt-dlp'
                trim_tool_package(identifier, args.platform, dest)
                if args.platform != 'windows-x64':
                    for executable in [dest / exe, *dest.glob('m-ffprobe')]:
                        if executable.is_file():
                            executable.chmod(0o755)
                metadata = {
                    'id': identifier,
                    'platform': args.platform,
                    'version': version,
                    'source_url': url,
                    'source_sha256': hashlib.sha256(data).hexdigest(),
                    'updated_at': started,
                    'license': license_name,
                }
                # Run smoke checks only when running on the matching host platform.
                if identifier == 'rembg' and is_matching_host_platform(args.platform):
                    # Invoke `p --help` rather than `--version` fast-path so onnxruntime,
                    # pymatting, skimage, and PIL imports are verified inside the bundle.
                    subprocess.run([str(dest / exe), 'p', '--help'], check=True, capture_output=True, timeout=90)
                elif args.platform == 'windows-x64' and os.name == 'nt' and identifier not in ['mediainfo', 'qaac', 'libreoffice']:
                    flag = {
                        'imagemagick': '-version',
                        'exiftool': '-ver',
                        'mkvmerge': '--version',
                        'ffmpeg': '-version',
                    }.get(identifier, '--version')
                    subprocess.run([str(dest / exe), flag], check=True, capture_output=True, timeout=45)
                name = f'{identifier}-{args.platform}-{version}.zip'
                package = out / name
                with zipfile.ZipFile(package, 'w', compression=zipfile.ZIP_STORED, allowZip64=False) as z:
                    for p in sorted(dest.rglob('*')):
                        if p.is_file():
                            z.write(p, p.relative_to(dest).as_posix())
                if package.stat().st_size >= 2 * 1024**3:
                    raise ValueError('Package exceeds GitHub Release 2 GiB asset limit')
                with package.open('rb') as stream:
                    digest = hashlib.file_digest(stream, 'sha256').hexdigest()
                name = f'{identifier}-{args.platform}-{version}-{digest[:12]}.zip'
                final_package = out / name
                package.replace(final_package)
                package = final_package
                required = [exe]
                if identifier == 'ffmpeg':
                    required += ['m-ffprobe.exe' if args.platform == 'windows-x64' else 'm-ffprobe']
                if identifier == 'mkvmerge':
                    required += ['mkvextract.exe', 'mkvpropedit.exe']
                if identifier == 'qaac':
                    required += ['refalac64.exe', 'QTfiles64/CoreAudioToolbox.dll']
                for required_file in required:
                    if not (dest / required_file).is_file():
                        raise ValueError('Missing required file: ' + required_file)
                manifest['packages'].append({
                    'id': identifier,
                    'platform': args.platform,
                    'version': version,
                    'url': f'https://github.com/{REPOSITORY}/releases/download/tools/{name}',
                    'sha256': digest,
                    'size': package.stat().st_size,
                    'files': required,
                    'license': license_name,
                })
                if args.install:
                    install_copy(dest, args.install.resolve() / identifier)
                    installed_updates[identifier] = metadata
                report.append(f'| {identifier} | {version} | Ready |')
                print(f'{identifier}: ready', flush=True)
            except Exception as error:
                failures.append(identifier)
                safe_err = str(error).replace('\n', ' ')
                report.append(f'| {identifier} | {version} | Failed: {safe_err} |')
                print(f'{identifier}: {error}', flush=True)
    (out / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding='utf-8')
    report.extend([
        '',
        '- **QAAC (Windows):** bundles Apple CoreAudio DLLs (`QTfiles64`) extracted from official iTunes distribution.',
        '- **LibreOffice Portable (Windows):** trimmed headless layout without help files, spellcheck dictionaries, or GUI icon packs.',
        '- **Trimmed packages:** unused helper binaries, SDK samples, GUI launchers, and tests are stripped before ZIP packaging.',
        '- **Unix FFmpeg:** statically built from upstream sources with x264, x265, SVT-AV1, LAME, and Opus.',
        '- **Unix toolset:** bundles FFmpeg, MediaInfoLib, Deno, yt-dlp, QPDF, ExifTool (requires system Perl), and rembg CLI (CPU); ImageMagick, MKVToolNix, and LibreOffice fall back to system PATH.',
        '- **rembg (all platforms):** PyInstaller onedir CPU CLI without bundled ONNX weights or Gradio UI; pins `onnxruntime==1.23.2`, `numba==0.62.1`, and `llvmlite==0.45.1` on Intel macOS (`macos-x64`), models are downloaded separately in-app into `models/background-remover/`.',
    ])
    (out / 'report.md').write_text('\n'.join(report) + '\n', encoding='utf-8')
    if args.install and installed_updates:
        update_installed_registry(args.install.resolve(), installed_updates)
    if failures:
        raise SystemExit('Package preparation failed for: ' + ', '.join(failures))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--platform', choices=['windows-x64', 'linux-x64', 'macos-x64', 'macos-arm64'], required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--install', type=Path)
    parser.add_argument('--only')
    build(parser.parse_args())
