#!/usr/bin/env python3
"""Data and actions for the bar panels. Prints one JSON line per query.

  bar_panels.py audio              state of outputs, inputs, volume, boost
  bar_panels.py audio-output N     route audio to output N (index from `audio`)
  bar_panels.py audio-input N      use input N
  bar_panels.py wifi [--rescan]    radio state and nearby networks
  bar_panels.py wifi-connect SSID [--hidden]   password (optional) on stdin
  bar_panels.py bluetooth          controller power, paired and discovered devices
  bar_panels.py bt-pair ADDR       pair + trust + connect
Arguments never pass through a shell.
"""
import json
import subprocess as sp
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import audio_routes  # noqa: E402

BOOST = Path.home() / '.local/state/rice/audio-boost'


def run(*args, check=False, timeout=20):
    p = sp.run([str(a) for a in args], capture_output=True, text=True, timeout=timeout)
    if check and p.returncode:
        raise RuntimeError(p.stderr.strip() or p.stdout.strip() or f'{args[0]} failed')
    return p.stdout.strip()


def volume(target):
    out = run('wpctl', 'get-volume', target)
    if not out:
        return None, False
    return round(float(out.split()[1]) * 100), 'MUTED' in out


def pactl_json(kind):
    return json.loads(run('pactl', '-f', 'json', 'list', kind, check=True) or '[]')


def outputs():
    return audio_routes.choices(pactl_json('sinks'), pactl_json('cards'), run('pactl', 'get-default-sink'))


def inputs():
    return audio_routes.input_choices(pactl_json('sources'), run('pactl', 'get-default-source'))


def audio():
    vol, muted = volume('@DEFAULT_AUDIO_SINK@')
    mic, mic_muted = volume('@DEFAULT_AUDIO_SOURCE@')
    return dict(volume=vol or 0, muted=muted, available=vol is not None, boost=BOOST.exists(),
                mic=mic or 0, mic_muted=mic_muted, mic_available=mic is not None,
                outputs=[dict(title=r['title'], detail=r['detail'], selected=r['selected'],
                              kind='bluetooth' if 'Bluetooth' in r['detail'] else
                                   'headphones' if 'headphones' in r['icon'] else
                                   'display' if 'display' in r['icon'] else 'speaker')
                         for r in outputs()],
                inputs=[dict(title=r['title'], detail=r['detail'], selected=r['selected'])
                        for r in inputs()])


def nm_split(line):
    parts, cur, i = [], '', 0
    while i < len(line):  # split on unescaped ':'
        if line[i] == '\\' and i + 1 < len(line):
            cur += line[i + 1]; i += 2; continue
        if line[i] == ':':
            parts.append(cur); cur = ''
        else:
            cur += line[i]
        i += 1
    return parts + [cur]


def saved_wifi():
    """ssid -> connection uuid for every saved Wi-Fi profile."""
    result = {}
    for line in run('nmcli', '-t', '-f', 'UUID,TYPE', 'connection', 'show').splitlines():
        uuid, _, kind = line.partition(':')
        if kind == '802-11-wireless':
            ssid = run('nmcli', '-g', '802-11-wireless.ssid', 'connection', 'show', 'uuid', uuid)
            if ssid:
                result.setdefault(ssid, uuid)
    return result


def wifi_device():
    for line in run('nmcli', '-t', '-f', 'DEVICE,TYPE', 'device').splitlines():
        dev, _, kind = line.partition(':')
        if kind == 'wifi':
            return dev
    return ''


