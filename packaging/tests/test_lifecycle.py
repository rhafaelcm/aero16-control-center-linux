"""Exercise the actual package lifecycle hooks with isolated system commands."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class Lifecycle(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        (self.root / 'systemd').mkdir()
        (self.root / 'bin').mkdir()
        self.log = self.root / 'commands'
        self.marker = self.root / 'restart'
        self.cache = self.root / 'cache'
        script = '''#!/bin/sh
printf '%s %s\\n' "${0##*/}" "$*" >> "$TEST_LOG"
if [ "${1:-}" = is-active ]; then [ "$TEST_ACTIVE" = 1 ]; else exit 0; fi
'''
        for name in ('systemctl', 'deb-systemd-helper', 'deb-systemd-invoke', 'dbus-send'):
            path = self.root / 'bin' / name
            path.write_text(script)
            path.chmod(0o755)
        self.env = dict(os.environ, PATH=str(self.root / 'bin') + ':' + os.environ['PATH'],
                        TEST_LOG=str(self.log), TEST_ACTIVE='1')

    def tearDown(self):
        self.temp.cleanup()

    def run_hook(self, relative, *args):
        text = (ROOT / 'packaging' / relative).read_text()
        text = text.replace('/run/systemd/system', str(self.root / 'systemd'))
        text = text.replace('/run/aero16-control-center-linux-upgrade-restart', str(self.marker))
        text = text.replace('/var/cache/aero16-control-center-linux', str(self.cache))
        subprocess.run(['sh', '-c', text, 'package-hook', *args], env=self.env, check=True)

    def lines(self):
        return self.log.read_text() if self.log.exists() else ''

    def clear(self):
        self.log.write_text('')

    def test_deb_install_enables_and_starts(self):
        self.run_hook('deb/postinst', 'configure')
        self.assertIn('deb-systemd-helper enable', self.lines())
        self.assertIn('deb-systemd-invoke start', self.lines())

    def test_deb_active_upgrade_restarts_without_reenabling(self):
        self.run_hook('deb/prerm', 'upgrade', '1.0.1')
        self.assertTrue(self.marker.exists())
        self.assertIn('deb-systemd-invoke stop', self.lines())
        self.clear()
        self.run_hook('deb/postrm', 'upgrade', '1.0.1')
        self.assertNotIn('disable', self.lines())
        self.run_hook('deb/postinst', 'configure', '1.0.0')
        self.assertIn('deb-systemd-invoke start', self.lines())
        self.assertNotIn(' enable ', self.lines())
        self.assertFalse(self.marker.exists())

    def test_deb_stopped_service_remains_stopped_on_upgrade(self):
        self.env['TEST_ACTIVE'] = '0'
        self.run_hook('deb/prerm', 'upgrade', '1.0.1')
        self.clear()
        self.run_hook('deb/postinst', 'configure', '1.0.0')
        self.assertNotIn(' start ', self.lines())
        self.assertNotIn(' enable ', self.lines())

    def test_deb_removal_disables_and_purge_cleans_cache(self):
        self.cache.mkdir()
        self.run_hook('deb/prerm', 'remove')
        self.run_hook('deb/postrm', 'remove')
        self.assertIn('stop', self.lines())
        self.assertIn('disable', self.lines())
        self.assertTrue(self.cache.exists())
        self.run_hook('deb/postrm', 'purge')
        self.assertFalse(self.cache.exists())

    def test_rpm_install_and_upgrade_preserve_enable_state(self):
        self.run_hook('rpm/post.sh', '1')
        self.assertIn('enable --now', self.lines())
        self.clear()
        self.run_hook('rpm/post.sh', '2')
        self.assertTrue(self.marker.exists())
        self.run_hook('rpm/preun.sh', '1')
        self.run_hook('rpm/postun.sh', '1')
        self.assertNotIn('disable', self.lines())
        self.assertNotIn('enable --now', self.lines())
        self.run_hook('rpm/posttrans.sh', '1')
        self.assertIn('try-restart', self.lines())
        self.assertFalse(self.marker.exists())

    def test_rpm_final_removal_stops_disables_and_cleans(self):
        self.cache.mkdir()
        self.run_hook('rpm/preun.sh', '0')
        self.run_hook('rpm/postun.sh', '0')
        self.assertIn('disable --now', self.lines())
        self.assertFalse(self.cache.exists())


if __name__ == '__main__':
    unittest.main()
