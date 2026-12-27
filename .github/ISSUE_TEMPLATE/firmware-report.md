---
name: Firmware / Modem Compatibility Report
about: Report another modem model (e.g. Jointelly MT6890, ZLT X28) or firmware compatibility quirk in NetMark
title: "[Firmware] "
labels: compatibility
---

### Hardware & Firmware
- **Modem Model / Branding:** (e.g. Jointelly MT6890 / ZLT X28 / operator variant)
- **Firmware Version:** (from Web UI System Info)
- **OS & App Version:** (e.g. Windows 11, v1.0.0)

### Behavior Observed
- **Login / Telemetry:** Works / Fails (paste error from Live Output Log)
- **RF Decoding (`RSRP` / `RSRQ` / `SINR` / `CQI` / `dl_bw`):**
- **Band Lock / RAT Switch:**
- **Wi-Fi Controls (`2.4G Ch` / `5G Switch` / `Clients`):**

### Anonymized `ubus` Response Sample (Optional)
> **Privacy:** Redact IMEI, IMSI, ICCID, phone number, WAN IP, Wi-Fi passwords, and MAC addresses before posting.

```json
// Paste anonymized output of get_cellList_info / get_cellReg_info / get_device_info
```