def wifi(rescan=False):
    enabled = run('nmcli', 'radio', 'wifi') == 'enabled'
    wired = None
    for line in run('nmcli', '-t', '-f', 'TYPE,STATE,CONNECTION', 'device').splitlines():
        kind, state, name = (nm_split(line) + ['', ''])[:3]
        if kind == 'ethernet' and state == 'connected':
            wired = name
    networks, active = [], None
    if enabled:
        out = run('nmcli', '-t', '-f', 'IN-USE,SSID,SIGNAL,SECURITY,FREQ,RATE', 'device', 'wifi', 'list',
                  '--rescan', 'yes' if rescan else 'no', timeout=30)
        known = saved_wifi()
        seen = {}
        for line in out.splitlines():
            f = nm_split(line)
            if len(f) < 6 or not f[1]:
                continue
            ssid, signal = f[1], int(f[2] or 0)
            freq = int((f[4].split() or ['0'])[0] or 0)
            entry = dict(ssid=ssid, signal=signal, secure=f[3] not in ('', '--'), security=f[3],
                         active=f[0] == '*', known=ssid in known, uuid=known.get(ssid, ''),
                         band='5 GHz' if 4900 < freq < 5900 else '6 GHz' if freq >= 5900 else '2.4 GHz',
                         freq=freq, rate=f[5])
            old = seen.get(ssid)  # dedupe: active wins, otherwise strongest
            if not old or entry['active'] or (not old['active'] and signal > old['signal']):
                seen[ssid] = entry
        networks = sorted(seen.values(), key=lambda n: (not n['active'], not n['known'], -n['signal']))[:12]
        active = next((n for n in networks if n['active']), None)
        if active:
            dev = wifi_device()
            info = dict(nm_split(l)[:2] for l in run('nmcli', '-t', '-f', 'IP4.ADDRESS,IP4.GATEWAY', 'device', 'show', dev).splitlines() if ':' in l)
            active['ip'] = next((v for k, v in info.items() if k.startswith('IP4.ADDRESS')), '').split('/')[0]
            active['gateway'] = info.get('IP4.GATEWAY', '')
    return dict(enabled=enabled, wired=wired, networks=networks)


def wifi_connect(ssid, hidden=False):
    """Connect; a password (if any) arrives on stdin. Removes the profile again if a new join fails."""
    known = saved_wifi()
    password = sys.stdin.readline().rstrip('\n') if not sys.stdin.isatty() else ''
    if ssid in known and not password:
        p = sp.run(['nmcli', '-w', '30', 'connection', 'up', 'uuid', known[ssid]], capture_output=True, text=True)
    else:
        args = ['nmcli', '-w', '30']
        if password:
            args.append('--ask')
        args += ['device', 'wifi', 'connect', ssid]
        if hidden:
            args += ['hidden', 'yes']
        p = sp.run(args, input=(password + '\n') if password else '', capture_output=True, text=True, timeout=60)
    if p.returncode:
        if ssid not in known:
            for uuid in [u for s2, u in saved_wifi().items() if s2 == ssid]:
                run('nmcli', 'connection', 'delete', 'uuid', uuid)
        msg = (p.stderr or p.stdout).lower()
        reason = ('wrong-password' if 'secret' in msg or 'password' in msg or 'auth' in msg
                  else 'not-found' if 'no network with ssid' in msg else 'failed')
        print(json.dumps(dict(ok=False, reason=reason)))
        sys.exit(1)
    print(json.dumps(dict(ok=True)))


BT_KIND = {'audio-headset': 'headphones', 'audio-headphones': 'headphones', 'audio-card': 'speaker',
           'input-mouse': 'mouse', 'input-keyboard': 'keyboard', 'input-gaming': 'gamepad',
           'phone': 'phone', 'computer': 'computer', 'input-tablet': 'tablet'}


def bt_info(address):
    info = run('bluetoothctl', 'info', address)
    field = lambda key: next((l.split(':', 1)[1].strip() for l in info.splitlines() if l.strip().startswith(key + ':')), '')
    battery = field('Battery Percentage')
    battery = int(battery[battery.find('(') + 1:battery.find(')')]) if '(' in battery else None
    return dict(address=address, name=field('Alias') or field('Name') or address,
                connected=field('Connected') == 'yes', paired=field('Paired') == 'yes',
                kind=BT_KIND.get(field('Icon'), 'other'), battery=battery, named=bool(field('Name')))


