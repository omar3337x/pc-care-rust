# PC Care — قسم الأجهزة / Devices (Rust + Win32)

نسخة Rust من أداة PC Care، قسم الأجهزة بس. ملف .exe واحد، من غير PowerShell ومن غير .NET.

## إيه اللي جواه

- جدول بنفس أعمدة النسخة الحالية: الجهاز / الحالة / إصدار الدرايفر / التاريخ / الشركة.
- الحالة: سليم / OK أو محتاج تدخل / Needs attention (code)، وسبب أول مشكلة في شريط الحالة.
- قراءة حقيقية من ويندوز عن طريق:
  - SetupAPI (`SetupDiGetClassDevsW` + `SetupDiEnumDeviceInfo` + `SetupDiGetDeviceRegistryPropertyW`) لاسم الجهاز والشركة.
  - `SetupDiOpenDevRegKey` + `RegQueryValueExW` لقراءة DriverVersion و DriverDateData من ريجستري الدرايفر.
  - CfgMgr32 (`CM_Locate_DevNodeW` + `CM_Get_DevNode_Status`) لحالة الجهاز وكود المشكلة.
- واجهة Win32 أصلية عن طريق native-windows-gui (مفيش Slint ولا egui).
- أربع تبويبات: الأجهزة / الصحة / الصيانة / التقرير (الأجهزة شغال، الباقي بيتبني نسخة ورا نسخة).
- بحث فوري، وترتيب بالضغط على عنوان العمود، وتصدير CSV، وفلتر "المشاكل فقط / Problems only"، ونقطة ملوّنة (أخضر/أحمر) جنب كل جهاز، وشريط حالة فيه العدد وآخر وقت فحص.
- `PCCare.exe --problems-only` بيبدأ والفلتر شغال (مفيد للاختبار الآلي والـCI).
- مانيفست (visual styles + DPI awareness + معلومات النسخة) بيتجمّع ويتحقن في الـexe عن طريق `build.rs` + `embed-resource` (الملفات `pccare.rc` و `pccare.manifest` في جذر المشروع).

## البناء على ويندوز

محتاج Rust stable + MSVC build tools (ودي موجودة على أي ماكينة عليها Visual Studio Build Tools):

```
cargo build --release
```

الناتج: `target\release\PCCare.exe`.

مفيش أي إعداد إضافي: `build.rs` بيلاقي `rc.exe` من الـMSVC toolchain لوحده، ولو الهدف GNU بيستخدم `windres`.

## البناء من لينكس (كروس كومبايل)

ممكن، بس محتاج mingw-w64 نسخة لينكس + `rustup target add x86_64-pc-windows-gnu`، وبعدين:

```
cargo build --release --target x86_64-pc-windows-gnu
```

## CI: البناء والتشغيل الحقيقي على ويندوز

`.github/workflows/windows.yml` بيشتغل على `windows-latest` مع كل push على `main`:

1. `cargo test` ثم `cargo build --release`.
2. يعطّل جهاز سوفت وير غير مؤثر (`Microsoft GS Wavetable Synth`) عشان يتولد مسار «محتاج تدخل»، وبعدها يشغّل `PCCare.exe` فعليًا على الـrunner، يستنى النافذة تظهر، وياخد سكرين شوت، وبعدين يضغط «المشاكل فقط» وياخد سكرين تاني (`screenshot.ps1`)، ويرجّع الجهاز زي ما كان.
3. يرفع الـexe والسكرين شوت كـartifacts.
4. يعمل GitHub Release بالـexe والسكرين شوت.

## اللي متأكدش منه

- الأداة لسه ما اتجربتش على أجهزة فيها مشاكل حقيقية (drivers ناقصة / كود 28 و18…) — الـCI بيتأكد إنها بتفتح وبتقرأ الأجهزة، مش إن كل أكواد المشاكل معروضة صح.
- الأجهزة اللي `CM_Locate_DevNodeW` بيرجع فيها خطأ بتتعرض "سليم" (مش شائعة، بس مش مضمونة 100%).
- الـexe مش موقّع (unsigned)، فممكن SmartScreen يعترض عليه أول مرة.
