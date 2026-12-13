#!/usr/bin/python3
"""Qt 6 desktop controls for the installed Aero 16 a15kb service."""
import json
import math
from pathlib import Path
import subprocess
import sys

from PyQt6.QtCore import QProcess, QThread, QTimer, Qt, pyqtSignal
from PyQt6.QtGui import QIcon
from PyQt6.QtWidgets import (QApplication, QGroupBox, QHBoxLayout,
                             QLabel, QMainWindow, QMessageBox, QPushButton,
                             QSlider, QSpinBox, QVBoxLayout, QWidget)

BUS = 'com.offbyond.a15kb'
OBJECT = '/com/offbyond/a15kb/Controller1'
INTERFACE = BUS + '.Controller1'
MODES = {0: 'Silencioso', 1: 'Automático · Normal', 2: 'Automático · Gaming', 3: 'Manual'}


class Backend:
    @staticmethod
    def call(*args):
        result = subprocess.run(['busctl', '--system', '--json=short', *args],
                                text=True, capture_output=True, timeout=3, check=False)
        if result.returncode:
            raise RuntimeError(result.stderr.strip() or 'Falha de comunicação com o serviço.')
        return json.loads(result.stdout)['data'] if result.stdout.strip() else None

    def prop(self, name):
        return self.call('get-property', BUS, OBJECT, INTERFACE, name)

    def set_prop(self, name, signature, *values):
        self.call('set-property', BUS, OBJECT, INTERFACE, name, signature,
                  *(str(value) for value in values))

    def apply(self, action):
        kind, values = action
        if kind == 'manual':
            if len(values) != 2 or not all(math.isfinite(v) and 30 <= v <= 100 for v in values):
                raise ValueError('Cada comando deve estar entre 30 e 100%.')
            self.set_prop('FixedFanSpeeds', '(dd)', *(value / 100 for value in values))
            self.set_prop('FanMode', 'y', 3)
        elif kind == 'automatic' and values in (1, 2):
            self.set_prop('FanMode', 'y', values)
        else:
            raise ValueError('Comando inválido.')

    def read(self):
        cpu, gpu, rpm = self.call('call', BUS, OBJECT, INTERFACE, 'GetThermalInfo')
        return dict(cpu=cpu, gpu=gpu, rpm=rpm, mode=self.prop('FanMode'),
                    speeds=self.prop('FixedFanSpeeds'))


class BusJob(QThread):
    result = pyqtSignal(object)
    failed = pyqtSignal(str)

    def __init__(self, backend, action=None, parent=None):
        super().__init__(parent)
        self.backend = backend
        self.action = action

    def run(self):
        try:
            if self.action is not None:
                self.backend.apply(self.action)
            self.result.emit(self.backend.read())
        except Exception as error:
            self.failed.emit(str(error))


class FanCard(QGroupBox):
    def __init__(self, number):
        super().__init__(f'Fan {number}')
        layout = QVBoxLayout(self)
        layout.setSpacing(12)
        self.rpm = QLabel('— RPM')
        font = self.rpm.font()
        font.setPointSize(25)
        font.setBold(True)
        self.rpm.setFont(font)
        layout.addWidget(self.rpm)
        self.active = QLabel('Aguardando leitura…')
        layout.addWidget(self.active)
        layout.addSpacing(8)
        layout.addWidget(QLabel('Comando manual'))
        row = QHBoxLayout()
        self.slider = QSlider(Qt.Orientation.Horizontal)
        self.slider.setRange(30, 100)
        self.slider.setValue(70)
        self.value = QSpinBox()
        self.value.setRange(30, 100)
        self.value.setSuffix('%')
        self.value.setValue(70)
        self.slider.valueChanged.connect(self.value.setValue)
        self.value.valueChanged.connect(self.slider.setValue)
        row.addWidget(self.slider, 1)
        row.addWidget(self.value)
        layout.addLayout(row)


