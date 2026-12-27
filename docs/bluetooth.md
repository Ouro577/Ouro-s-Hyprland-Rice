# Add a Bluetooth device

Before the first time, make sure Bluetooth runs:

```sh
sudo systemctl enable --now bluetooth
```

## Pair from the bar

1. Put the device in pairing mode (see the table).
2. Click the Bluetooth icon in the bar. If it is off, switch it on at the top.
3. Click **Pair New Device…** and wait for the name to show up under **Nearby devices**.
4. Click the name.

It connects, and shows up under **My devices** from now on. Click it there to connect or disconnect. **Forget**, clicked twice, removes it.

| Device | Pairing mode, usually |
| --- | --- |
| Headphones, earbuds | hold the power or case button until the light flashes |
| Mouse | hold the button underneath |
| Keyboard | hold its Bluetooth or channel key |
| Xbox controller | hold the small button by the USB port until the logo flashes fast |
| PlayStation controller | hold Share (Create) and PS together |
| Phone | open its Bluetooth settings and keep that screen open |

### Keyboards

A keyboard may want a code. A notification shows it: type the code **on the new keyboard**, then press Enter there.

### Headphones

Sound normally moves over by itself. If not, click the volume icon and pick them under **Output**. If a call sounds bad, pick another microphone under **Input**: most headsets drop to low quality while their own microphone is on.

## From a terminal

```sh
bluetoothctl
power on
scan on                 # wait for the device and note its address
pair AA:BB:CC:DD:EE:FF
trust AA:BB:CC:DD:EE:FF # lets it reconnect by itself
connect AA:BB:CC:DD:EE:FF
quit
```

## It does not work

- **Not in the list:** it left pairing mode, or it is still connected to your phone. Turn Bluetooth off on the phone and try again.
- **Pairing failed:** forget it on both sides, then pair again.
- **Paired but will not connect:** `sudo systemctl restart bluetooth`, then click it once more.
- **No Bluetooth adapter:** run `rfkill list`. If it says blocked, `rfkill unblock bluetooth`.
