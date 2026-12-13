//! Phase 6 glue between the preset engine, the right sidebar and libVLC.
//! Slider values are normalised 0..1; real units live here so the UI never hard-codes
//! magic ranges and presets round-trip through the same conversions.

use slint::{ModelRc, SharedString, VecModel};
use vfm_core::{
    AudioPreset, Language, LibraryStore, PlaybackPreset, Preset, PresetPayload, SubtitlePreset,
    VideoPreset,
};

use crate::{i18n, PlayerWindow, PresetRow, SidebarState};

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

fn normalise(value: f32, min: f32, max: f32) -> f32 {
    ((value - min) / (max - min)).clamp(0.0, 1.0)
}

pub fn delay_ms(value: f32) -> i64 {
    ((clamp01(value) * 2.0 - 1.0) * 10_000.0).round() as i64
}

pub fn delay_slider(ms: i64) -> f32 {
    normalise(ms.clamp(-10_000, 10_000) as f32, -10_000.0, 10_000.0)
}

/// Subtitle clock multiplier: 1.0 = as authored, up to 2.0 pulls later cues forward.
pub fn subtitle_speed(value: f32) -> f32 {
    0.5 + clamp01(value) * 1.5
}

pub fn subtitle_speed_slider(speed: f32) -> f32 {
    normalise(speed, 0.5, 2.0)
}

/// Extra on-screen time per cue: -3 s (shorter) … +5 s (longer).
pub fn subtitle_duration_ms(value: f32) -> i64 {
    (-3000.0 + clamp01(value) * 8000.0).round() as i64
}

pub fn subtitle_duration_slider(ms: i64) -> f32 {
    normalise(ms.clamp(-3000, 5000) as f32, -3000.0, 5000.0)
}

/// Equalizer gain mapping shared by the preamp and every band: 0..1 → −20..+20 dB.
pub fn eq_gain_db(value: f32) -> f32 {
    clamp01(value) * 40.0 - 20.0
}

pub fn eq_gain_slider(db: f32) -> f32 {
    normalise(db, -20.0, 20.0)
}
/// Look strengths arrive as 0..1 slider positions and become integer percentages.
pub fn percent(value: f32) -> u8 {
    (clamp01(value) * 100.0).round() as u8
}

/// Crop in pixels. 0 means no crop, and the sliders stop at 200 px.
pub fn crop_px(value: f32) -> u32 {
    (clamp01(value) * 200.0).round() as u32
}

pub fn posterize_level(value: f32) -> u8 {
    (2.0 + (clamp01(value) * 30.0).round()) as u8
}

pub fn posterize_slider(level: u8) -> f32 {
    normalise(f32::from(level.clamp(2, 32)), 2.0, 32.0)
}

/// Everything the frame pipeline needs to paint the look, in one place.
pub fn video_look(state: &SidebarState) -> vfm_core::VideoLook {
    vfm_core::VideoLook {
        crop_top: crop_px(state.video_crop_top),
        crop_bottom: crop_px(state.video_crop_bottom),
        crop_left: crop_px(state.video_crop_left),
        crop_right: crop_px(state.video_crop_right),
        sharpen: percent(state.video_sharpen),
        posterize: if state.video_posterize_on {
            posterize_level(state.video_posterize)
        } else {
            0
        },
        sepia: percent(state.video_sepia),
        grain: percent(state.video_grain),
    }
}

/// Subtitle appearance palettes. Kept in the same order as `subtitle-colors` in
/// `sidebar.slint`; index 0 means "as authored" and has no colour.
pub const SUBTITLE_FONT_LABELS: &[&str] = &["Auto", "Inter", "Noto Sans Arabic"];
pub const SUBTITLE_PALETTE: [Option<(u8, u8, u8)>; 8] = [
    None,
    Some((0xFF, 0xFF, 0xFF)),
    Some((0x00, 0x00, 0x00)),
    Some((0xFF, 0xE0, 0x66)),
    Some((0x4D, 0xD2, 0xFF)),
    Some((0x7B, 0xED, 0x9F)),
    Some((0xFF, 0x9F, 0xF3)),
    Some((0xFF, 0xB3, 0x66)),
];

pub fn color_index_for(hex: &str) -> i32 {
    let Some(rgb) = vfm_core::presets::parse_hex_rgb(hex) else {
        return 0;
    };
    SUBTITLE_PALETTE
        .iter()
        .position(|entry| *entry == Some(rgb))
        .map(|index| index as i32)
        .unwrap_or(0)
}

