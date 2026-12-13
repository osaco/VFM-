# VFM — خطة إكمال المشروع الكاملة

**تاريخ الكتابة:** 2026-12-11
**الشجرة العاملة:** `D:\تجاربي\VFM unified` — فرع `merge/v2` — HEAD `4a820f9`
**الشجرة المجمّدة (قراءة فقط):** `D:\تجاربي\VLC MAINE` — وسم `asset-freeze-2026-12-09`
**الموضوع الرئيسي:** [هلا](t3-thread://v2/cf82df61-5838-44db-98a9-31dfc1a8d40c/fa8c5521-8321-45a0-a0b1-c0b98c935380)

---

## 0. ما هذا الملف

هذا ملف خطة هندسي شامل لأي agent/مهندس يكمل المشروع من نقطة التوقف الحالية حتى
الإصدار النهائي. يغطي: الحالة الراهنة، الخطوة الجارية (غير المودَعة)، ثم كل مرحلة
متبقية بمسار عمل واضح. اقرأ §1 ثم §2 ثم §3 ثم اختر المرحلة التي كُلّفت بها.

**للإكمال الفوري للخطوة الجارية فقط**، راجع `HANDOFF_BRIEF.md` — هو ملخّص §3 أدناه.

---

## 1. المشروع

VFM ("Video For Me") — مشغل وسائط لـ Windows فقط، مكتوب بـ **Rust + Slint + libVLC 3.0.24**.
Cargo workspace، edition 2024، Rust 1.95+. الواجهة والوثائق بالعربية والإنجليزية مع دعم RTL كامل.

### البنية

| Crate | الدور |
|---|---|
| `crates/vlc-wrapper` | كل `unsafe`/FFI؛ يحمّل `libvlc.dll` وقت التشغيل عبر libloading. **كل unsafe هنا فقط.** |
| `crates/core` (`player-core`) | الحالة، قائمة التشغيل، المكتبة، الإعدادات، الاختصارات، i18n، العلامة التجارية. **بدون unsafe.** |
| `crates/app` (`player-app`) | واجهة Slint (`ui/*.slint`، مدخل `ui/main.slint`)، ربط المحرك، سحب وإفلات، مسار GPU (`src/gpu.rs`). بيناريان: `vfm`, `spike`. |

### مصادر الحقيقة

- **السلوك:** `design/SPEC.md` (غير موجود في هذه الشجرة — السلوك مأخوذ من `design/tokens.md` و`PHASES.md`)
- **المرئيات:** `design/*.png` (تصديرات Figma)
- **التنسيق:** `design/tokens.md` (ألوان، خطوط، مسافات)
- **خريطة الطريق:** `PHASES.md` (11 مرحلة)
- **القواعد:** `AGENTS.md` + `CLAUDE.md` في جذر المستودع

### البوابة (يجب أن تمرّ قبل كل إيداع)

```powershell
powershell -NoProfile -File scripts/build-local.ps1 -Action Verify
# = cargo fmt --all -- --check && cargo clippy --workspace --all-targets -D warnings && cargo test --workspace
```

- `cargo` العادي يعمل فقط إذا كان MSVC + Windows SDK مثبتاً؛ `build-local.ps1` يُحمّل الـSDK إلى `third_party/` ويضبط `LIB`/linker env. **استخدمه دائماً على جهاز جديد.**
- آخر بوابة خضراء (مودَعة): **394 اختبار** (126 app + 235 core + 9 platform + 24 wrapper).
- اختبار واحد: `cargo test -p player-core <filter>`.
- أعداد الاختبارات في `docs/TEST-COUNTS.md` مُولّدة آلياً: `python scripts/test-count.py`. لا تُعدّل الأرقام يدوياً.

### خطر target-dir junction (D-17b)

`<repo>\target` هو junction ويندوز → `D:\vfm-target`. إذا كان `CARGO_TARGET_DIR` غير مضبوط،
كل بناء يكتب عبر الـjunction إلى `D:` وقد يملأه لصفر بايت — حدث مرتين في أسبوع.

**قبل أي أمر cargo أو deploy:**
```powershell
$env:CARGO_TARGET_DIR = 'D:\vfm-build\target'
```
وتحقق من مساحة `D:` الحرة أولاً. `D:\vfm-target` يجب يبقى فارغاً. حذف أي شيء تحت
أي من المسارين يتطلب موافقة مستخدم صريحة جديدة في كل مرة.

### النشر

- إلى مجلد سطح المكتب المحمول (`Video For Me VFM`، يشمل `libvlc.dll`): `scripts/deploy-desktop.ps1`.
  يتحقق من هاش الـexe المنسوخ مقابل `target/release/vfm.exe`.
- سكربتات الدخان (`scripts/smoke-*.ps1`, `smoke-ui.ps1`) تشغّل الـexe **المُنشَر** على سطح المكتب،
  ليس `target/` — انشر أولاً. تتحقق من ProductName/FileVersion، لذا أي تغيير إصدار في `Cargo.toml`
  يتطلب إعادة بناء + نشر.

### أدوات القياس الموجودة

| الأداة | الغرض |
|---|---|
| `tools/ui_probe.py` | إطار قياس UI عام (إطلاق، SendInput، PrintWindow، مقارنة بكسل) |
| `tools/probe_layout_hotkey.py` | قياس اختصارات لوحة المفاتيح عبر تخطيطات HKL |
| `tools/f5_probe.py` | قياس تركيز بحث المكتبة (F5) |
| `tools/f6f8_probe.py` | قياس OpenSubtitles + إعدادات (F6/F8) |
| `tools/soak_probe.py` | قياس تحمّل طويل الأمد (غير مودَع بعد) |
| `tools/hotkey_probe.py` | قياس الاختصارات العامة |
| `tools/seek_preview_probe.py` | قياس معاينة شريط التقدم |
| `tools/probe_shots.py` | التقاط لقطات شاشة للمقارنة |

---

## 2. ما تم إنجازه (مودَع)

### المرحلة 0 — توحيد الشجرة والبوابة والحوكمة

| الإيداع | المحتوى |
|---|---|
| `1807ba5` | tokens الـrail |
| `1f75aef` | rail + المكتبة المدمجة + جدول القوائم |
| `0d6fd6f` | سجل اختبارات WP-04 + AGENTS.md + PORT_MANIFEST |
| `5411d54` | تقرير Phase 0، البوابة 392/0/0، إثبات الإطلاق، الحوكمة |

- شجرة واحدة قابلة للكتابة (`VFM unified`)، MAINE مجمّدة كوسم `asset-freeze-2026-12-09`.
- نسخة إنقاذ محصّنة في `D:\vfm-bank\2026-12-09\` (53 ملفاً بـ SHA256SUMS).
- إثبات إطلاق: العملية حيّة، 12 نافذة، سجل دورة حياة كامل.

### بنود البوابة الوظيفية Phase 1 (كلها مودَعة)

| البند | الإيداع | المحتوى | الدليل |
|---|---|---|---|
| **F9** | `5e9f7cc` | إغلاق نافذة المشغل ينهي العملية (كان يخفيها فقط) | — |
| **F4** | `896b3cb` | تخطيط العربية (السعودية) يطبع B كـ ligature لام-ألف؛ جدول thread-local لكل HKL يعيدها. البوابة 393. | `docs/audit/PHASE1-F4-2026-12-10.md`, `tools/probe_layout_hotkey.py` |
| **F5** | `c53d3c3` | `Ctrl+F` يحط المؤشر في حقل بحث المكتبة (دالة `focus-input()` عامة بدل نبضة خاصية). | `docs/audit/PHASE1-F5-2026-12-10.md`, `tools/f5_probe.py` |
| **F6/F8** | `4a820f9` | OpenSubtitles end-to-end (TLS مثبّت على NativeTls+PlatformVerifier، worker آمن panic، بحث `matrix` حقيقي + تحميل + تحميل للجلسة)؛ بحث الإعدادات موصول لـ Rust؛ خروج نظيف للإعدادات منفردة. البوابة 394. | `docs/audit/PHASE1-F6F8-2026-12-11.md`, `tools/f6f8_probe.py` |

كل تقرير تدقيق في `docs/audit/PHASE1-*.md` يتبع نفس الهيكل: ما طلبه الخطة ← الطريقة ←
العيوب المكتشفة والمُصلَحة ← النتائج المقاسة ← الحالة.

### حالة المراحل الأصلية (من PHASES.md)

| المرحلة | الحالة | المتبقي الصادق |
|---|---|---|
| 0 — Spike | مبني ومُعاد التحقق | 1080p60 ≈36 fps (RGBA)؛ NV12 + GPU path غير منفّذ |
| 1 — Core engine | منفّذ | UI يستطلع libVLC على 4 Hz بدل استهلاك كل حدث |
| 2 — Design system | منفّذ | — |
| 3 — Player view | منفّذ | — |
| 4 — Queue & library | منفّذ | 10k-item windowing غير مُثبت؛ thumbnails cache-first |
| 5 — Tracks/subtitles/thumbs | منفّذ | Seek preview centre-anchored؛ rotation/flip يحوّل الإطار |
| 6 — Sidebar & presets | منفّذ | rotation/flip يحوّل الإطار |
| 7 — Advanced | منفّذ | Embedded album art غير مستخرج؛ music mode بطاقة مُولّدة |
| 8 — Settings/hotkeys/a11y | منفّذ | Windows high-contrast mode غير مدعوم |
| 9 — Media dialogs | منفّذ | Capture devices من DirectShow؛ conversion progress مقدّر؛ RTSP غير مقدّم |
| 10 — Layout customisation | جزئياً | المشغل يطبّق أي أزرار موجودة، ليس ترتيبها الكامل |
| 11 — Hardening/release | Portable bundle 7/7 | DPI 125/150/200%، multi-monitor، installer signing مفتوحة |

---

## 3. الخطوة الجارية — غير المودَعة (الخط الذي توقف عنده الموضوع الرئيسي)

الشجرة dirty على ميزة جديدة: **وصل repeat/shuffle للمحرّك + auto-advance عند نهاية العنصر**
+ إعادة تصفية المكتبة في الذاكرة. هذا بند "soak/stability" — إثبات أن المشغل يشتغل
لفترة طويلة دون خروج، وأن نموذج repeat/queue موصول من البداية للنهاية.

```
 M crates/app/src/library_ui.rs      # snapshot في الذاكرة، لا SQLite على UI thread
 M crates/app/src/main.rs            # repeat/shuffle للـqueue؛ سياسة نهاية العنصر في tick loop
 M crates/core/src/lib.rs            # re-export EndAction
 M crates/core/src/queue.rs          # RepeatMode::on_end() -> EndAction { Replay, Advance }
?? tools/soak_probe.py               # harness اختبار تحمّل طويل (غير متتبّع)
```

### ما يفعله التغيير (اقرأه قبل اللمس)

1. **`crates/core/src/queue.rs`** — `EndAction` enum جديد (`Replay`, `Advance`) و
   `RepeatMode::on_end()`. فقط `One` يعيد التشغيل؛ `Off` و`All` كلاهما يتقدّم (يختلفان
   في الالتفاف فقط). اختباران جديدان يثبّتان السلوك. `EndAction` مُعاد تصديره من `lib.rs`.

2. **`crates/app/src/main.rs`**:
   - عند الإقلاع، `settings.repeat`/`shuffle` تُطبَّق على `Queue` (كانت مُستمرة ومعروضة
     لكنها لا تصل إليه — فالاختصارات وصفوف الإعدادات لا تفعل شيئاً).
   - معالجات اختصارات repeat/shuffle تستدعي `queue.set_repeat(...)` / `queue.set_shuffle(...)`.
   - في tick loop، **حافة هابطة** (`was_playing && !playing && time_ms + 900 >= length_ms`)
     تُطلق سياسة نهاية العنصر مرة واحدة لكل عنصر:
     - `Replay` → spawn خيط `vfm-repeat` يُنفّذ `stop()` ثم `play()` (libVLC يتجاهل `play()`
       على عنصر منتهٍ — قِيس: مجمّد 10 دقائق — لذا `stop()` أولاً). `stop()` يحجب ~100 ms
       لذا يشتغل خارج خيط UI. مؤقّت 1.2 s يعيد فتح الملف عبر `swap_media` إن لم يستأنف.
     - `Advance` → `u.invoke_next()` على خيط UI.
   - `auto_advance` يمكنه الاعتراض، لكن `Repeat One` الصريح يفوز.

3. **`crates/app/src/library_ui.rs`** — `LibraryController` يحتفظ بـ snapshot في الذاكرة
   لصفوف القسم الحالي. `set_query`/`set_sort` يُعيدان التصفية في الذاكرة بدل إعادة قراءة
   SQLite على خيط UI. فقط `reload` (تغيير قسم/بيانات) يلمس قاعدة البيانات.

4. **`tools/soak_probe.py`** (جديد) — harness تشغيل طويل. يُطلق البيناري release على
   profile مؤقت بـ `repeat = "one"`، يأخذ عينات: العملية حيّة، WM_NULL ping latency،
   PrintWindow frame-liveness diff، RSS. في النهاية يُرسل `WM_CLOSE` ويتحقق من خروج نظيف.
   معيار القبول "8 ساعات دون خروج"؛ يدعم `--minutes 10` للتدخين و`--hours 8`.

### لماذا توقف الموضوع الرئيسي (فشل مزوّد، ليس خطأ كود)

- Run 29 (opencode): "Free usage limit reached."
- Run 30 (hy3): "The agent refused this request."
- الكود **غير مودَع وغير محكوم ببوابة**. آخر رسالة ناجحة قالت: الإصلاح مُثبَت —
  10 إعادات تشغيل نظيفة، 9/9 كتل إطارات تتحرك، RSS 251→256 MB، 0 ping فائتة.

### مسار الإكمال (4 خطوات — تفاصيل في `HANDOFF_BRIEF.md`)

**Step A — البوابة:** شغّل `build-local.ps1 -Action Verify` على الـdirty. متوقع ≈396 اختبار
(394 + اختبارا queue الجديدين). لو فشل: اقرأ الخطأ، أصلح أصغر شي.

**Step B — اختبار تحمّل 10 دقائق:** `python tools/soak_probe.py --minutes 10 --media ... --clip-seconds 30`
على بيناري البوابة. اترك الجهاز وحده. معايير: بقاء العملية، 0 ping فائتة، p95 < 500 ms،
إطارات تتحرك، RSS ثابت، خروج نظيف.

**Step C — إيداعان:**
1. الميزة: `app: the queue repeat/shuffle reaches the engine and end-of-item auto-advances`
   (الملفات: `queue.rs`, `lib.rs`, `main.rs`, `library_ui.rs`)
2. الـharness + التقرير: `docs: the soak harness and the long-run stability proof`
   (`tools/soak_probe.py` + `docs/audit/PHASE1-2026-12-11.md`)

**Step D — بلّغ وأوقف:** رد للمستخدم بالعربي بالهاشات + عدد الاختبارات + نتيجة التحمّل +
مسار الأدلة. ثم **stop**.

---

## 4. المسارات المتبقية بعد الخطوة الجارية (بالترتيب)

> **لا تبدأ أي منها إلا بإذن صريح من المستخدم.** هذه خريطة، ليس تكليفاً.

### المسار R1 — إعادة التحقق البصري (Visual fidelity)

**الهدف:** إثبات أن كل شاشة تطابق `design/*.png` بكسلياً.

**الخطوات:**
1. شغّل `tools/probe_shots.py` على البيناري المنشور لالتقاط كل الشاشات في الوضعين
   الفاتح والداكن، EN و AR، عند 100% و 125% DPI.
2. قارن مع `design/*.png` باستخدام `docs/compare/` (موجود كبنية).
3. اكتب تقرير `docs/audit/PHASE2-VISUAL-2026-12-XX.md` بنفس هيكل تقارير Phase 1.
4. صلّح أي انحراف > 3px عبر tokens فقط (`ui/theme.slint`)، لا أرقام سحرية.

**المعيار:** كل شاشة تطابق Figma ضمن 3px في كلا الوضعين وكلا اللغتين.

### المسار R2 — إعادة التحقق الوظيفي الشامل (Functional regression)

**الهدف:** إثبات أن كل بند في SPEC/tokens يعمل في الشجرة الموحدة، لا فقط في MAINE.

**البنود المتبقية للقياس (من تقارير Phase 1):**
- **F4 re-check على الشجرة الموحدة** — مغطى في `896b3cb`؛ أعد التحقق فقط لو لمس تغيير
  queue توجيه الاختصارات (لم يفعل).
- **إثبات بصري للـrail المكتبة المدمجة** (متتبع F5) — `c53d3c3` يغطي تركيز البحث؛
  الفرق البصري للـrail/panel مقابل `design/*.png` خطوة منفصلة.
- **OpenSubtitles RTL/عربي + DPI غير 125%** — مذكور تحت "Not tested" في
  `PHASE1-F6F8-2026-12-11.md` §6.
- **استنزاف حصة التحميل / rate-limit / مطابقة movie-hash حقيقية** — نفس §6.
- **اختبار تحمّل 8 ساعات** — خيار Step B في HANDOFF_BRIEF.

**الخطوات:**
1. شغّل كل `tools/*_probe.py` على البيناري المنشور.
2. لكل بند، اكتب تقرير أو أضفه لتقرير موجود.
3. صلّح أي عيب مكتشف.

### المسار R3 — إكمال Phase 4 (Queue & Library) — الفجوات

**المتبقي الصادق:**
- **10k-item windowing** غير مُثبت end to end. الخطوة: أنشئ قاعدة بيانات SQLite بـ10k
  عنصر، افتح المكتبة، قِس زمن التمرير واستهلاك الذاكرة. إن بطُء: نفّذ virtualization.
- **Thumbnail generation** cache-first. تحقق أن المولّد يشتغل في الخلفية ولا يحجب UI.

### المسار R4 — إكمال Phase 5 (Tracks/Subtitles/Thumbs) — الفجوات

**المتبقي الصادق:**
- **Seek preview** centre-anchored بدل pinned to hover x. صلّح في `ui/seekbar.slint`.
- **Rotation/flip** يحوّل الإطار المُعدّ بدل عرض الأصل. صلّح في مسار GPU/CPU.

### المسار R5 — إكمال Phase 7 (Advanced) — الفجوات

**المتبقي الصادق:**
- **Embedded album art** غير مستخرج. استخدم `lofty` لاستخراج الـart من ملفات الصوت.
- **Music mode** يستخدم بطاقة مُولّدة بدل الـart الحقيقي.

### المسار R6 — إكمال Phase 8 (Settings/a11y) — الفجوات

**المتبقي الصادق:**
- **Windows high-contrast mode** غير مدعوم. اكتشفه عبر `SystemParametersInfo`، بدّل tokens.

### المسار R7 — إكمال Phase 10 (Layout customisation) — الفجوات

**المتبقي الصادق:**
- **ترتيب الأزرار** — المشغل يطبّق أي أزرار موجودة، ليس ترتيبها الكامل بالسحب.
  نفّذ palette + snap guides في شاشة التخصيص.

### المسار R8 — Phase 11 (Hardening & Release)

**هذا مسار الإصدار النهائي.** كل ما سبق يجب أن يكون مغلقاً قبله.

**الخطوات:**
1. **الأداء:** زمن الإقلاع، الذاكرة، مكتبة 10k+، seek latency، تشغيل 4K، جلسات طويلة
   (leak check).
2. **المتانة:** libvlc مفقود/تالف، ملفات غير مدعومة، فشل شبكة، أخطاء صلاحيات؛
   crash logging + ملف تشخيصات opt-in.
3. **إمكانية الوصول:** keyboard navigation، focus rings، high contrast، screen-reader names.
4. **مقارنة Figma كاملة:** كل شاشة عند 100/125/150/200% DPI، light + dark، EN + AR.
5. **التغليف:**
   - portable zip (`tools/package.ps1` — موجود، يُنشئ `dist/SHA256SUMS.txt`)
   - installer (WiX أو Inno Setup) يضمّ `libvlc.dll`, `libvlccore.dll`, `plugins/`,
     أيقونة التطبيق، `THIRD_PARTY_LICENSES` (إشعارات LGPL)، ارتباطات الملفات، uninstaller.
   - **Inno Setup غير مثبت على هذا الجهاز** — ثبّته أولاً أو استخدم WiX.
   - **أيقونة EXE غير مضمّنة عند الربط** — `build.rs` يُولّد `.res` بالأيقونة/الإصدار/الـmanifest؛
     تحقق أنها تُضمّن فعلاً في الـlink.
6. **CI (اختياري):** GitHub Actions: build, test, package artifacts. حالياً لا CI (`.github/` غائب).
7. **README و `docs/testing.md`:** أكملها.

---

## 5. القواعد الصارمة (من AGENTS.md / CLAUDE.md)

- **لا تستدعي libVLC من داخل frame callbacks؛ لا تبلّك UI thread على libVLC.** مسار الـreplay
  ينفّذ `stop()` على خيط منفصل — حافظ على ذلك.
- البوابة قبل كل إيداع: `cargo fmt`, `clippy -D warnings`, `cargo test --workspace`.
  commits صغيرة، ميزة واحدة لكل commit.
- **لا `let _ =` على استدعاءات فاشلة** — اعرض الأخطاء للمستخدم. لا بيانات وهمية/عينية في
  مسار المستخدم؛ كل تحكم مرئي موصول أو معطّل بصرياً بسبب.
- UI state changes فقط بعد تأكيد المحرك (مثلاً `Playing` فقط بعد نجاح libVLC).
- التنسيق فقط عبر `ui/theme.slint` tokens — لا أرقام/ألوان سحرية في الشاشات.
- كل سلاسل UI عبر i18n (`ui/i18n.slint`)؛ إنجليزي + عربي مع RTL mirroring كامل.
- العلامة التجارية في وحدة واحدة (`crates/core/src/brand.rs`)؛ لا اسم VLC أو شعار المخروط
  في أي مكان (شعارنا الخاص). اللون البرتقالي ومخروط الصوت مسموح.
- Clippy lints denied workspace-wide: `undocumented_unsafe_blocks`, `unsafe_op_in_unsafe_fn`.
  كل unsafe في `crates/vlc-wrapper` فقط.
- خارج النطاق: تشغيل عكسي (libVLC لا يستطيع)، أي شيء ليس في SPEC.md.
- أعلام CLI مفيدة للاختبار: `--idle`, `--no-media`, `--library`, `--library-section N`,
  `--size WxH`, `--dark/--light`, `--settings`.
- ملفات scratch في الجذر (`review-*.log`, `crash-*.patch`, `new-main.rs`, `head-main.rs`, `nul`)
  ليست مصدر — لا تشير إليها ولا "نظّفها" دون سؤال.
- لا CI workflows؛ البوابة محلية فقط.
- النشر فقط عبر `scripts/deploy-desktop.ps1`. سكربتات الدخان تشغّل الـ**منشور**، انشر أولاً.
- SQLite مرتبطة كـ DLL رسمي (`SQLITE3_LIB_DIR` في `.cargo/config.toml`)؛ كل بيناري يلمس
  `rusqlite` يحتاج `sqlite3.dll` بجانبه. بعد `rm -rf target/debug`:
  `cp vendor/sqlite/lib/sqlite3.dll target/debug/deps/`

---

## 6. متى تسأل المستخدم

اسأل (لا تفترض) إذا:
- البوابة فشلت بطريقة تحتاج **قرار تصميم** (token جديد، سلسلة، تغيير سلوك خارج نية الـdiff).
- اختبار التحمّل فشل في check يبدو **عيباً حقيقياً** (memory leak > 150 MB، pings فائتة،
  إطارات مجمّدة، خروج قذر) بدل مشكلة بيئة harness — اقتبس سطر `report.json` والـcheck الفاشل.
- مُغرم ببدء أي مسار من §4.
- تشغيل 8 ساعات مرغوب (يحتاج جهاز غير مراقب 8 ساعات).
- حذف أي شيء تحت `target/` أو `D:\vfm-target` أو `D:\vfm-build\target`.
- تثبيت Inno Setup/WiX أو أي أداة نظام.

وإلا: اتخذ القرار المعقول، أنجز العمل، بلّغ، أوقف.

---

## 7. قائمة مرجعية للإكمال الكامل

- [ ] **الخطوة الجارية:** إيداع queue/repeat/shuffle + soak (§3, HANDOFF_BRIEF.md)
- [ ] **R1:** مقارنة بصرية كاملة لكل شاشة (§4 R1)
- [ ] **R2:** قياس وظيفي شامل، كل probes خضراء (§4 R2)
- [ ] **R3:** 10k-item windowing مُثبت (§4 R3)
- [ ] **R4:** seek preview pinned؛ rotation/flip على الإطار المُعدّ (§4 R4)
- [ ] **R5:** embedded album art؛ music mode بالـart الحقيقي (§4 R5)
- [ ] **R6:** high-contrast mode مدعوم (§4 R6)
- [ ] **R7:** ترتيب الأزرار بالسحب (§4 R7)
- [ ] **R8 Phase 11:**
  - [ ] أداء: إقلاع، ذاكرة، 4K، leak check
  - [ ] متانة: libvlc مفقود، فشل شبكة، crash logging
  - [ ] a11y: keyboard nav، focus rings، screen-reader
  - [ ] مقارنة Figma 100/125/150/200%، light+dark، EN+AR
  - [ ] installer (Inno Setup/WiX) + أيقونة EXE + LGPL notices
  - [ ] README و docs/testing.md مكتملة
- [ ] **الإصدار:** portable zip + installer على سطح المكتب، 7/7 smoke
