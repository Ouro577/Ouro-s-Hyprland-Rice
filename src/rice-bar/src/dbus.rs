// NetworkManager + BlueZ over the system bus (replaces nmcli / bluetoothctl polling).
use crate::util::{call, get_all, paths, prop, prop_bool, prop_paths, prop_str, prop_u32, sysbus};
use std::collections::HashMap;

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Net {
    pub ssid: String,
    pub signal: u32,
    pub secure: bool,
    pub security: String,
    pub active: bool,
    pub known: bool,
    pub uuid: String,
    pub band: String,
    pub freq: u32,
    pub rate: String,
    pub ip: String,
}

#[derive(Clone, Debug, Default)]
pub struct WifiState {
    pub enabled: bool,
    pub wired: Option<String>,
    pub networks: Vec<Net>,
    pub last_scan: i64,
    pub has_wifi: bool,
}

fn security(flags: u32, wpa: u32, rsn: u32) -> String {
    let mut s: Vec<&str> = vec![];
    if flags & 1 != 0 && wpa == 0 && rsn == 0 {
        s.push("WEP");
    }
    if wpa != 0 {
        s.push("WPA1");
    }
    if rsn & (0x100 | 0x200) != 0 {
        s.push("WPA2");
    }
    if rsn & 0x400 != 0 {
        s.push("WPA3");
    }
    if rsn & (0x800 | 0x1000) != 0 {
        s.push("OWE");
    }
    if (wpa | rsn) & 0x200 != 0 {
        s.push("802.1X");
    }
    s.join(" ")
}

/// ssid -> uuid for every saved Wi-Fi profile.
pub async fn saved_wifi() -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(bus) = sysbus().await else { return out };
    let Some(r) = call(&bus, NM, "/org/freedesktop/NetworkManager/Settings", "org.freedesktop.NetworkManager.Settings", "ListConnections", None).await
    else {
        return out;
    };
    for p in paths(&r.child_value(0)) {
        let Some(s) = call(&bus, NM, &p, "org.freedesktop.NetworkManager.Settings.Connection", "GetSettings", None).await else { continue };
        let s = s.child_value(0);
        let Some(c) = prop(&s, "connection") else { continue };
        if prop_str(&c, "type") != "802-11-wireless" {
            continue;
        }
        let ssid = prop(&s, "802-11-wireless")
            .and_then(|w| prop(&w, "ssid"))
            .and_then(|v| v.get::<Vec<u8>>())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        if !ssid.is_empty() {
            out.entry(ssid).or_insert_with(|| prop_str(&c, "uuid"));
        }
    }
    out
}

async fn devices() -> Vec<(String, glib::Variant)> {
    let mut v = vec![];
    let Some(bus) = sysbus().await else { return v };
    let Some(r) = call(&bus, NM, NM_PATH, NM, "GetDevices", None).await else { return v };
    for p in paths(&r.child_value(0)) {
        if let Some(d) = get_all(&bus, NM, &p, "org.freedesktop.NetworkManager.Device").await {
            v.push((p, d));
        }
    }
    v
}
use gtk4::glib;

