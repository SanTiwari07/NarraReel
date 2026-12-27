pub mod analyze;
pub mod audio;
pub mod captions;
pub mod config;
pub mod director;
pub mod duration;
pub mod emotion_refs;
pub mod error;
pub mod models;
pub mod pipeline;
pub mod render;
pub mod timing;
pub mod voices;
pub mod worker;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use crate::analyze::{analyze_script, detect_language, synthesis_units};
    use crate::audio::{
        apply_word_emphasis, assemble, estimate_ambient_floor_db, make_room_tone, read_wav,
        tempo_filter, write_wav,
    };
    use crate::captions::{
        ass_style_color, build_captions, build_srt, get_format, parse_hex, resolve_style, srt_time,
    };
    use crate::director::{
        build_performance_plan, expressive_pause_default, infer_mood, mood_eq_filter,
        strip_director_tags,
    };
    use crate::duration::{format_duration, parse_duration, plan};
    use crate::emotion_refs::{
        map_mood_to_emotion_ref, select_prosody_window, validate_http_emotion_ref,
    };
    use crate::models::{
        BackgroundConfig, ExportConfig, ProjectConfig, Token, VoiceSelection, WordTiming,
    };
    use crate::pipeline::{clean_jobs, export_name, CachedClip, SentenceCache};
    use crate::timing::{enforce_quality, native_timings, syllable_estimate};
    use crate::voices::profile_dir;
    use crate::worker::decode_pcm16_wav;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn test_strip_director_tags_and_no_duplicate_reactions() {
        let script = "[relief] Oh, thank goodness. [sigh] [discovery] Wait, did *you* see that? [pause 0.7s] Amazing!";
        let analysis = analyze_script(script);
        assert_eq!(analysis.director_tags, 4);
        assert_eq!(analysis.sentences.len(), 3);
        assert_eq!(analysis.sentences[0].mood.as_deref(), Some("relief"));
        assert_eq!(analysis.sentences[1].mood.as_deref(), Some("discovery"));
        let s0_tts = analysis.sentences[0].tts_text.as_deref().unwrap_or("");
        let s1_tts = analysis.sentences[1].tts_text.as_deref().unwrap_or("");
        let sigh_count = s0_tts.matches("[sigh]").count() + s1_tts.matches("[sigh]").count();
        assert_eq!(sigh_count, 1, "s0={s0_tts:?} s1={s1_tts:?}");
        assert!(analysis.tokens.iter().any(|t| t.text == "you" && t.emphasis));
    }

    #[test]
    fn test_unicode_whitespace_no_panic_and_indic_counts() {
        // Regression for CRITICAL #1 (em-space inverted slice panic)
        let a = analyze_script("Hi there.\u{2003}Second.");
        assert_eq!(a.sentences.len(), 2);

        // Regression for HIGH #6 (Devanagari matras must not inflate letters/syllables)
        assert_eq!(syllable_estimate("दुनिया"), 3.0);
        assert_eq!(detect_language("दुनिया hello"), "en");
        let num_a = analyze_script("साल २०२६ में");
        assert!(num_a.warnings.iter().any(|w| w.code == "contains_numbers"));

        // Regression for LOW #16 (limit=0 must not recurse infinitely)
        let units = synthesis_units(&a, 0, false, 34);
        assert_eq!(units.len(), 3);
    }

    #[test]
    fn test_cyrillic_initials_not_split() {
        let analysis = analyze_script("Роман написал «А. С. Пушкин» в девятнадцатом веке.");
        assert_eq!(analysis.language_hint, "ru");
        assert_eq!(analysis.sentences.len(), 1);
    }

    #[test]
    fn test_conversational_mood_inference_and_transition_pause() {
        assert_eq!(infer_mood("Oh, thank goodness it worked.", false, false), Some("relief"));
        assert_eq!(infer_mood("Wait, listen to this idea.", false, false), Some("discovery"));
        assert_eq!(infer_mood("I'm so sorry about that.", false, false), Some("apology"));
        assert_eq!(infer_mood("Take your time, no rush.", false, false), Some("reassurance"));

        let same = expressive_pause_default("Hello.", Some("relief"), false, None, Some("relief"));
        let shifted = expressive_pause_default("Hello.", Some("relief"), false, None, Some("discovery"));
        assert!((shifted - same - 0.18).abs() < 1e-6);

        // Regression: unknown / blank mood returns None for mood_eq_filter
        assert!(mood_eq_filter(Some("")).is_none());
        assert!(mood_eq_filter(Some("nonexistent")).is_none());
        assert!(mood_eq_filter(Some("relief")).is_some());
    }

    #[test]
    fn test_performance_plan_and_emotion_ref_validation() {
        let a = analyze_script("[relief] Oh, we made it. [joy] That was *incredible*!");
        let beats = build_performance_plan(&a, Some("auto"));
        assert_eq!(beats.len(), 2);
        assert!(beats[0].transition_after);
        assert_eq!(beats[1].emphasis, vec!["incredible!".to_string()]);
        assert_eq!(map_mood_to_emotion_ref("excited"), "joy");
        assert!(validate_http_emotion_ref(Some("auto")).is_ok());
        assert!(validate_http_emotion_ref(Some("relief")).is_ok());
        assert!(validate_http_emotion_ref(Some("C:\\Windows\\win.ini")).is_err());
    }

    #[test]
    fn test_prosody_window_selects_expressive_region() {
        let sr = 24_000u32;
        let mut samples = vec![0.0_f32; sr as usize * 12];
        for (i, sample) in samples.iter_mut().enumerate().take(sr as usize * 9).skip(sr as usize * 4) {
            let t = i as f32 / sr as f32;
            let env = 0.05 + 0.35 * (t * 4.0).sin().abs();
            *sample = env * (2.0 * std::f32::consts::PI * 220.0 * t).sin();
        }
        let win = select_prosody_window(&samples, sr, 5.0);
        assert_eq!(win.len(), sr as usize * 5);
        let rms = (win.iter().map(|&x| x * x).sum::<f32>() / win.len() as f32).sqrt();
        assert!(rms > 0.05);
    }

    #[test]
    fn test_duration_parse_format_plan_and_nan_guards() {
        assert_eq!(parse_duration("90s").unwrap(), 90.0);
        assert_eq!(parse_duration("1m30s").unwrap(), 90.0);
        assert_eq!(parse_duration("1:30").unwrap(), 90.0);
        assert_eq!(format_duration(90.0), "1:30");
        assert!(parse_duration("0s").is_err());
        assert!(parse_duration("5ms").is_err());
        // Overflow -> Inf must error
        assert!(parse_duration(&format!("{}s", "9".repeat(400))).is_err());

        let a = analyze_script("One two three four five. Six seven eight nine ten.");
        let p = plan(&a, Some(14.0), Some(10.0), "default");
        assert_eq!(p.target_seconds, Some(10.0));
        assert!(!p.options.is_empty());

        // Zero cps / zero target must fall back cleanly without Inf/NaN
        let p0 = plan(&a, Some(0.0), Some(0.0), "default");
        assert!(p0.target_seconds.is_none());
        assert!(p0.estimate_1x.total_seconds.is_finite());
    }

    #[test]
    fn test_native_timings_sequence_alignment_and_enforce_quality() {
        // Regression for HIGH #2: expanding "2026" into 5 spoken words must NOT break later matches
        let a = analyze_script("In 2026 we launched it.");
        let ew = vec![
            ("In".into(), 0.0, 0.2),
            ("two".into(), 0.2, 0.4),
            ("thousand".into(), 0.4, 0.7),
            ("and".into(), 0.7, 0.8),
            ("twenty".into(), 0.8, 1.0),
            ("six".into(), 1.0, 1.2),
            ("we".into(), 1.2, 1.4),
            ("launched".into(), 1.4, 1.8),
            ("it".into(), 1.8, 2.0),
        ];
        let words = native_timings(&a.tokens, 0, &ew, 1.0, 0.0, 1.0, 2.0, "native");
        assert_eq!(words.len(), 5);
        assert!((words[1].start - 1.2).abs() < 1e-6);
        assert!((words[1].end - 2.2).abs() < 1e-6);
        assert!((words[2].start - 2.2).abs() < 1e-6);
        assert!((words[4].end - 3.0).abs() < 1e-6);
        assert!(words.iter().all(|w| w.source == "native"));

        // Regression for MEDIUM #12: empty limits must not panic
        let cleaned = enforce_quality(&words, Some(&[]), 0.06);
        assert_eq!(cleaned.len(), 5);
    }

    #[test]
    fn webvtt_preserves_cue_boundaries_and_escapes_only_text() {
        use crate::captions::build_vtt;

        let a = analyze_script("Hello world");
        let words = vec![
            WordTiming { token_idx: 0, text: "नमस्ते, & <world>".into(), start: 0.25, end: 1.0, source: "estimated".into() },
            WordTiming { token_idx: 1, text: "語".repeat(50), start: 2.0, end: 3.0, source: "estimated".into() },
        ];
        let srt = build_srt(&a, &words);
        let vtt = build_vtt(&a, &words);
        assert!(vtt.starts_with("WEBVTT\n\n1\n00:00:00.250 --> 00:00:01.150\nनमस्ते, &amp; &lt;world&gt;\n"));
        assert!(vtt.ends_with(&format!("00:00:03.150\n{}\n", words[1].text)));
        assert!(srt.contains("नमस्ते, & <world>"));
        let times = |s: &str| s.lines().filter(|l| l.contains(" --> ")).map(|l| l.replace(',', ".")).collect::<Vec<_>>();
        assert_eq!(times(&vtt), times(&srt));
    }

    #[test]
    fn test_captions_colors_srt_validation_and_orphans() {
        assert_eq!(parse_hex("#FFE600").unwrap(), (255, 230, 0, 255));
        assert_eq!(ass_style_color("#FFE600").unwrap(), "&H0000E6FF");
        assert_eq!(srt_time(65.432), "00:01:05,432");
        let a = analyze_script("This is a cat.");
        let words = vec![
            WordTiming { token_idx: 0, text: "This".into(), start: 0.2, end: 0.4, source: "estimated".into() },
            WordTiming { token_idx: 1, text: "is".into(), start: 0.4, end: 0.55, source: "estimated".into() },
            WordTiming { token_idx: 2, text: "a".into(), start: 0.55, end: 0.65, source: "estimated".into() },
            WordTiming { token_idx: 3, text: "cat.".into(), start: 0.65, end: 0.9, source: "estimated".into() },
        ];
        let srt = build_srt(&a, &words);
        assert!(srt.contains("This is a cat."));

        // Regression for HIGH #5 & MEDIUM #9: orphan merging + style bounds validation + all built-in presets
        let style = resolve_style("bold-pop", None, Some("")).unwrap();
        let fmt = get_format("reels").unwrap();
        assert_eq!(style.font.id, "montserrat-black"); // Some("") must not clobber font.id
        let caps = build_captions(&words, &a, &style, &fmt, false).unwrap();
        // "CAT." (3 chars) is glued into the first chunk instead of stranded alone
        assert_eq!(caps.chunks.len(), 1);
        for st in crate::captions::list_styles().unwrap() {
            st.validate().unwrap_or_else(|e| panic!("preset {} invalid: {e}", st.id));
        }
        let mut bad_ov = HashMap::new();
        bad_ov.insert("font".into(), serde_json::json!({"size": 0}));
        assert!(resolve_style("bold-pop", Some(&bad_ov), None).is_err());
    }

    #[test]
    fn test_project_and_voice_validation() {
        // Transparent background auto-promotes mp4 -> webm
        let mut proj = ProjectConfig {
            narrareel_version: crate::VERSION.into(),
            script: "Hello world.".into(),
            duration: Default::default(),
            voice: VoiceSelection::default(),
            format: "reels".into(),
            captions: Default::default(),
            background: BackgroundConfig {
                kind: "transparent".into(),
                ..Default::default()
            },
            export: ExportConfig::default(),
        };
        proj.normalize_and_validate().unwrap();
        assert_eq!(proj.export.video, "webm");

        // NaN emotion_strength rejected
        assert!(VoiceSelection::parse("edge:en-US-AvaNeural", 1.0, 0.5, "default", false, None, f64::NAN).is_err());
        // Blank emotion_ref normalized to None without forcing expressive
        let vs = VoiceSelection::parse("edge:en-US-AvaNeural", 1.0, 0.5, "default", false, Some("  ".into()), 0.5).unwrap();
        assert!(vs.emotion_ref.is_none());
        assert!(!vs.expressive);

        // Leading hyphen rejected in voice profile ids
        assert!(profile_dir("-bad").is_err());
        assert!(profile_dir("good-voice-1").is_ok());
    }

    #[test]
    fn test_room_tone_floor_emphasis_wav_and_cache() {
        let tone = make_room_tone(4800, 48_000, -56.0, 42);
        assert_eq!(tone.len(), 4800);
        // Regression for LOW #16: start of room tone must NOT be a flat plateau
        assert!((tone[0] - tone[1]).abs() > 1e-9 || (tone[1] - tone[2]).abs() > 1e-9);

        let floor = estimate_ambient_floor_db(&[&tone], 48_000);
        assert!((-62.0..=-52.0).contains(&floor));

        let clip = vec![0.1_f32; 4800];
        let (joined, spans) = assemble(&[&clip, &clip], &[0.2], 0.1, 0.1, 48_000, true).unwrap();
        assert_eq!(spans.len(), 2);
        assert!(joined.len() > 9600);

        let tokens = vec![Token {
            text: "really".into(),
            norm: "really".into(),
            start_char: 0,
            end_char: 6,
            sentence_idx: 0,
            emphasis: true,
        }];
        let words = vec![WordTiming {
            token_idx: 0,
            text: "really".into(),
            start: 0.02,
            end: 0.08,
            source: "estimated".into(),
        }];
        let boosted = apply_word_emphasis(&clip, &words, &tokens, 48_000, 1.6);
        assert_eq!(boosted.len(), clip.len());
        assert!(boosted[2400] > clip[2400]);
        assert_eq!(tempo_filter(2.5).unwrap(), "atempo=2.000000,atempo=1.250000");

        // Regression for HIGH #6 & #8: truncated WAV must error; SentenceCache validates voice_key
        let tmp = tempfile::tempdir().unwrap();
        let wav_p = tmp.path().join("t.wav");
        write_wav(&wav_p, &clip, 48_000).unwrap();
        let (read_back, sr) = read_wav(&wav_p).unwrap();
        assert_eq!(sr, 48_000);
        assert_eq!(read_back.len(), clip.len());

        let mut raw = fs::read(&wav_p).unwrap();
        raw.truncate(raw.len() - 100);
        assert!(decode_pcm16_wav(&raw).is_err());

        let cache = SentenceCache::new(Some(tmp.path().join("cache")), true);
        let key = SentenceCache::make_key("chatterbox", "1", "vk1", 1.0, None, "Hi", None, "default", false, None, 0.5);
        cache.put(
            &key,
            &CachedClip {
                samples: clip.clone(),
                words: None,
                trim_offset: 0.0,
                native_speed: false,
            },
            "1",
            "vk1",
        );
        assert!(cache.get(&key, "1", "vk1").is_some());
        assert!(cache.get(&key, "1", "vk2").is_none());
        assert!(cache.get(&key, "2", "vk1").is_none());
    }

    #[test]
    fn test_dry_run_clean_does_not_create_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let missing_jobs = tmp.path().join("no_jobs");
        let missing_cache = tmp.path().join("no_cache");
        let removed = clean_jobs(Some(0), 0.0, Some(&missing_jobs), true);
        assert!(removed.is_empty());
        assert!(!missing_jobs.exists());
        let cache = SentenceCache::new(Some(missing_cache.clone()), false);
        assert_eq!(cache.clean(0.0, true), 0);
        assert!(!missing_cache.exists());
        assert_eq!(
            export_name("Hello world today!", "reels", "mp4"),
            "narrareel_hello-world-today_reels.mp4"
        );
        let (cleaned, cues) = strip_director_tags("[whisper] Quietly now.");
        assert_eq!(cleaned, "Quietly now.");
        assert_eq!(cues.len(), 1);
    }
}
