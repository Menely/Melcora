"""Unit tests for Melcora tool package preparation and archive safety."""
import importlib.util
import json
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch


def setUpModule():
    """Ensure workspace temp directory exists before running tests."""
    (Path(__file__).parents[2] / 'temp').mkdir(exist_ok=True)


spec = importlib.util.spec_from_file_location(
    'package_tools',
    Path(__file__).parents[2] / 'scripts/package_tools.py',
)
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)


class Paths(unittest.TestCase):
    """Tests validating safe archive path checks."""

    def test_rejects_traversal_and_absolute(self):
        for name in ['../bad', '/tmp/bad', 'C:/bad', 'x/../../bad', '..\\bad']:
            with self.assertRaises(ValueError):
                m.safe_name(name)

    def test_accepts_relative(self):
        self.assertEqual(m.safe_name('bin/tool.exe'), 'bin/tool.exe')


class ArchiveSafety(unittest.TestCase):
    """Tests validating zip extraction safety, trimming, and registry updates."""

    def test_rejects_archive_traversal_before_writing(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp)
            archive = root / 'bad.zip'
            with zipfile.ZipFile(archive, 'w') as z:
                z.writestr('../outside', 'bad')
            with self.assertRaises(ValueError):
                m.unpack(archive, root / 'output')
            self.assertFalse((root / 'outside').exists())

    def test_rejects_zip_symlink(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp)
            archive = root / 'link.zip'
            with zipfile.ZipFile(archive, 'w') as z:
                info = zipfile.ZipInfo('link')
                info.external_attr = 0o120777 << 16
                z.writestr(info, '/etc/passwd')
            with self.assertRaises(ValueError):
                m.unpack(archive, root / 'output')

    def test_unpack_resolves_internal_symlinks_only_when_allowed(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp)
            good = root / 'good.zip'
            with zipfile.ZipFile(good, 'w') as z:
                z.writestr('lib/libqpdf.so.30.4.2', b'real-lib')
                info = zipfile.ZipInfo('lib/libqpdf.so.30')
                info.external_attr = 0o120777 << 16
                z.writestr(info, 'libqpdf.so.30.4.2')
            m.unpack(good, root / 'out', resolve_symlinks=True)
            self.assertEqual((root / 'out/lib/libqpdf.so.30').read_bytes(), b'real-lib')
            self.assertFalse((root / 'out/lib/libqpdf.so.30').is_symlink())

            bad = root / 'escape.zip'
            with zipfile.ZipFile(bad, 'w') as z:
                info = zipfile.ZipInfo('lib/bad')
                info.external_attr = 0o120777 << 16
                z.writestr(info, '../../outside')
            with self.assertRaises(ValueError):
                m.unpack(bad, root / 'out_bad', resolve_symlinks=True)

    def test_flatten_preserves_licenses(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp) / 'tool'
            (root / 'upstream/bin').mkdir(parents=True)
            (root / 'upstream/bin/tool.exe').write_bytes(b'tool')
            (root / 'upstream/LICENSE').write_text('license', encoding='utf-8')
            m.flatten(root, 'tool.exe')
            self.assertTrue((root / 'tool.exe').is_file())
            self.assertTrue(any(p.name == 'LICENSE' for p in (root / 'upstream-docs').rglob('*')))

    def test_flatten_ignores_case_colliding_directories(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp) / 'exiftool'
            (root / 'Image-ExifTool/lib/Image/ExifTool').mkdir(parents=True)
            (root / 'Image-ExifTool/exiftool').write_bytes(b'#!/usr/bin/env perl\n')
            (root / 'Image-ExifTool/lib/Image/ExifTool/Exif.pm').write_bytes(b'package Exif;\n')
            m.flatten(root, 'exiftool')
            self.assertTrue((root / 'exiftool').is_file())
            self.assertTrue((root / 'lib/Image/ExifTool/Exif.pm').is_file())

    def test_trim_mediainfo_windows_keeps_only_dll_and_docs(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp) / 'mediainfo'
            (root / 'Developers/Contrib').mkdir(parents=True)
            (root / 'MediaInfo.dll').write_bytes(b'dll')
            (root / 'ReadMe.txt').write_text('readme', encoding='utf-8')
            (root / 'Developers/License.html').write_text('license', encoding='utf-8')
            (root / 'MediaInfo_InfoTip.dll').write_bytes(b'infotip')
            (root / 'Developers/Contrib/sample.cpp').write_text('cpp', encoding='utf-8')
            m.trim_mediainfo_windows(root)
            self.assertTrue((root / 'MediaInfo.dll').is_file())
            self.assertTrue((root / 'ReadMe.txt').is_file())
            self.assertTrue((root / 'License.html').is_file())
            self.assertFalse((root / 'Developers').exists())
            self.assertFalse((root / 'MediaInfo_InfoTip.dll').exists())

    def test_trim_tool_package_removes_unused_binaries_and_gui_assets(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp)
            im = root / 'imagemagick'
            im.mkdir()
            for name in ('magick.exe', 'identify.exe', 'mogrify.exe', 'colors.xml', 'LICENSE.txt', 'ChangeLog.md'):
                (im / name).write_bytes(b'x')
            m.trim_tool_package('imagemagick', 'windows-x64', im)
            self.assertTrue((im / 'magick.exe').is_file())
            self.assertTrue((im / 'colors.xml').is_file())
            self.assertTrue((im / 'LICENSE.txt').is_file())
            self.assertFalse((im / 'identify.exe').exists())
            self.assertFalse((im / 'ChangeLog.md').exists())

            mkv = root / 'mkvmerge'
            (mkv / 'data').mkdir(parents=True)
            (mkv / 'doc').mkdir()
            (mkv / 'tools').mkdir()
            (mkv / 'mkvmerge.exe').write_bytes(b'x')
            (mkv / 'mkvextract.exe').write_bytes(b'x')
            (mkv / 'mkvpropedit.exe').write_bytes(b'x')
            (mkv / 'mkvtoolnix-gui.exe').write_bytes(b'x')
            (mkv / 'mkvinfo.exe').write_bytes(b'x')
            (mkv / 'tools' / 'bluray_dump.exe').write_bytes(b'x')
            m.trim_tool_package('mkvmerge', 'windows-x64', mkv)
            self.assertTrue((mkv / 'mkvmerge.exe').is_file())
            self.assertFalse((mkv / 'data').exists())
            self.assertFalse((mkv / 'mkvtoolnix-gui.exe').exists())
            self.assertFalse((mkv / 'mkvinfo.exe').exists())
            self.assertFalse((mkv / 'tools').exists())
            self.assertFalse((mkv / 'doc').exists())

            lo = root / 'libreoffice'
            (lo / 'program').mkdir(parents=True)
            (lo / 'program/resource/ru').mkdir(parents=True)
            (lo / 'program/resource/fr').mkdir(parents=True)
            (lo / 'help').mkdir()
            (lo / 'share/extensions/dict-de').mkdir(parents=True)
            (lo / 'share/config/soffice.cfg').mkdir(parents=True)
            (lo / 'share/gallery').mkdir(parents=True)
            (lo / 'program/soffice.exe').write_bytes(b'x')
            (lo / 'program/swriter.exe').write_bytes(b'x')
            (lo / 'share/config/images_colibre.zip').write_bytes(b'x')
            (lo / 'CREDITS.fodt').write_bytes(b'x')
            m.trim_tool_package('libreoffice', 'windows-x64', lo)
            self.assertTrue((lo / 'program/soffice.exe').is_file())
            self.assertTrue((lo / 'program/resource/ru').is_dir())
            self.assertFalse((lo / 'program/resource/fr').exists())
            self.assertFalse((lo / 'program/swriter.exe').exists())
            self.assertTrue((lo / 'share/config/soffice.cfg').is_dir())
            self.assertFalse((lo / 'help').exists())
            self.assertFalse((lo / 'share/extensions').exists())
            self.assertFalse((lo / 'share/gallery').exists())
            self.assertFalse((lo / 'share/config/images_colibre.zip').exists())
            self.assertFalse((lo / 'CREDITS.fodt').exists())

            exif = root / 'exiftool'
            (exif / 'exiftool_files/lib/Image/ExifTool').mkdir(parents=True)
            (exif / 'exiftool_files/lib/Test').mkdir(parents=True)
            (exif / 'exiftool.exe').write_bytes(b'x')
            (exif / 'exiftool_files/perl.exe').write_bytes(b'x')
            (exif / 'exiftool_files/lib/Image/ExifTool/Exif.pm').write_bytes(b'x')
            m.trim_tool_package('exiftool', 'windows-x64', exif)
            self.assertTrue((exif / 'exiftool.exe').is_file())
            self.assertTrue((exif / 'exiftool_files/lib/Image/ExifTool/Exif.pm').is_file())
            self.assertFalse((exif / 'exiftool_files/lib/Test').exists())

            install_dir = root / 'installed'
            install_dir.mkdir()
            m.update_installed_registry(install_dir, {'ffmpeg': {'id': 'ffmpeg', 'version': '8.1'}})
            m.update_installed_registry(install_dir, {'qaac': {'id': 'qaac', 'version': '3.07'}})
            saved = json.loads((install_dir / 'packages.json').read_text(encoding='utf-8'))
            self.assertEqual(sorted(saved['packages'].keys()), ['ffmpeg', 'qaac'])