pub fn color_hex_at(index: i32) -> String {
    SUBTITLE_PALETTE
        .get(index.max(0) as usize)
        .and_then(|entry| *entry)
        .map(vfm_core::presets::format_hex_rgb)
        .unwrap_or_default()
}

pub fn font_index_for(family: &str) -> i32 {
    SUBTITLE_FONT_LABELS
        .iter()
        .position(|label| label.eq_ignore_ascii_case(family.trim()))
        .map(|index| index as i32)
        .unwrap_or(0)
}

pub fn font_family_at(index: i32) -> String {
    SUBTITLE_FONT_LABELS
        .get(index.max(0) as usize)
        .filter(|label| !label.eq_ignore_ascii_case("Auto"))
        .map(|label| label.to_string())
        .unwrap_or_default()
}

pub fn audio_delay_ms(value: f32) -> i64 {
    ((clamp01(value) * 2.0 - 1.0) * 1000.0).round() as i64
}

pub fn audio_delay_slider(ms: i64) -> f32 {
    normalise(ms.clamp(-1000, 1000) as f32, -1000.0, 1000.0)
}

pub fn size_scale(value: f32) -> f32 {
    0.5 + clamp01(value) * 1.5
}

pub fn size_slider(scale: f32) -> f32 {
    normalise(scale, 0.5, 2.0)
}

pub fn precise_px(value: f32) -> f32 {
    12.0 + clamp01(value) * 84.0
}

pub fn precise_slider(px: f32) -> f32 {
    normalise(px, 12.0, 96.0)
}

pub fn position(value: f32) -> f32 {
    clamp01(value)
}

pub fn outline(value: f32) -> f32 {
    clamp01(value) * 4.0
}

pub fn outline_slider(px: f32) -> f32 {
    normalise(px, 0.0, 4.0)
}

pub fn brightness(value: f32) -> f32 {
    clamp01(value) * 2.0
}

pub fn brightness_slider(value: f32) -> f32 {
    normalise(value, 0.0, 2.0)
}

pub fn contrast(value: f32) -> f32 {
    clamp01(value) * 2.0
}

pub fn contrast_slider(value: f32) -> f32 {
    normalise(value, 0.0, 2.0)
}

pub fn saturation(value: f32) -> f32 {
    clamp01(value) * 3.0
}

pub fn saturation_slider(value: f32) -> f32 {
    normalise(value, 0.0, 3.0)
}

pub fn hue(value: f32) -> f32 {
    clamp01(value) * 360.0 - 180.0
}

pub fn hue_slider(value: f32) -> f32 {
    normalise(value, -180.0, 180.0)
}

pub fn gamma(value: f32) -> f32 {
    clamp01(value) * 2.0
}

pub fn gamma_slider(value: f32) -> f32 {
    normalise(value, 0.0, 2.0)
}

pub fn zoom(value: f32) -> f32 {
    0.5 + clamp01(value) * 2.5
}

pub fn zoom_slider(value: f32) -> f32 {
    normalise(value, 0.5, 3.0)
}

pub fn speed(value: f32) -> f32 {
    0.25 + clamp01(value) * 3.75
}

pub fn speed_slider(value: f32) -> f32 {
    normalise(value, 0.25, 4.0)
}

pub fn sleep_minutes(value: f32) -> u32 {
    (clamp01(value) * 24.0).round() as u32 * 5
}

pub fn sleep_slider(minutes: u32) -> f32 {
    normalise(minutes.min(120) as f32, 0.0, 120.0)
}

fn s(text: impl Into<String>) -> SharedString {
    SharedString::from(text.into())
}

