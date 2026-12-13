#!/usr/bin/env python3
"""Bounded CPU load test through the installed aero16-control-centerd service; no root needed."""
import argparse
import json
import math
import multiprocessing
import os
from pathlib import Path
import signal
import subprocess
import time

BUS = 'io.github.rhafaelcm.Aero16ControlCenterLinux'
OBJECT = '/io/github/rhafaelcm/Aero16ControlCenterLinux/Controller1'
INTERFACE = BUS + '.Controller1'


def bus(*args):
    result = subprocess.run(['busctl', '--system', '--json=short', *args],
                            text=True, capture_output=True, timeout=3, check=False)
    if result.returncode:
        raise RuntimeError(result.stderr.strip())
    return json.loads(result.stdout)['data'] if result.stdout.strip() else None


def set_property(name, signature, *values):
    bus('set-property', BUS, OBJECT, INTERFACE, name, signature,
        *(str(value) for value in values))


def cpu_sensor_paths():
    paths = []
    for directory in Path('/sys/class/hwmon').glob('hwmon*'):
        if (directory / 'name').read_text().strip() == 'coretemp':
            paths.extend(directory.glob('temp*_input'))
    if not paths:
        raise RuntimeError('Native CPU temperature sensor is unavailable')
    return paths


def sample(stage, paths):
    cpu, gpu, rpm = bus('call', BUS, OBJECT, INTERFACE, 'GetThermalInfo')
    native = max(int(path.read_text()) / 1000 for path in paths)
    mode = bus('get-property', BUS, OBJECT, INTERFACE, 'FanMode')
    record = dict(time=time.time(), stage=stage, ec_cpu=cpu, ec_gpu=gpu,
                  native_cpu=native, rpm1=rpm[0], rpm2=rpm[1], mode=mode)
    print(json.dumps(record), flush=True)
    if not (1 <= cpu < 85 and 0 <= gpu < 85 and 1 <= native < 85):
        raise RuntimeError('Temperature limit reached or invalid sensor reading')
    if not all(500 < value < 10000 for value in rpm):
        raise RuntimeError('Unexpected fan RPM')
    return record


def worker(stop, seconds):
    os.nice(10)
    deadline = time.monotonic() + seconds
    value = 1.1
    while time.monotonic() < deadline and not stop.is_set():
        # Bounded 60% duty per worker, at lower scheduling priority.
        cycle = time.monotonic()
        while time.monotonic() - cycle < 0.06:
            value = math.sqrt(value + 3.14159)
        stop.wait(max(0, 0.1 - (time.monotonic() - cycle)))


def stop_workers(workers, stop):
    stop.set()
    for process in workers:
        process.join(timeout=2)
        if process.is_alive():
            process.terminate()
            process.join(timeout=2)
        if process.is_alive():
            process.kill()
            process.join(timeout=2)
    workers.clear()


def interrupted(signum, _frame):
    raise InterruptedError(f'Interrupted by signal {signum}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--seconds', type=int, default=30, help='10–60 seconds per load stage')
    parser.add_argument('--dry-run', action='store_true', help='Read baseline only; no load or fan changes')
    args = parser.parse_args()
    if not 10 <= args.seconds <= 60:
        parser.error('--seconds must be between 10 and 60')
    if not any((path / 'type').read_text().strip() == 'Mains'
               and (path / 'online').read_text().strip() == '1'
               for path in Path('/sys/class/power_supply').iterdir()
               if (path / 'online').exists()):
        raise RuntimeError('Connect mains power before testing')
    paths = cpu_sensor_paths()
    baseline = sample('baseline', paths)
    if baseline['mode'] not in (1, 2):
        raise RuntimeError('Select normal or gaming firmware mode before testing')
    if max(baseline['ec_cpu'], baseline['native_cpu'], baseline['ec_gpu']) >= 65:
        raise RuntimeError('Allow the laptop to cool below 65 C before testing')
    if args.dry_run:
        return
    for signum in (signal.SIGINT, signal.SIGTERM):
        signal.signal(signum, interrupted)
    stop = multiprocessing.Event()
    workers = []
    records = []
    try:
        set_property('FixedFanSpeeds', '(dd)', 0.8, 0.8)
        set_property('FanMode', 'y', 3)
        for _ in range(8):
            records.append(sample('fan-warmup', paths))
            time.sleep(1)
        for count in (2, 4):
            stop.clear()
            workers = [multiprocessing.Process(target=worker, args=(stop, args.seconds))
                       for _ in range(count)]
            for process in workers:
                process.start()
            deadline = time.monotonic() + args.seconds
            while time.monotonic() < deadline:
                record = sample(f'cpu-{count}-workers', paths)
                records.append(record)
                if record['mode'] != 3:
                    raise RuntimeError('Fan mode changed during the test')
                time.sleep(1)
            stop_workers(workers, stop)
        for _ in range(8):
            records.append(sample('cooldown', paths))
            time.sleep(1)
    finally:
        # Stop heat generation before returning the fans to firmware control.
        stop_workers(workers, stop)
        set_property('FanMode', 'y', baseline['mode'])
        print(json.dumps(dict(event='restored_firmware_mode', mode=baseline['mode'])), flush=True)
    final = sample('restored', paths)
    print(json.dumps(dict(event='summary', samples=len(records),
                          max_ec_cpu=max(r['ec_cpu'] for r in records),
                          max_native_cpu=max(r['native_cpu'] for r in records),
                          max_ec_gpu=max(r['ec_gpu'] for r in records),
                          min_rpm1=min(r['rpm1'] for r in records),
                          min_rpm2=min(r['rpm2'] for r in records),
                          final_mode=final['mode'])), flush=True)


if __name__ == '__main__':
    main()