class Discovery(unittest.TestCase):
    """Tests validating selective discovery and resilient error handling."""

    def test_failure_is_reported_and_next_tool_is_resolved(self):
        failures = []
        report = []

        def resolve(identifier, platform):
            if identifier == 'deno':
                raise OSError('upstream unavailable')
            return (identifier, '1', 'https://example.test', 'MIT', 'tool')

        with patch.object(m, 'resolve_spec', side_effect=resolve):
            result = list(m.specs('linux-x64', 'deno,yt-dlp', failures, report))
        self.assertEqual(failures, ['deno'])
        self.assertEqual(result[0][0], 'yt-dlp')
        self.assertIn('upstream unavailable', report[0])

    def test_only_does_not_contact_unselected_sources(self):
        with patch.object(m, 'resolve_spec', return_value=('deno', '1', 'url', 'MIT', 'deno')) as resolve:
            list(m.specs('linux-x64', 'deno', [], []))
            resolve.assert_called_once_with('deno', 'linux-x64')

    def test_rembg_is_included_for_all_platforms_and_resolves_from_pypi(self):
        payload = json.dumps({'info': {'version': '2.0.93', 'license': 'MIT'}})
        for platform in ('windows-x64', 'linux-x64', 'macos-x64', 'macos-arm64'):
            with patch.object(m, 'text', return_value=payload):
                result = list(m.specs(platform, 'rembg', [], []))
            self.assertEqual(
                result,
                [('rembg', '2.0.93', 'https://pypi.org/pypi/rembg/json', 'MIT', '@build-rembg')],
            )

    def test_rembg_rejects_prerelease_and_pins_intel_macos_wheels(self):
        prerelease = json.dumps({'info': {'version': '2.1.0rc1', 'license': 'MIT'}})
        with patch.object(m, 'text', return_value=prerelease):
            with self.assertRaises(ValueError):
                m.resolve_spec('rembg', 'linux-x64')
        intel_pins = ('onnxruntime==1.23.2', 'numba==0.62.1', 'llvmlite==0.45.1')
        intel_packages = m.rembg_install_packages('macos-x64', '2.0.93')
        for pin in intel_pins:
            self.assertIn(pin, intel_packages)
            for other_platform in ('macos-arm64', 'linux-x64', 'windows-x64'):
                self.assertNotIn(pin, m.rembg_install_packages(other_platform, '2.0.93'))

    def test_build_mediainfo_library_uses_cmake_without_autotools(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2] / 'temp') as tmp:
            root = Path(tmp)
            source = root / 'MediaInfoLib-26.10'
            zenroot = root / 'ZenLib-0.4.41'
            prefix = root / 'media-native'
            calls = []

            def fake_run(cmd, check=False, **kwargs):
                calls.append((cmd, check))

            with patch.object(m.subprocess, 'run', side_effect=fake_run):
                m.build_mediainfo_library(source, zenroot, root, prefix)

        self.assertEqual(len(calls), 6)
        self.assertTrue(all(check for _, check in calls))
        commands = [cmd for cmd, _ in calls]
        self.assertTrue(all(cmd[0] == 'cmake' for cmd in commands))
        self.assertFalse(any('autogen.sh' in arg for cmd in commands for arg in cmd))

        zen_cfg, zen_build, zen_install, media_cfg, media_build, media_install = commands
        self.assertEqual(zen_cfg[1:3], ['-S', str(zenroot / 'Project/CMake')])
        self.assertIn('-DCMAKE_POLICY_VERSION_MINIMUM=3.5', zen_cfg)
        self.assertIn('-DCMAKE_INSTALL_LIBDIR=lib', zen_cfg)
        self.assertIn('-DBUILD_SHARED_LIBS=OFF', zen_cfg)
        self.assertIn('-DENABLE_UNICODE=ON', zen_cfg)
        self.assertIn('-DCMAKE_POSITION_INDEPENDENT_CODE=ON', zen_cfg)
        self.assertEqual(zen_build[:2], ['cmake', '--build'])
        self.assertEqual(zen_install, ['cmake', '--install', str(root / 'zenlib-build')])

        self.assertEqual(media_cfg[1:3], ['-S', str(source / 'Project/CMake')])
        self.assertIn('-DCMAKE_POLICY_VERSION_MINIMUM=3.5', media_cfg)
        self.assertIn('-DCMAKE_PREFIX_PATH=' + str(prefix), media_cfg)
        self.assertIn('-DBUILD_SHARED_LIBS=ON', media_cfg)
        self.assertIn('-DBUILD_ZENLIB=OFF', media_cfg)
        self.assertIn('-DBUILD_ZLIB=OFF', media_cfg)
        self.assertIn('-DCMAKE_DISABLE_FIND_PACKAGE_CURL=ON', media_cfg)
        self.assertIn('-DCMAKE_DISABLE_FIND_PACKAGE_TinyXML=ON', media_cfg)
        self.assertEqual(media_build[:2], ['cmake', '--build'])
        self.assertEqual(media_install, ['cmake', '--install', str(root / 'mediainfo-build')])


if __name__ == '__main__':
    unittest.main()