pub fn default_state() -> SidebarState {
    let language = i18n::ui_language();
    let mut state = SidebarState {
        show: false,
        tab: 0,
        eq_index: 0,
        aspect_index: 0,
        audio_device_index: 0,
        rotation_index: 0,
        active_preset_index: -1,
        preset_name: s(""),
        preset_scope_label: s(i18n::translate(language, "preset.scope-global")),
        subtitle_font_name: s("Inter"),
        subtitle_language_name: s("Auto"),
        subtitle_delay: delay_slider(0),
        subtitle_size: size_slider(1.0),
        subtitle_position: 0.1,
        subtitle_outline: outline_slider(1.0),
        subtitle_delay_label: s(""),
        subtitle_size_label: s(""),
        subtitle_position_label: s(""),
        subtitle_outline_label: s(""),
        subtitle_relative: true,
        subtitle_timeline: true,
        subtitle_track_index: 0,
        subtitle_language_index: 0,
        subtitle_font_index: 0,
        subtitle_color_index: 0,
        subtitle_outline_color_index: 0,
        subtitle_bold: false,
        subtitle_align: 0,
        subtitle_speed: subtitle_speed_slider(1.0),
        subtitle_duration: subtitle_duration_slider(0),
        subtitle_speed_label: s(""),
        subtitle_duration_label: s(""),
        subtitle_format_label: s("—"),
        audio_delay: audio_delay_slider(0),
        audio_delay_label: s(""),
        eq_preamp: eq_gain_slider(0.0),
        eq_preamp_label: s(""),
        brightness: brightness_slider(1.0),
        contrast: contrast_slider(1.0),
        saturation: saturation_slider(1.0),
        hue: hue_slider(0.0),
        gamma: gamma_slider(1.0),
        zoom: zoom_slider(1.0),
        flip_h: false,
        flip_v: false,
        brightness_label: s(""),
        contrast_label: s(""),
        saturation_label: s(""),
        hue_label: s(""),
        gamma_label: s(""),
        zoom_label: s(""),
        speed: speed_slider(1.0),
        sleep_minutes: sleep_slider(0),
        speed_label: s(""),
        sleep_label: s(""),
        waveform: false,
        metadata: false,
        video_posterize_on: false,
        video_crop_top: 0.0,
        video_crop_bottom: 0.0,
        video_crop_left: 0.0,
        video_crop_right: 0.0,
        video_sharpen: 0.0,
        video_posterize: posterize_slider(4),
        video_sepia: 0.0,
        video_grain: 0.0,
        video_fx_labels: ModelRc::new(VecModel::from(Vec::<SharedString>::new())),
    };
    refresh_labels(&mut state);
    state
}

/// Recompute all human-readable value labels after a slider or preset change.
pub fn refresh_labels(state: &mut SidebarState) {
    let language = i18n::ui_language();
    let size = if state.subtitle_relative {
        format!("{:.2}×", size_scale(state.subtitle_size))
    } else {
        format!("{:.0} px", precise_px(state.subtitle_size))
    };
    state.subtitle_delay_label = s(format!(
        "{:+0.2} s",
        delay_ms(state.subtitle_delay) as f32 / 1000.0
    ));
    state.subtitle_size_label = s(size);
    state.subtitle_position_label = s(format!("{:.0}%", position(state.subtitle_position) * 100.0));
    state.subtitle_outline_label = s(format!("{:.1} px", outline(state.subtitle_outline)));
    state.subtitle_speed_label = s(format!("{:.2}×", subtitle_speed(state.subtitle_speed)));
    state.subtitle_duration_label = s(format!(
        "{:+.2} s",
        subtitle_duration_ms(state.subtitle_duration) as f32 / 1000.0
    ));
    state.eq_preamp_label = s(format!("{:+.1} dB", eq_gain_db(state.eq_preamp)));
    state.audio_delay_label = s(format!(
        "{:+0.2} s",
        audio_delay_ms(state.audio_delay) as f32 / 1000.0
    ));
    state.brightness_label = s(format!("{:.2}", brightness(state.brightness)));
    state.contrast_label = s(format!("{:.2}", contrast(state.contrast)));
    state.saturation_label = s(format!("{:.2}", saturation(state.saturation)));
    state.hue_label = s(format!("{:.0}°", hue(state.hue)));
    state.gamma_label = s(format!("{:.2}", gamma(state.gamma)));
    state.zoom_label = s(format!("{:.2}×", zoom(state.zoom)));
    state.speed_label = s(format!("{:.2}×", speed(state.speed)));
    state.sleep_label = if sleep_minutes(state.sleep_minutes) == 0 {
        s(i18n::translate(language, "tracks.off"))
    } else {
        s(format!("{} min", sleep_minutes(state.sleep_minutes)))
    };
    // Phase 4: one label per look slider, in the order the panel indexes them.
    let video_fx: Vec<SharedString> = vec![
        s(format!("{} px", crop_px(state.video_crop_top))),
        s(format!("{} px", crop_px(state.video_crop_bottom))),
        s(format!("{} px", crop_px(state.video_crop_left))),
        s(format!("{} px", crop_px(state.video_crop_right))),
        s(format!("{}%", percent(state.video_sharpen))),
        s(format!("{}", posterize_level(state.video_posterize))),
        s(format!("{}%", percent(state.video_sepia))),
        s(format!("{}%", percent(state.video_grain))),
    ];
    state.video_fx_labels = ModelRc::new(VecModel::from(video_fx));
}

