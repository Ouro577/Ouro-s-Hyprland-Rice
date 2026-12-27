# Wi-Fi and hotspot

## Join a network

1. Click the Wi-Fi icon in the bar.
2. Pick a network. **Find networks…** searches again.
3. Type the password and click **Join**.

For a network that does not show its name, use **Join hidden network…**. Saved networks reconnect by themselves. Open a network's details to see its signal and address, or to forget it.

Network login pages (school, hotel, train) open in your browser by themselves. To stop that:

```sh
systemctl --user disable --now rice-captive-portal
```

## Switch to your phone's hotspot by itself

1. Join the hotspot once, as above.
2. Put its exact name in `~/.config/rice/WiFi-Options.json`:

   ```json
   {
     "hotspot_ssid": "My Phone"
   }
   ```

When the hotspot appears, the laptop moves to it, unless a cable is plugged in. If you then pick another network, it leaves your choice alone. No restart needed. Empty the name to turn this off.

## From a terminal

```sh
nmcli device wifi list
nmcli --ask device wifi connect "Network name"
```