def bluetooth():
    """One D-Bus call for adapter + every device (~10ms), instead of bluetoothctl per device."""
    try:
        out = sp.run(['busctl', '--json=short', 'call', 'org.bluez', '/', 'org.freedesktop.DBus.ObjectManager',
                      'GetManagedObjects'], capture_output=True, text=True, timeout=3).stdout
        objects = json.loads(out)['data'][0]
    except Exception:
        return dict(available=False, powered=False, discovering=False, devices=[])
    val = lambda props, key, default=None: props.get(key, {}).get('data', default)
    adapter = next((i['org.bluez.Adapter1'] for i in objects.values() if 'org.bluez.Adapter1' in i), None)
    if adapter is None:
        return dict(available=False, powered=False, discovering=False, devices=[])
    devices = []
    for ifaces in objects.values():
        dev = ifaces.get('org.bluez.Device1')
        if not dev:
            continue
        name = val(dev, 'Name', '')
        battery = val(ifaces.get('org.bluez.Battery1', {}), 'Percentage')
        d = dict(address=val(dev, 'Address', ''), name=val(dev, 'Alias') or name or val(dev, 'Address', ''),
                 connected=bool(val(dev, 'Connected', False)), paired=bool(val(dev, 'Paired', False)),
                 kind=BT_KIND.get(val(dev, 'Icon', ''), 'other'), battery=battery, named=bool(name))
        if d['paired'] or d['named']:   # hide anonymous beacons
            devices.append(d)
    devices.sort(key=lambda d: (not d['connected'], not d['paired'], d['name'].lower()))
    return dict(available=True, powered=bool(val(adapter, 'Powered', False)),
                discovering=bool(val(adapter, 'Discovering', False)), devices=devices)


def bt_pair_with_agent(address, limit=60):
    """Pair inside one bluetoothctl session. Matching codes are confirmed; a code the
    device wants typed (keyboards) is shown as a notification."""
    import os, re, select, time
    p = sp.Popen(['bluetoothctl'], stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.STDOUT)
    send = lambda c: (p.stdin.write(c.encode() + b'\n'), p.stdin.flush())
    shown = None
    try:
        send('agent KeyboardDisplay'); send('default-agent'); send(f'pair {address}')
        text, end = '', time.time() + limit
        while time.time() < end:
            if not select.select([p.stdout], [], [], 1)[0]:
                continue
            data = os.read(p.stdout.fileno(), 4096)
            if not data:
                break
            text += re.sub(r'\x1b\[[0-9;?]*[A-Za-z]|[\x01\x02\r]', '', data.decode(errors='replace'))
            if '(yes/no)' in text:
                send('yes')
                text = text.split('(yes/no)')[-1]
            code = re.search(r'\[agent\] (?:Passkey|PIN code): (\d+)\b', text)
            if code and code[1] != shown:
                shown = code[1]
                sp.Popen(['notify-send', '-t', '30000', 'Bluetooth',
                          f'Type {shown} on the device, then press Enter'])
            if 'Pairing successful' in text or 'Failed to pair' in text or 'not available' in text:
                break
    finally:
        try:
            send('quit')
        except OSError:
            pass
        try:
            p.wait(3)
        except sp.TimeoutExpired:
            p.kill()
            p.wait()


def bt_pair(address):
    """Pair, trust and connect in one step."""
    if not bt_info(address)['paired']:
        bt_pair_with_agent(address)
        if not bt_info(address)['paired']:
            raise RuntimeError('Pairing failed')
    run('bluetoothctl', 'trust', address)
    out = run('bluetoothctl', '--timeout', '15', 'connect', address, timeout=25)
    if not bt_info(address)['connected']:
        raise RuntimeError('Paired, but could not connect')


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else ''
    if cmd == 'audio':
        print(json.dumps(audio()))
    elif cmd == 'audio-output':
        audio_routes.select(outputs()[int(sys.argv[2])], run, BOOST.exists())
    elif cmd == 'audio-input':
        audio_routes.select_input(inputs()[int(sys.argv[2])], run)
    elif cmd == 'wifi':
        print(json.dumps(wifi('--rescan' in sys.argv)))
    elif cmd == 'wifi-connect':
        wifi_connect(sys.argv[2], '--hidden' in sys.argv)
    elif cmd == 'bluetooth':
        print(json.dumps(bluetooth()))
    elif cmd == 'bt-pair':
        bt_pair(sys.argv[2])
    else:
        print(__doc__, file=sys.stderr)
        sys.exit(2)


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, RuntimeError, IndexError, sp.SubprocessError) as exc:
        print(json.dumps(dict(error=str(exc))))
        sys.exit(1)