/// Human-readable scope label: where a preset applies, and where a new one lands.
pub fn scope_label(scope: &vfm_core::PresetScope, language: Language) -> String {
    match scope {
        vfm_core::PresetScope::Global => {
            i18n::translate(language, "preset.scope-global").to_string()
        }
        vfm_core::PresetScope::Folder(path) => path.to_string_lossy().into_owned(),
        vfm_core::PresetScope::Playlist(name) => name.clone(),
    }
}

/// Scope a newly saved preset gets for the media that is currently open.
pub fn scope_for_media(path: &std::path::Path) -> vfm_core::PresetScope {
    if path.exists() {
        if let Some(parent) = path.parent() {
            return vfm_core::PresetScope::Folder(parent.to_path_buf());
        }
    }
    vfm_core::PresetScope::Global
}

pub fn snapshot_payload(state: &SidebarState) -> PresetPayload {
    PresetPayload {
        subtitle: SubtitlePreset {
            enabled: true,
            delay_ms: delay_ms(state.subtitle_delay),
            size_scale: size_scale(state.subtitle_size),
            precise_size: !state.subtitle_relative,
            precise_size_px: precise_px(state.subtitle_size),
            position: position(state.subtitle_position),
            outline: outline(state.subtitle_outline),
            default_language: state.subtitle_language_name.to_string(),
            speed: subtitle_speed(state.subtitle_speed),
            duration_ms: subtitle_duration_ms(state.subtitle_duration),
            font_family: font_family_at(state.subtitle_font_index),
            text_color: color_hex_at(state.subtitle_color_index),
            outline_color: color_hex_at(state.subtitle_outline_color_index),
            bold: state.subtitle_bold,
            text_align: state.subtitle_align.clamp(0, 2) as u8,
        },
        audio: AudioPreset {
            delay_ms: audio_delay_ms(state.audio_delay),
            default_language: "Auto".into(),
            equalizer: AudioPreset::EQ_LABELS
                .get(state.eq_index.max(0) as usize)
                .copied()
                .unwrap_or("Flat")
                .into(),
            // libVLC 3 cannot load `normalize`/`spatializer` on this engine, so the
            // sidebar no longer offers them; old presets keep the fields harmlessly.
            normalize_volume: false,
            headphone_surround: false,
        },
        video: VideoPreset {
            brightness: brightness(state.brightness),
            contrast: contrast(state.contrast),
            saturation: saturation(state.saturation),
            hue: hue(state.hue),
            gamma: gamma(state.gamma),
            zoom: zoom(state.zoom),
            aspect_ratio: VideoPreset::ASPECT_LABELS
                .get(state.aspect_index.max(0) as usize)
                .copied()
                .unwrap_or("Auto")
                .into(),
            rotate_degrees: state.rotation_index.max(0) * 90,
            flip_horizontal: state.flip_h,
            flip_vertical: state.flip_v,
        },
        playback: PlaybackPreset {
            speed: speed(state.speed),
            sleep_minutes: sleep_minutes(state.sleep_minutes),
            show_subtitle_timeline: state.subtitle_timeline,
            show_waveform: state.waveform,
            show_metadata: state.metadata,
        },
    }
}

