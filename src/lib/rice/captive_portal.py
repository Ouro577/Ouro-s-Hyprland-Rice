#!/usr/bin/env python3
"""Open detected Wi-Fi captive portals in the user's default browser."""
import logging
import socket
import subprocess
import time
from urllib.parse import urljoin, urlsplit

import gi

gi.require_version('NM', '1.0')
from gi.repository import Gio, GLib, NM

LOG = logging.getLogger('rice-captive-portal')


class PortalGate:
    """One opening per login episode; short connectivity flaps do not rearm."""
    def __init__(self):
        self.opened = set()
        self.online_since = {}
        self.retry_after = {}

    def update(self, networks, now):
        active = set(networks)
        self.opened.intersection_update(active)
        for cache in (self.online_since, self.retry_after):
            for key in set(cache) - active:
                del cache[key]
        ready = []
        for key, status in networks.items():
            if status == 'full':
                since = self.online_since.setdefault(key, now)
                if now - since >= 60:
                    self.opened.discard(key)
            else:
                self.online_since.pop(key, None)
            if (status == 'portal' and key not in self.opened
                    and now >= self.retry_after.get(key, 0)):
                ready.append(key)
        return ready


def portal_url(uri, interface):
    """Resolve the first HTTP redirect on the Wi-Fi interface, without proxies."""
    if urlsplit(uri).scheme != 'http':
        uri = 'http://ping.archlinux.org/nm-check.txt'
    try:
        result = subprocess.run(
            ['curl', '--silent', '--noproxy', '*', '--interface', interface,
             '--max-time', '4', '--max-filesize', '65536', '--dump-header', '-',
             '--output', '/dev/null', '--', uri],
            capture_output=True, text=True, timeout=5, check=False)
        if result.returncode == 0:
            for line in result.stdout.splitlines():
                if line.lower().startswith('location:'):
                    target = urljoin(uri, line.partition(':')[2].strip())
                    parsed = urlsplit(target)
                    if parsed.scheme in ('http', 'https') and parsed.hostname:
                        return target
    except (OSError, ValueError, subprocess.SubprocessError):
        pass
    # Some portals serve the login HTML directly instead of redirecting.
    return uri


class PortalWatcher:
    def __init__(self):
        self.client = NM.Client.new(None)
        self.gate = PortalGate()
        self.devices = {}
        self.last_networks = set()
        self.connected_at = time.monotonic()
        self.next_check = 0
        self.check_pending = False
        self.client.connect('device-added', self.device_added)
        self.client.connect('device-removed', self.device_removed)
        for device in self.client.get_devices():
            self.device_added(self.client, device)
        GLib.timeout_add_seconds(2, self.tick)
        GLib.idle_add(self.evaluate)

    def device_added(self, client, device):
        if device.get_device_type() != NM.DeviceType.WIFI:
            return
        handlers = [device.connect('notify::' + prop, self.changed)
                    for prop in ('state', 'active-connection',
                                 'ip4-connectivity', 'ip6-connectivity')]
        self.devices[device.get_path()] = (device, handlers)

    def device_removed(self, client, device):
        entry = self.devices.pop(device.get_path(), None)
        if entry:
            for handler in entry[1]:
                device.disconnect(handler)
        self.changed()

    def changed(self, *args):
        GLib.idle_add(self.evaluate)

    def networks(self):
        result = {}
        for device, _ in self.devices.values():
            connection = device.get_active_connection()
            if device.get_state() != NM.DeviceState.ACTIVATED or not connection:
                continue
            states = {device.get_connectivity(family)
                      for family in (socket.AF_INET, socket.AF_INET6)}
            status = ('full' if NM.ConnectivityState.FULL in states else
                      'portal' if NM.ConnectivityState.PORTAL in states else 'waiting')
            result[(device.get_iface(), connection.get_path())] = status
        return result

    def evaluate(self):
        now = time.monotonic()
        networks = self.networks()
        if set(networks) != self.last_networks:
            self.last_networks = set(networks)
            self.connected_at = now
            self.next_check = 0
        for key in self.gate.update(networks, now):
            uri = self.client.connectivity_check_get_uri() or ''
            target = portal_url(uri, key[0])
            # The Wi-Fi may have disconnected while resolving its redirect.
            if self.networks().get(key) != 'portal':
                continue
            try:
                if Gio.AppInfo.launch_default_for_uri(target, None):
                    self.gate.opened.add(key)
                    LOG.info('Opened Wi-Fi login page in default browser')
                else:
                    self.gate.retry_after[key] = now + 30
            except GLib.Error as error:
                self.gate.retry_after[key] = now + 30
                LOG.warning('Browser launch failed: %s', error.message)
        return GLib.SOURCE_REMOVE

    def checked(self, client, result, *args):
        self.check_pending = False
        try:
            client.check_connectivity_finish(result)
        except GLib.Error:
            LOG.debug('Connectivity check temporarily unavailable')
        self.changed()

    def tick(self):
        self.evaluate()
        now = time.monotonic()
        if self.last_networks and not self.check_pending and now >= self.next_check:
            # Retry quickly while a newly joined Wi-Fi finishes DHCP/DNS setup.
            self.next_check = now + (5 if now - self.connected_at < 60 else 30)
            self.check_pending = True
            self.client.check_connectivity_async(None, self.checked, None)
        return GLib.SOURCE_CONTINUE


def main():
    logging.basicConfig(level=logging.INFO, format='%(message)s')
    watcher = PortalWatcher()
    LOG.info('Watching Wi-Fi for captive portals (default browser)')
    GLib.MainLoop().run()


if __name__ == '__main__':
    main()
