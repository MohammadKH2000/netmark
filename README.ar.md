<p align="center">
  <a href="README.md">English</a> ·
  <a href="README.fa.md">فارسی</a> ·
  <strong>العربية</strong> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ru.md">Русский</a>
</p>

<div dir="rtl">

# Jointelly MT6890 Control

[![Version](https://img.shields.io/badge/version-v1.0.0-1f6feb?style=flat-square)](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-3fb950?style=flat-square)](LICENSE)
[![Stack](https://img.shields.io/badge/Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://v2.tauri.app)
[![Platforms](https://img.shields.io/badge/Windows%20%7C%20Linux-6e7681?style=flat-square)](#التنزيل-والبدء-السريع)

تطبيق سطح مكتب خفيف وأصلي (~6.8 MB للملف التنفيذي، ~8 MB ذاكرة في شريط النظام) للتحكم وقفل النطاقات وتشخيص إشارة أجهزة **Jointelly MT6890** 5G/4G. يفصل مشاكل الشبكة المحلية (`PC ↔ Modem`) عن مشاكل البرج والمزود (`Modem ↔ Internet`) عبر واجهة OpenWrt `ubus` القياسية.

## المزايا

- **قراءة دقيقة لإشارة RF:** عرض مباشر لـ `RSRP` و`RSRQ` و**`SINR` الفعلي** (بدقة `0.25 dB` من `cellReg.qr_sinr` / `dev_info` لتجاوز خلل `ss_sinr`) و`CQI` و`PCI` و`ARFCN` و`TA` و`CA` وعرض القناة.
- **مختار النطاقات والإعدادات المخصصة:** تبديل `FULL` أو أي نطاق LTE (`B1/B3/B7/B8/B20/B28/B38/B40/B41/B42`) ووضع RAT (`4G Only`، `4G/3G`، `5G NSA`، `5G SA`، `Auto`)؛ حفظ وتطبيق الإعدادات من الواجهة أو شريط النظام.
- **التبديل التلقائي للنطاق بالتطبيق:** مراقب اختياري كل 5 ثوانٍ — يقفل على النطاق/RAT المستهدف عند تشغيل تطبيقك ويستعيد الإعداد السابق بعد المهلة.
- **اختبارات السرعة ومسح النطاقات:** **اختبار سريع** للبينج الخامل (`الراوتر`، `1.1.1.1`، هدف ثانوي)، DNS غير مخزن، تنزيل/رفع 4 مسارات مع تضخم المخزن (`A+..F`) وبروكسي اختياري. **مسح النطاقات** يختبر النطاقات الفردية وتركيبات CA مع استعادة تلقائية مضمونة.
- **توجيه الهوائي والواي فاي وربط ADB:** مقياس حي كل 1.5–2 ثانية مع حفظ الذروة (واي فاي PC، هاتف USB، خلوي المودم)، إشارة كل هوائي، عدم التماثل، انقطاعات 24 ساعة، وربط USB للهاتف بنقرة واحدة (`rndis`).
- **واجهة مرنة بـ 5 لغات:** شروحات فورية عند التمرير، بطاقات قابلة للسحب والإخفاء، سمات **النظام / داكن / فاتح**، أحجام نص **مضغوط / عادي / كبير**، و5 لغات (`العربية` بخط Vazirmatn المدمج، `EN / FA / ZH / RU`).

## التنزيل والبدء السريع

1. نزّل الإصدار من [**Releases**](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases): نسخة ويندوز المحمولة/المثبت (`.exe`) أو لينكس (`.deb` / `.AppImage`) وتحقق عبر `SHA256SUMS.txt`.
2. شغّل التطبيق ← انقر **Configure Modem Login** (أو ⚙️) ← أدخل IP المودم (`192.168.70.1`) واسم المستخدم وكلمة المرور ← **اختبار الاتصال** ← **حفظ**.
3. تُحفظ بيانات الدخول محلياً فقط في `secrets.json` بصلاحيات المستخدم، وتبقى طلبات المودم مباشرة (`.no_proxy`).

> **ملاحظات:** في ويندوز غير الموقّع انقر **More info → Run anyway** لتجاوز SmartScreen. يتطلب مسح شبكات الواي فاي المجاورة في ويندوز 11 تفعيل **Location Services**.

## الاختصارات

`F5` / `Ctrl+R` تحديث · `Ctrl+P` البينج المباشر · `Ctrl+M` توجيه الهوائي · `Ctrl+H` السجل · `Esc` إغلاق النافذة

## التوافق والأمان

- مُختبر على **Jointelly MT6890** (`JY_21H01_U1_v1.20`). يستخدم واجهات HTTPS `ubus` الأصلية فقط دون أي تعديل على النظام الثابت أو NVRAM.
- لديك إصدار ثابت مختلف؟ افتح [تقرير Firmware](.github/ISSUE_TEMPLATE/firmware-report.md).

## البناء من المصدر

يتطلب Rust وNode.js 22+ و`pnpm` (وفي لينكس أيضاً `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`).

</div>

```bash
pnpm install --frozen-lockfile && pnpm tauri build
```

<div dir="rtl">

## الرخصة

[MIT](LICENSE)

</div>