pub fn apply_payload_to_state(state: &mut SidebarState, payload: &PresetPayload) {
    let relative = !payload.subtitle.precise_size;
    state.subtitle_delay = delay_slider(payload.subtitle.delay_ms);
    state.subtitle_size = if relative {
        size_slider(payload.subtitle.size_scale)
    } else {
        precise_slider(payload.subtitle.precise_size_px)
    };
    state.subtitle_position = position(payload.subtitle.position);
    state.subtitle_outline = outline_slider(payload.subtitle.outline);
    state.subtitle_relative = relative;
    state.subtitle_language_name = s(payload.subtitle.default_language.clone());
    state.subtitle_speed = subtitle_speed_slider(if payload.subtitle.speed > 0.0 {
        payload.subtitle.speed
    } else {
        1.0
    });
    state.subtitle_duration = subtitle_duration_slider(payload.subtitle.duration_ms);
    state.subtitle_font_index = font_index_for(&payload.subtitle.font_family);
    state.subtitle_color_index = color_index_for(&payload.subtitle.text_color);
    state.subtitle_outline_color_index = color_index_for(&payload.subtitle.outline_color);
    state.subtitle_bold = payload.subtitle.bold;
    state.subtitle_align = i32::from(payload.subtitle.text_align.min(2));

    state.audio_delay = audio_delay_slider(payload.audio.delay_ms);
    state.eq_index = payload.audio.equalizer_index() as i32;

    state.brightness = brightness_slider(payload.video.brightness);
    state.contrast = contrast_slider(payload.video.contrast);
    state.saturation = saturation_slider(payload.video.saturation);
    state.hue = hue_slider(payload.video.hue);
    state.gamma = gamma_slider(payload.video.gamma);
    state.zoom = zoom_slider(payload.video.zoom);
    state.aspect_index = payload.video.aspect_index() as i32;
    state.rotation_index = (payload.video.rotate_degrees / 90).clamp(0, 3);
    state.flip_h = payload.video.flip_horizontal;
    state.flip_v = payload.video.flip_vertical;

    state.speed = speed_slider(payload.playback.speed);
    state.sleep_minutes = sleep_slider(payload.playback.sleep_minutes);
    state.subtitle_timeline = payload.playback.show_subtitle_timeline;
    state.waveform = payload.playback.show_waveform;
    state.metadata = payload.playback.show_metadata;
    refresh_labels(state);
}

pub fn push_preset_rows(ui: &PlayerWindow, presets: &[Preset], active_name: &str) {
    let rows: Vec<PresetRow> = presets
        .iter()
        .map(|preset| PresetRow {
            name: s(preset.name.clone()),
            scope: s(preset.scope.label()),
            active: preset.name == active_name,
        })
        .collect();
    ui.set_preset_rows(ModelRc::new(VecModel::from(rows)));
}

pub fn push_options(ui: &PlayerWindow, language: Language) {
    ui.set_eq_options(ModelRc::new(VecModel::from(
        AudioPreset::EQ_LABELS
            .iter()
            .map(|label| s(eq_translation(language, label)))
            .collect::<Vec<_>>(),
    )));
    let mut aspects = vec![s(i18n::translate(language, "aspect.auto"))];
    aspects.extend(
        VideoPreset::ASPECT_LABELS
            .iter()
            .skip(1)
            .map(|label| s(*label)),
    );
    ui.set_aspect_options(ModelRc::new(VecModel::from(aspects)));
}

fn eq_translation(language: Language, label: &str) -> &'static str {
    match label {
        "Flat" => i18n::translate(language, "eq.flat"),
        "Bass boost" => i18n::translate(language, "eq.bass"),
        "Treble boost" => i18n::translate(language, "eq.treble"),
        "Vocal" => i18n::translate(language, "eq.vocal"),
        "Night" => i18n::translate(language, "eq.night"),
        _ => "Flat",
    }
}

/// Apply a payload to live libVLC state and the subtitle session. Safe on the UI thread.
pub fn apply_to_player(
    player: &vlc_wrapper::MediaPlayer,
    subtitles: &std::sync::Mutex<crate::subtitles_ui::SubtitleController>,
    payload: &PresetPayload,
) {
    let mut sc = subtitles.lock().unwrap();
    payload.apply_to_subtitle_session(&mut sc.session);
    drop(sc);
    player.set_audio_delay_ms(payload.audio.delay_ms);
    let _ = player.set_rate(payload.playback.speed);
    player.set_video_adjustments(
        payload.video.contrast,
        payload.video.brightness,
        payload.video.hue,
        payload.video.saturation,
        payload.video.gamma,
    );
    player.set_zoom(payload.video.zoom);
    let _ = player.set_aspect_ratio(payload.video.aspect_cstr());
    let _ = player.set_equalizer_preset(Some(payload.audio.equalizer_index() as u32));
}

