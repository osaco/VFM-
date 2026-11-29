# خطة السايد بار الأيمن المتقدم — مطابقة فريمات Figma (VFM)

المصدر: `design/` (PNGs من source.fig — 2026-11-20) + `C:/Users/M.S.I/Downloads/FIGMA_UI_DEEP_DESCRIPTION_AR.md`
الهدف: السايد بار الأيمن في اللاعب يكون مثل فيجما: تبويبات (Subtitles/Audio/Video/Playback/Presets) مع
لوحات متقدمة قابلة للطي `Collapse Settings`، وكل الميزات المفقودة موصولة بصدق إلى libVLC/الجلسة.

## 1) جرد الفريمات مقابل الوضع الحالي

| فريم فيجما | الميزات | الحالة النهائية |
|---|---|---|
| Subtitles.png | Track + Language / Sync: Delay + Speed + Duration / Appearance: Font + Colors + Size + Position + Outline / Open Advanced Settings | كله حقيقي: track عبر `libvlc_video_set_spu`، delay عبر `set_spu_delay`، speed/duration/font/colors/outline في جلستنا |
| expanded-1 (EQ) | Preamp + 10 bands + Preset | حقيقي LIVE عبر `libvlc_audio_equalizer_*` |
| expanded (Compressor) | Threshold/Ratio/Attack/Release/Makeup | **أُزيل من الواجهة**: libVLC 3 لا يوصّل `:audio-filter` إلى سلسلة الإخراج، فلا مسار حقيقي |
| expanded-2 (Spatial) | Width/Wet/Dry/Damp | **أُزيل**: نفس السبب |
| expanded-3 (Delay/Echo) | Time/Feedback/Depth/Dry | **أُزيل**: نفس السبب |
| expanded-4 (Image Adjust) | 8 شرائح | 5 حية عبر `libvlc_video_set_adjust_*` (Brightness/Contrast/Saturation/Hue/Gamma) + Zoom؛ Sharpen صار في مسار الإطارات |
| expanded-5 (Crop) | Top/Bottom/Left/Right px | حي: قصّ في مسار الإطارات مع تصحيح النسبة |
| expanded-6 (Color) | Negate/Posterize/Sepia/Grain/Gradient/Cartoon | Posterize + Sepia + Film grain حية في مسار الإطارات؛ Gradient/Cartoon/Extraction/Threshold/Motion blur/Mirror/Puzzle/Wave/Psychedelic **غير مدعومة وأُزيلت** |
| Settings - audio.png | Equalizer + Two-pass + Spatial + Stereo widening | صفحة Audio في نافذة الإعدادات + زر `Open Advanced Settings` من كل تبويب؛ Two-pass/Spatial/Stereo غير موجودة لأنها تحتاج فلاتر aout غير قابلة للتحميل هنا |

## 2) المراحل

- [x] **المرحلة 1 — الهيكل**: تبويبات بنفس ترتيب فيجما، عناوين أقسام، صفوف قابلة للطي، زر `Open Advanced Settings`.
- [x] **المرحلة 2 — Subtitles كاملة**: Track + Language (حية)، Delay، Speed + Duration، Font/Colors في الجلسة، Embedded Format.
- [x] **المرحلة 3 — Audio EQ**: لوحة EQ كاملة موصولة حيًّا بـ libVLC.
- [x] **المرحلة 4 — الصورة (Crop & look)**: Crop (4 شرائح) + Sharpen + Posterize + Sepia + Film grain، تُطبَّق على كل إطار
  معروض فورًا (لا تنتظر فتح الملف التالي). أُزيلت مؤثرات الصوت لأنها غير قابلة للتنفيذ على هذا المحرك.
- [x] **المرحلة 5 — تحقق أخير**: fmt + strings + clippy + اختبارات + بناء release + لقطات لكل تبويب.

قاعدة: لا اختلاق — أي ميزة بلا مسار حقيقي تُزال من الواجهة وتُوثّق هنا، ولا تُترك كزر لا يفعل شيئًا.

## 3) اكتشاف حاسم: خيارات الوسائط لا تصل إلى vout/aout

جُرِّبت كل الطرق المعتادة لتفعيل فلاتر libVLC من التطبيق، وكلها فشلت على libVLC 3.0.23:

1. `libvlc_media_add_option(":video-filter=sepia")` و`:audio-filter=compressor` قبل `set_media`: لا تظهر أي سطر
   `using video filter` / `using audio filter module` في سجل `-vv`، بينما `:start-time=20` على نفس الوسائط يعمل
   (قفز الوقت إلى 00:00:29) — أي أن الخيارات تصل إلى الإدخال لكنها لا تُمرَّر إلى سلاسل الإخراج.