class Window(QMainWindow):
    def __init__(self, backend=None):
        super().__init__()
        self.backend = backend or Backend()
        self.job = None
        self.close_pending = False
        self.connected = False
        self.current_mode = None
        self.setWindowTitle('Aero 16 — Controle das fans')
        self.setWindowIcon(QIcon.fromTheme('utilities-system-monitor'))
        self.resize(720, 540)
        self.setMinimumWidth(600)
        content = QWidget()
        self.setCentralWidget(content)
        layout = QVBoxLayout(content)
        layout.setContentsMargins(24, 24, 24, 24)
        layout.setSpacing(16)
        title = QLabel('Controle das fans')
        title_font = title.font()
        title_font.setPointSize(20)
        title_font.setBold(True)
        title.setFont(title_font)
        layout.addWidget(title)
        layout.addWidget(QLabel('GIGABYTE AERO 16 KE5 · BIOS FB12 · Suporte experimental'))
        self.profile = QLabel('Conectando ao serviço…')
        layout.addWidget(self.profile)
        row = QHBoxLayout()
        self.cpu = QLabel('CPU: — °C')
        self.gpu = QLabel('GPU: — °C')
        row.addWidget(self.cpu)
        row.addWidget(self.gpu)
        row.addStretch()
        layout.addLayout(row)
        cards = QHBoxLayout()
        self.fans = [FanCard(1), FanCard(2)]
        for card in self.fans:
            cards.addWidget(card, 1)
        layout.addLayout(cards)
        self.apply_button = QPushButton('Aplicar comandos manuais')
        self.apply_button.clicked.connect(self.apply_manual)
        layout.addWidget(self.apply_button)
        automatic = QHBoxLayout()
        self.normal_button = QPushButton('Automático · Normal')
        self.gaming_button = QPushButton('Automático · Gaming')
        self.normal_button.clicked.connect(lambda: self.refresh(('automatic', 1)))
        self.gaming_button.clicked.connect(lambda: self.refresh(('automatic', 2)))
        automatic.addWidget(self.normal_button)
        automatic.addWidget(self.gaming_button)
        layout.addLayout(automatic)
        note = QLabel('Os ajustes são independentes e só mudam ao clicar em Aplicar. '
                      'Os percentuais são comandos do controlador, não porcentagens dos RPMs máximos.')
        note.setWordWrap(True)
        layout.addWidget(note)
        self.message = QLabel('')
        self.message.setWordWrap(True)
        self.message.setTextFormat(Qt.TextFormat.PlainText)
        self.message.setAccessibleName('Estado da comunicação')
        layout.addWidget(self.message)
        self.start_button = QPushButton('Iniciar serviço')
        self.start_button.clicked.connect(self.start_service)
        self.start_button.setVisible(False)
        layout.addWidget(self.start_button)
        footer = QLabel('Fechar a janela mantém o perfil aplicado. Para devolver o controle ao firmware, '
                        'selecione um perfil Automático.')
        footer.setWordWrap(True)
        layout.addWidget(footer)
        self.authorization = QProcess(self)
        self.authorization.finished.connect(self.authorization_finished)
        self.authorization.errorOccurred.connect(self.authorization_error)
        self.timer = QTimer(self)
        self.timer.setInterval(2000)
        self.timer.timeout.connect(self.refresh)
        self.timer.start()
        self.set_controls(False)
        self.refresh()

    def set_controls(self, enabled):
        for widget in (self.apply_button, self.normal_button, self.gaming_button):
            widget.setEnabled(enabled)

    def apply_manual(self):
        self.refresh(('manual', tuple(card.value.value() for card in self.fans)))

    def refresh(self, action=None):
        if self.job is not None or self.close_pending:
            return
        self.set_controls(False)
        if action is not None:
            self.message.setText('Aplicando perfil…')
        self.job = BusJob(self.backend, action, self)
        self.job.result.connect(self.show_snapshot)
        self.job.failed.connect(self.show_error)
        self.job.finished.connect(self.job_finished)
        self.job.start()

    def show_snapshot(self, data):
        self.connected = True
        self.current_mode = data['mode']
        self.profile.setText('Perfil ativo: ' + MODES.get(data['mode'], 'Desconhecido'))
        self.cpu.setText(f'CPU: {data["cpu"]} °C')
        self.gpu.setText(f'GPU: {data["gpu"]} °C' if data['gpu'] else 'GPU: suspensa')
        for index, card in enumerate(self.fans):
            card.rpm.setText(f'{data["rpm"][index]:,} RPM'.replace(',', '.'))
            card.active.setText(f'Comando ativo: {data["speeds"][index] * 100:.1f}%'
                                if data['mode'] == 3 else 'Velocidade ajustada pelo firmware')
        self.message.setText('Leitura atualizada. Nenhuma alteração pendente é aplicada automaticamente.')
        self.message.setToolTip('')
        self.start_button.setVisible(False)

    def show_error(self, error):
        self.connected = False
        self.profile.setText('Serviço indisponível ou sem permissão')
        self.message.setText('Não foi possível comunicar com o controlador. '
                             'Se o serviço estiver parado, use Iniciar serviço.')
        self.message.setToolTip(error)
        for card in self.fans:
            card.rpm.setText('— RPM')
            card.active.setText('Sem leitura atual')
        self.cpu.setText('CPU: — °C')
        self.gpu.setText('GPU: — °C')
        self.start_button.setVisible(True)

    def job_finished(self):
        completed = self.job
        self.job = None
        completed.deleteLater()
        self.set_controls(self.connected)
        if self.close_pending:
            self.close()

    def start_service(self):
        if self.authorization.state() != QProcess.ProcessState.NotRunning:
            return
        self.start_button.setEnabled(False)
        self.message.setText('Autorize o início do serviço na janela de autenticação do Linux.')
        self.authorization.start('pkexec', ['/usr/bin/systemctl', 'start', 'a15kb.service'])

    def authorization_finished(self, code, _status):
        self.start_button.setEnabled(True)
        if code:
            self.message.setText('O início do serviço foi cancelado ou falhou. Você pode tentar novamente.')
        else:
            self.refresh()

    def authorization_error(self, _error):
        self.start_button.setEnabled(True)
        self.message.setText('Não foi possível abrir a autenticação do sistema.')

    def closeEvent(self, event):
        self.timer.stop()
        if self.job is not None and self.job.isRunning():
            self.close_pending = True
            self.message.setText('Aguardando a operação em andamento para fechar…')
            event.ignore()
            return
        if self.authorization.state() != QProcess.ProcessState.NotRunning:
            self.authorization.kill()
            self.authorization.waitForFinished(1000)
        event.accept()


def main():
    app = QApplication(sys.argv)
    app.setApplicationName('Aero 16 Fans')
    app.setDesktopFileName('a15kb-fans')
    expected = dict(sys_vendor='GIGABYTE', product_name='AERO 16 KE5',
                    product_version='P86VE', bios_version='FB12')
    try:
        matches = all((Path('/sys/class/dmi/id') / field).read_text().strip() == value
                      for field, value in expected.items())
    except OSError:
        matches = False
    if not matches:
        QMessageBox.critical(None, 'Modelo não validado',
                             'Esta versão foi validada apenas para AERO 16 KE5 / P86VE / BIOS FB12.')
        return 1
    window = Window()
    window.show()
    return app.exec()


if __name__ == '__main__':
    sys.exit(main())
