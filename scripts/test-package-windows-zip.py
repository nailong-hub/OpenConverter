"""Windows-only, local smoke and failure tests. No application binaries are run."""
import copy
import importlib.util
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

spec = importlib.util.spec_from_file_location('portable', Path(__file__).with_name('package-windows-zip.py'))
pkg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pkg)


@unittest.skipUnless(os.name == 'nt', 'Windows PE and rename semantics')
class PortableTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name).resolve() / '便携 测试'
        self.folder.mkdir()
        self.release = self.folder / 'release'
        self.release.mkdir()
        self.output = self.folder / 'out'
        self.output.mkdir()
        self.manifest = self.folder / 'build.json'
        self.version = '0.4.1'
        for config in ('package.json', 'src-tauri/tauri.conf.json'):
            file = self.folder / config
            file.parent.mkdir(exist_ok=True)
            file.write_text(json.dumps(dict(version=self.version)), encoding='utf-8')
        # Fixtures are inert byte strings; only the PE version API is stubbed.
        for name in pkg.FILES:
            data = bytearray(128)
            data[:2] = b'MZ'
            struct.pack_into('<I', data, 60, 64)
            data[64:70] = b'PE\0\0\x64\x86'
            data[88:90] = b'\x0b\x02'
            (self.release / name).write_bytes(data + name.encode())
        (self.release / 'private-data.txt').write_text('must not ship')
        self.enterContext(patch.object(pkg, 'ROOT', self.folder))
        self.enterContext(patch.object(pkg, 'RELEASE', self.release))
        self.version_api = self.enterContext(patch.object(pkg, 'file_version', return_value=(0, 4, 1, 0)))
        self.invoke('--write-manifest', self.manifest)

    def invoke(self, *args):
        with patch.object(sys, 'argv', ['package', '--version', self.version, *map(str, args)]):
            return pkg.main()

    def package(self, directory=None):
        return self.invoke('--manifest', self.manifest, '--output-dir', directory or self.output)

    def test_only_allowlist_and_repeatable_bytes(self):
        original = self.package()
        other = self.folder / 'other'
        other.mkdir()
        for name in pkg.FILES:
            os.utime(self.release / name, (1000000000, 1000000000))
        self.assertEqual(original['sha256'], self.package(other)['sha256'])
        with ZipFile(original['path']) as z:
            self.assertEqual(z.namelist(), list(pkg.FILES))
            for name in pkg.FILES:
                self.assertEqual(z.read(name), (self.release / name).read_bytes())

    def test_no_overwrite_even_if_target_appears_during_build(self):
        path = Path(self.package()['path'])
        old = path.read_bytes()
        with self.assertRaises(FileExistsError):
            self.package()
        self.assertEqual(old, path.read_bytes())
        with self.assertRaises(FileExistsError):
            self.invoke('--write-manifest', self.manifest)
        race = self.output / 'race.zip'
        with self.assertRaises(FileExistsError):
            pkg.publish(race, lambda _: race.write_bytes(b'keep'))
        self.assertEqual(race.read_bytes(), b'keep')
        self.assertFalse(list(self.output.glob('*.tmp')))

    def test_missing_or_wrong_architecture(self):
        f = self.release / 'ffprobe.exe'
        data = bytearray(f.read_bytes())
        f.unlink()
        with self.assertRaises(FileNotFoundError):
            self.package()
        data[68:70] = b'\x4c\x01'
        f.write_bytes(data)
        with self.assertRaisesRegex(ValueError, 'AMD64'):
            self.package()
        self.assertEqual(list(self.output.iterdir()), [])

    def test_version_mismatch(self):
        self.version_api.return_value = (0, 4, 0, 0)
        with self.assertRaisesRegex(ValueError, 'Application version'):
            self.package()
        self.version = '0.4.0'
        with self.assertRaisesRegex(ValueError, 'package.json'):
            self.package()
        self.assertEqual(list(self.output.iterdir()), [])

    def test_duplicate_wrong_path_and_changed_content(self):
        expected = json.loads(self.manifest.read_text(encoding='utf-8'))
        mutated = copy.deepcopy(expected)
        mutated['outputs'].append(mutated['outputs'][0])
        self.manifest.write_text(json.dumps(mutated))
        with self.assertRaisesRegex(ValueError, 'exactly one'):
            self.package()
        mutated = copy.deepcopy(expected)
        mutated['outputs'][0]['FullName'] = str(self.folder / pkg.APP)
        self.manifest.write_text(json.dumps(mutated))
        with self.assertRaisesRegex(ValueError, 'mismatch'):
            self.package()
        self.manifest.write_text(json.dumps(expected))
        changed = self.release / pkg.APP
        changed.write_bytes(changed.read_bytes()[:-1] + b'x')
        with self.assertRaisesRegex(ValueError, 'mismatch'):
            self.package()
        self.assertEqual(list(self.output.iterdir()), [])

    def test_input_change_during_archive_rejected(self):
        original = pkg.write_zip
        def mutate(temp, manifest):
            (self.release / 'ffmpeg.exe').write_bytes(b'changed')
            original(temp, manifest)
        with patch.object(pkg, 'write_zip', side_effect=mutate):
            with self.assertRaisesRegex(ValueError, 'Archived content mismatch'):
                self.package()
        self.assertEqual(list(self.output.iterdir()), [])


if __name__ == '__main__':
    unittest.main(verbosity=2)