pub async fn wifi(known: &HashMap<String, String>) -> Option<WifiState> {
    let bus = sysbus().await?;
    let nm = get_all(&bus, NM, NM_PATH, NM).await?;
    let mut st = WifiState { enabled: prop_bool(&nm, "WirelessEnabled"), ..Default::default() };
    let devs = devices().await;
    for (_, d) in &devs {
        if prop_u32(d, "DeviceType") == 1 && prop_u32(d, "State") == 100 {
            let ac = prop_str(d, "ActiveConnection");
            if let Some(a) = get_all(&bus, NM, &ac, "org.freedesktop.NetworkManager.Connection.Active").await {
                st.wired = Some(prop_str(&a, "Id"));
            }
        }
    }
    let Some((wpath, wdev)) = devs.iter().find(|(_, d)| prop_u32(d, "DeviceType") == 2) else { return Some(st) };
    st.has_wifi = true;
    if !st.enabled {
        return Some(st);
    }
    let w = get_all(&bus, NM, wpath, "org.freedesktop.NetworkManager.Device.Wireless").await?;
    st.last_scan = prop(&w, "LastScan").and_then(|v| v.get::<i64>()).unwrap_or(0);
    let active_ap = prop_str(&w, "ActiveAccessPoint");
    let mut seen: HashMap<String, Net> = HashMap::new();
    for ap in prop_paths(&w, "AccessPoints") {
        let Some(a) = get_all(&bus, NM, &ap, "org.freedesktop.NetworkManager.AccessPoint").await else { continue };
        let ssid = prop(&a, "Ssid").and_then(|v| v.get::<Vec<u8>>()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        if ssid.is_empty() {
            continue;
        }
        let freq = prop_u32(&a, "Frequency");
        let sec = security(prop_u32(&a, "Flags"), prop_u32(&a, "WpaFlags"), prop_u32(&a, "RsnFlags"));
        let signal = prop_u32(&a, "Strength");
        let n = Net {
            secure: !sec.is_empty(),
            security: sec,
            active: ap == active_ap,
            known: known.contains_key(&ssid),
            uuid: known.get(&ssid).cloned().unwrap_or_default(),
            band: if freq > 4900 && freq < 5900 { "5 GHz" } else if freq >= 5900 { "6 GHz" } else { "2.4 GHz" }.into(),
            freq,
            rate: format!("{} Mbit/s", prop_u32(&a, "MaxBitrate") / 1000),
            signal,
            ssid: ssid.clone(),
            ip: String::new(),
        };
        let replace = match seen.get(&ssid) {
            None => true,
            Some(o) => n.active || (!o.active && signal > o.signal),
        };
        if replace {
            seen.insert(ssid, n);
        }
    }
    let mut nets: Vec<Net> = seen.into_values().collect();
    nets.sort_by(|a, b| (!a.active, !a.known, std::cmp::Reverse(a.signal), a.ssid.clone()).cmp(&(!b.active, !b.known, std::cmp::Reverse(b.signal), b.ssid.clone())));
    nets.truncate(12);
    if let Some(n) = nets.iter_mut().find(|n| n.active) {
        let ip4 = prop_str(wdev, "Ip4Config");
        if let Some(c) = get_all(&bus, NM, &ip4, "org.freedesktop.NetworkManager.IP4Config").await {
            if let Some(ad) = prop(&c, "AddressData") {
                if ad.n_children() > 0 {
                    n.ip = prop_str(&ad.child_value(0), "address");
                }
            }
        }
    }
    st.networks = nets;
    Some(st)
}

pub async fn request_scan() {
    let Some(bus) = sysbus().await else { return };
    for (p, d) in devices().await {
        if prop_u32(&d, "DeviceType") == 2 {
            let empty = glib::VariantDict::new(None).end();
            let _ = call(&bus, NM, &p, "org.freedesktop.NetworkManager.Device.Wireless", "RequestScan", Some(glib::Variant::tuple_from_iter([empty]))).await;
        }
    }
}

pub async fn active_wifi_strength() -> i32 {
    let Some(bus) = sysbus().await else { return -1 };
    for (p, d) in devices().await {
        if prop_u32(&d, "DeviceType") != 2 {
            continue;
        }
        let Some(w) = get_all(&bus, NM, &p, "org.freedesktop.NetworkManager.Device.Wireless").await else { return -1 };
        let ap = prop_str(&w, "ActiveAccessPoint");
        if ap.is_empty() || ap == "/" {
            return -1;
        }
        return get_all(&bus, NM, &ap, "org.freedesktop.NetworkManager.AccessPoint").await.map(|a| prop_u32(&a, "Strength") as i32).unwrap_or(-1);
    }
    -1
}

// ---------- BlueZ ----------
#[derive(Clone, Debug, PartialEq)]
pub struct BtDev {
    pub address: String,
    pub name: String,
    pub connected: bool,
    pub paired: bool,
    pub kind: &'static str,
    pub battery: Option<u32>,
}
#[derive(Clone, Debug, Default)]
pub struct BtState {
    pub available: bool,
    pub powered: bool,
    pub devices: Vec<BtDev>,
}

fn bt_kind(icon: &str) -> &'static str {
    match icon {
        "audio-headset" | "audio-headphones" => "headphones",
        "audio-card" => "speaker",
        "input-mouse" => "mouse",
        "input-keyboard" => "keyboard",
        "input-gaming" => "gamepad",
        "phone" => "phone",
        "computer" => "computer",
        "input-tablet" => "tablet",
        _ => "other",
    }
}

pub async fn bluetooth() -> BtState {
    let mut st = BtState::default();
    let Some(bus) = sysbus().await else { return st };
    let Some(r) = call(&bus, "org.bluez", "/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", None).await else { return st };
    let objs = r.child_value(0);
    for i in 0..objs.n_children() {
        let ifaces = objs.child_value(i).child_value(1);
        if let Some(a) = prop(&ifaces, "org.bluez.Adapter1") {
            if !st.available {
                st.available = true;
                st.powered = prop_bool(&a, "Powered");
            }
        }
        let Some(d) = prop(&ifaces, "org.bluez.Device1") else { continue };
        let name = prop_str(&d, "Name");
        let addr = prop_str(&d, "Address");
        let alias = prop_str(&d, "Alias");
        let dev = BtDev {
            name: if !alias.is_empty() { alias } else if !name.is_empty() { name.clone() } else { addr.clone() },
            address: addr,
            connected: prop_bool(&d, "Connected"),
            paired: prop_bool(&d, "Paired"),
            kind: bt_kind(&prop_str(&d, "Icon")),
            battery: prop(&ifaces, "org.bluez.Battery1").and_then(|b| prop(&b, "Percentage")).and_then(|v| v.get::<u8>()).map(u32::from),
        };
        if dev.paired || !name.is_empty() {
            st.devices.push(dev); // hide anonymous beacons
        }
    }
    st.devices.sort_by_key(|d| (!d.connected, !d.paired, d.name.to_lowercase()));
    st
}

pub async fn bt_connected_count() -> i32 {
    bluetooth().await.devices.iter().filter(|d| d.connected).count() as i32
}
