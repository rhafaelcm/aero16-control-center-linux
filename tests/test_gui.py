"""Qt interactions with a fake backend: these tests never write to the EC."""
import importlib.util
from pathlib import Path
import time
import unittest

from PyQt6.QtCore import Qt
from PyQt6.QtTest import QTest
from PyQt6.QtWidgets import QApplication

spec = importlib.util.spec_from_file_location('a15kb_gui', Path(__file__).parents[1] / 'gui/a15kb_gui.py')
gui = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gui)


class FakeBackend:
    def __init__(self):
        self.actions = []
        self.mode = 2
        self.speeds = (0.7, 0.7)
        self.fail = False

    def apply(self, action):
        self.actions.append(action)
        if action[0] == 'manual':
            self.mode = 3
            self.speeds = tuple(v / 100 for v in action[1])
        else:
            self.mode = action[1]

    def read(self):
        if self.fail:
            raise RuntimeError('D-Bus unavailable')
        return dict(cpu=47, gpu=44, rpm=(2200, 2100), mode=self.mode, speeds=self.speeds)


class InterfaceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        self.backend = FakeBackend()
        self.window = gui.Window(self.backend)
        self.window.show()
        self.wait_for_job()

    def wait_for_job(self):
        deadline = time.monotonic() + 3
        while self.window.job is not None and time.monotonic() < deadline:
            QTest.qWait(10)
        self.assertIsNone(self.window.job, 'background operation did not finish')

    def tearDown(self):
        self.wait_for_job()
        self.window.close()
        self.app.processEvents()

    def test_independent_edits_require_apply_and_automatic_restores_profile(self):
        self.assertEqual(self.backend.actions, [])
        self.assertEqual(self.window.fans[0].rpm.text(), '2.200 RPM')
        self.window.fans[0].slider.setValue(83)
        self.window.fans[1].value.setValue(47)
        self.assertEqual(self.window.fans[0].value.value(), 83)
        self.assertEqual(self.window.fans[1].slider.value(), 47)
        self.assertEqual(self.backend.actions, [])
        QTest.mouseClick(self.window.apply_button, Qt.MouseButton.LeftButton)
        self.wait_for_job()
        self.assertEqual(self.backend.actions[-1], ('manual', (83, 47)))
        self.assertIn('Manual', self.window.profile.text())
        QTest.mouseClick(self.window.gaming_button, Qt.MouseButton.LeftButton)
        self.wait_for_job()
        self.assertEqual(self.backend.actions[-1], ('automatic', 2))
        self.assertIn('Gaming', self.window.profile.text())

    def test_unavailable_service_disables_controls_and_clears_old_readings(self):
        self.backend.fail = True
        self.window.refresh()
        self.wait_for_job()
        self.assertFalse(self.window.apply_button.isEnabled())
        self.assertTrue(self.window.start_button.isVisible())
        self.assertEqual(self.window.fans[0].rpm.text(), '— RPM')
        self.backend.fail = False
        self.window.refresh()
        self.wait_for_job()
        self.assertTrue(self.window.apply_button.isEnabled())
        self.assertFalse(self.window.start_button.isVisible())


if __name__ == '__main__':
    unittest.main()
