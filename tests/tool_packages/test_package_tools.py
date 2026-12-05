import importlib.util, unittest
from pathlib import Path
from unittest.mock import patch

def setUpModule():
    (Path(__file__).parents[2]/"temp").mkdir(exist_ok=True)
spec = importlib.util.spec_from_file_location('package_tools', Path(__file__).parents[2]/'scripts/package_tools.py')
m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
class Paths(unittest.TestCase):
    def test_rejects_traversal_and_absolute(self):
        for name in ['../bad', '/tmp/bad', 'C:/bad', 'x/../../bad', '..\\bad']:
            with self.assertRaises(ValueError): m.safe_name(name)
    def test_accepts_relative(self):
        self.assertEqual(m.safe_name('bin/tool.exe'),'bin/tool.exe')
import tempfile, zipfile

class ArchiveSafety(unittest.TestCase):
    def test_rejects_archive_traversal_before_writing(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2]/'temp') as tmp:
            root=Path(tmp); archive=root/'bad.zip'
            with zipfile.ZipFile(archive,'w') as z: z.writestr('../outside','bad')
            with self.assertRaises(ValueError): m.unpack(archive,root/'output')
            self.assertFalse((root/'outside').exists())
    def test_rejects_zip_symlink(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2]/'temp') as tmp:
            root=Path(tmp); archive=root/'link.zip'
            with zipfile.ZipFile(archive,'w') as z:
                info=zipfile.ZipInfo('link');info.external_attr=0o120777 << 16;z.writestr(info,'/etc/passwd')
            with self.assertRaises(ValueError): m.unpack(archive,root/'output')
    def test_flatten_preserves_licenses(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2]/'temp') as tmp:
            root=Path(tmp)/'tool';(root/'upstream/bin').mkdir(parents=True)
            (root/'upstream/bin/tool.exe').write_bytes(b'tool')
            (root/'upstream/LICENSE').write_text('license')
            m.flatten(root,'tool.exe')
            self.assertTrue((root/'tool.exe').is_file())
            self.assertTrue(any(p.name=='LICENSE' for p in (root/'upstream-docs').rglob('*')))
    def test_trim_mediainfo_windows_keeps_only_dll_and_docs(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2]/'temp') as tmp:
            root=Path(tmp)/'mediainfo';(root/'Developers/Contrib').mkdir(parents=True)
            (root/'MediaInfo.dll').write_bytes(b'dll')
            (root/'ReadMe.txt').write_text('readme', encoding='utf-8')
            (root/'Developers/License.html').write_text('license', encoding='utf-8')
            (root/'MediaInfo_InfoTip.dll').write_bytes(b'infotip')
            (root/'Developers/Contrib/sample.cpp').write_text('cpp', encoding='utf-8')
            m.trim_mediainfo_windows(root)
            self.assertTrue((root/'MediaInfo.dll').is_file())
            self.assertTrue((root/'ReadMe.txt').is_file())
            self.assertTrue((root/'License.html').is_file())
            self.assertFalse((root/'Developers').exists())
            self.assertFalse((root/'MediaInfo_InfoTip.dll').exists())

    def test_trim_tool_package_removes_unused_binaries_and_gui_assets(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).parents[2]/'temp') as tmp:
            root = Path(tmp)
            im = root / 'imagemagick'; im.mkdir()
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

            install_dir = root / 'installed'; install_dir.mkdir()
            m.update_installed_registry(install_dir, {'ffmpeg': {'id': 'ffmpeg', 'version': '8.1'}})
            m.update_installed_registry(install_dir, {'qaac': {'id': 'qaac', 'version': '3.07'}})
            import json
            saved = json.loads((install_dir / 'packages.json').read_text(encoding='utf-8'))
            self.assertEqual(sorted(saved['packages'].keys()), ['ffmpeg', 'qaac'])

class Discovery(unittest.TestCase):
    def test_failure_is_reported_and_next_tool_is_resolved(self):
        failures=[];report=[]
        def resolve(identifier,platform):
            if identifier=='deno': raise OSError('upstream unavailable')
            return (identifier,'1','https://example.test','MIT','tool')
        with patch.object(m,'resolve_spec',side_effect=resolve):
            result=list(m.specs('linux-x64','deno,yt-dlp',failures,report))
        self.assertEqual(failures,['deno'])
        self.assertEqual(result[0][0],'yt-dlp')
        self.assertIn('upstream unavailable',report[0])
    def test_only_does_not_contact_unselected_sources(self):
        with patch.object(m,'resolve_spec',return_value=('deno','1','url','MIT','deno')) as resolve:
            list(m.specs('linux-x64','deno',[],[]))
            resolve.assert_called_once_with('deno','linux-x64')

if __name__=='__main__': unittest.main()