/// Resolve and apply the best preset for a media path, updating the UI snapshot.
pub fn apply_for_media(
    db: &LibraryStore,
    ui: &PlayerWindow,
    player: &vlc_wrapper::MediaPlayer,
    subtitles: &std::sync::Mutex<crate::subtitles_ui::SubtitleController>,
    path: &std::path::Path,
) -> Option<String> {
    let language = i18n::ui_language();
    let presets = vfm_core::load_presets(db).ok()?;
    let resolved = vfm_core::resolve_for_media(&presets, path, None)?;
    apply_to_player(player, subtitles, &resolved.payload);
    let mut state = ui.get_sidebar_state();
    apply_payload_to_state(&mut state, &resolved.payload);
    // Rotation and mirroring are pixel transforms performed by the presenter thread,
    // not engine settings. Publish them so an auto-applied preset really turns/mirrors
    // the picture instead of only changing the sidebar read-outs.
    crate::store_video_transform(&state);
    state.preset_scope_label = s(scope_label(&resolved.scope, language));
    ui.set_sidebar_state(state);
    push_preset_rows(ui, &presets, &resolved.name);
    Some(resolved.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_sliders_round_trip() {
        for ms in [-2000, -250, 0, 750, 2000] {
            assert_eq!(delay_ms(delay_slider(ms)), ms);
        }
        for ms in [-1000, -125, 0, 500, 1000] {
            assert_eq!(audio_delay_ms(audio_delay_slider(ms)), ms);
        }
    }

    #[test]
    fn phase_four_look_ranges_match_the_frame_pipeline() {
        assert_eq!(crop_px(0.0), 0);
        assert_eq!(crop_px(1.0), 200);
        assert_eq!(posterize_level(0.0), 2);
        assert_eq!(posterize_level(1.0), 32);
        assert_eq!(percent(0.0), 0);
        assert_eq!(percent(1.0), 100);
        let mut state = default_state();
        assert!(video_look(&state).is_identity());
        state.video_sepia = 1.0;
        state.video_crop_top = 1.0;
        state.video_posterize_on = true;
        let look = video_look(&state);
        assert_eq!(look.sepia, 100);
        assert_eq!(look.crop_top, 200);
        assert_eq!(look.posterize, posterize_level(state.video_posterize));
    }

    #[test]
    fn value_ranges_match_core_defaults() {
        assert_eq!(brightness(0.5), 1.0);
        assert_eq!(contrast(0.5), 1.0);
        assert_eq!(saturation(1.0 / 3.0), 1.0);
        assert!((hue(0.5)).abs() < f32::EPSILON);
        assert_eq!(gamma(0.5), 1.0);
        assert_eq!(zoom(0.2), 1.0);
        assert_eq!(speed(0.2), 1.0);
        assert_eq!(sleep_minutes(0.0), 0);
        assert_eq!(sleep_minutes(1.0), 120);
    }

    #[test]
    fn payload_survives_state_round_trip() {
        let mut payload = PresetPayload::default();
        payload.subtitle.delay_ms = 450;
        payload.subtitle.precise_size = true;
        payload.subtitle.precise_size_px = 38.0;
        payload.video.brightness = 1.4;
        payload.audio.equalizer = "Night".into();
        payload.playback.speed = 1.5;
        payload.playback.sleep_minutes = 30;

        let mut state = default_state();
        apply_payload_to_state(&mut state, &payload);
        let rebuilt = snapshot_payload(&state);
        assert_eq!(rebuilt.subtitle.delay_ms, 450);
        assert!(rebuilt.subtitle.precise_size);
        assert!((rebuilt.subtitle.precise_size_px - 38.0).abs() < 1.0);
        assert!((rebuilt.video.brightness - 1.4).abs() < 0.01);
        assert_eq!(rebuilt.audio.equalizer, "Night");
        assert!((rebuilt.playback.speed - 1.5).abs() < 0.01);
        assert_eq!(rebuilt.playback.sleep_minutes, 30);
    }

    #[test]
    fn scope_label_is_localised_for_global_scopes() {
        assert_eq!(
            scope_label(&vfm_core::PresetScope::Global, Language::En),
            "All media"
        );
        assert_eq!(
            scope_label(&vfm_core::PresetScope::Global, Language::Ar),
            "كل الوسائط"
        );
    }

    #[test]
    fn a_new_preset_scopes_to_the_folder_of_the_open_media() {
        // scope_for_media only scopes files that exist, so create a real one.
        let dir = std::env::temp_dir().join("vfm-preset-scope-test");
        std::fs::create_dir_all(&dir).unwrap();
        let media = dir.join("Ep01.mkv");
        std::fs::write(&media, b"").unwrap();
        match scope_for_media(&media) {
            vfm_core::PresetScope::Folder(folder) => assert_eq!(folder, dir),
            other => panic!("expected a folder scope, got {other:?}"),
        }
        let _ = std::fs::remove_file(&media);
        // A path that does not exist cannot be scoped to a folder.
        assert!(matches!(
            scope_for_media(std::path::Path::new("D:/nowhere/Ep01.mkv")),
            vfm_core::PresetScope::Global
        ));
    }
}