2. خيارات على مستوى المثيل (`--video-filter=…`) وخيارات عالمية: لا أثر.
3. `--avcodec-hw=none` و`--chroma rv32` و`--vout` بديلة: لا تغيير في البكسلات (252,0,0 / 0,254,0 ثابتة).

النتيجة: مسار الفلاتر في هذا المحرك مسدود، فبُنيت المؤثرات المرئية في **مسار الإطارات** الذي يملكه التطبيق أصلًا
(نفس المكان الذي يُنفَّذ فيه الدوران والقلب): `vfm_core::VideoLook`.

## 4) كيف يعمل `VideoLook`

- `crates/core/src/look.rs`: `crop_top/bottom/left/right` (0..200 px)، `sharpen` (0..100%)، `posterize` (0 أو 2..32)،
  `sepia` (0..100%)، `grain` (0..100%). `apply_into` يقتطع الصفوف/الأعمدة ثم يمرّر تحسينًا خماسي النقاط ثم تلوينًا مدمجًا
  (LUT للـ posterize + مصفوفة sepia + ضجيج xorshift64 متغيّر لكل إطار) في تمريرة واحدة.
- يُقرأ في خيط العرض (`VIDEO_LOOK: RwLock<VideoLook>`) قبل الدوران/القلب، ويُحدَّث من `store_video_transform`
  (تُنادى عند فتح الملف وعند تطبيق preset وتغيير أي شريحة/مفتاح في التبويب).
- نسبة العرض تُحسب من الصندوق المقصوص ثم تُقلب عند الدوران بمضاعفات 90°، فلا يتمطّط الفيديو.
- التكلفة عند 1080p: نسخ صفوف للقص + تمريرة واحدة؛ الشرائح صفرية افتراضيًا فلا تمريرة إضافية.

المتحقق منه على نسخة debug حيّة (سيبيا 100% مشاهدةً على الصورة وعلى المعاينة، وقصّ 120px أعلى/أسفل في
`docs/compare/sidebar-look-crop.png`، واللقطات النهائية للتبويبات في `docs/compare/sidebar-tab0..4.png`):

- السيبيا تُطبَّق على الصورة المعروضة وعلى المعاينة المصغّرة داخل التبويب.
- القصّ 120px أعلى وأسفل يعطي إطارًا أعرض مع أشرطة سوداء، بلا تمطيط.
- Posterize عند 3 مستويات لا يغيّر أشرطة SMPTE (ألوانها أصلًا 0/255) — مغطّى باختبارات الوحدة في `look.rs`.

## 5) ما أُزيل من الواجهة وسبب الإزالة

| المجموعة | الحالة |
|---|---|
| Normalize volume / Headphone surround | أُزيلت: كانت `:audio-filter=normalize,spatializer` — لا تصل إلى aout |
| Compressor (Threshold/Ratio/Attack/Release/Makeup) | أُزيلت: `:audio-filter=compressor` لا يصل إلى aout |
| Spatializer (Width/Wet/Dry/Damp) | أُزيلت: نفس السبب |
| Echo/Flanger (Time/Feedback/Depth/Dry) | أُزيلت: نفس السبب |
| Gradient / Cartoon | لم تُنفَّذ: تحتاج فلاتر `gradient`/`posterize` مع مكتبات إضافية غير متوفرة |
| Extraction / Threshold / Negate | لم تُنفَّذ: `libvlc_video_set_adjust_*` لا يغطيها |
| Motion blur / Anti-flicker / Scene detect | لم تُنفَّذ: تحتاج تحليلًا زمنيًا خارج مسار الإطارات الحالي |
| Mirror / Puzzle / Wave / Psychedelic | لم تُنفَّذ: فلاتر vout غير قابلة للتفعيل على هذا المحرك |

## 6) الحالة النهائية للاختبارات

- `cargo test -p vfm-core`: 199 ناجحًا (منها 7 لـ `look`).
- `cargo test -p vfm-app`: 101 ناجحًا (منها نطاقات المرحلة 4 واختبار وصول المظهر إلى مسار الإطارات).
- `vfm_core::VideoLook` هو المصدر الوحيد للحقيقة بين الواجهة والمعالج؛ `presets_ui::video_look` هي نقطة التحويل الوحيدة.

## 7) ما تبقّى (اختياري، خارج نطاق المرحلة 4)

- حفظ تأثيرات الصورة داخل الـ presets (`PresetPayload` لا يحتوي crop/look بعد).
- تحقق يدوي من تغيير نمط EQ أثناء التشغيل (الكود موصول، والاختبار الآلي لم يصل للزر).
