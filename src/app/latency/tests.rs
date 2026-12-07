use super::{
    civil_from_days, output_mode_key, utc_stamp, LatencyConditions, LoopbackKind, MeasuredLatency,
    StaleReason,
};
use rigwerk_audio::{EngineState, OutputMode};

fn measurement() -> MeasuredLatency {
    MeasuredLatency {
        latency_ms: 21.5,
        samples: 1_032,
        input_id: "asio:focusrite".to_owned(),
        input_name: "Focusrite USB".to_owned(),
        output_id: "wasapi:{speakers}".to_owned(),
        output_name: "Speakers".to_owned(),
        input_rate: 48_000,
        output_rate: 48_000,
        input_buffer: 128,
        output_step: 128,
        output_mode: "real-style".to_owned(),
        measured_at: 1_700_000_000,
        confidence: 0.94,
        loopback: LoopbackKind::Cable,
    }
}

fn conditions() -> LatencyConditions {
    LatencyConditions {
        input_id: "asio:focusrite".to_owned(),
        input_name: "Focusrite USB".to_owned(),
        output_id: "wasapi:{speakers}".to_owned(),
        output_name: "Speakers".to_owned(),
        input_rate: 48_000,
        output_rate: 48_000,
        input_buffer: 128,
        output_step: 128,
        output_mode: "real-style".to_owned(),
    }
}

#[test]
fn a_measurement_matches_the_conditions_it_was_made_under() {
    assert_eq!(measurement().stale_reason(&conditions()), None);
}

#[test]
fn every_changed_condition_marks_the_measurement_stale() {
    let cases: [(&str, LatencyConditions, &str); 7] = [
        (
            "input",
            LatencyConditions {
                input_id: "hw:Mic".to_owned(),
                input_name: "Mic".to_owned(),
                ..conditions()
            },
            "input changed to Mic",
        ),
        (
            "output",
            LatencyConditions {
                output_id: "default-out".to_owned(),
                output_name: "Headphones".to_owned(),
                ..conditions()
            },
            "output changed to Headphones",
        ),
        (
            "input rate",
            LatencyConditions {
                input_rate: 44_100,
                ..conditions()
            },
            "input rate changed from 48 kHz to 44.1 kHz",
        ),
        (
            "output rate",
            LatencyConditions {
                output_rate: 44_100,
                ..conditions()
            },
            "output rate changed from 48 kHz to 44.1 kHz",
        ),
        (
            "input buffer",
            LatencyConditions {
                input_buffer: 64,
                ..conditions()
            },
            "input buffer changed from 128 to 64 frames",
        ),
        (
            "output buffer",
            LatencyConditions {
                output_step: 256,
                ..conditions()
            },
            "output buffer changed from 128 to 256 frames",
        ),
        (
            "mode",
            LatencyConditions {
                output_mode: "shared".to_owned(),
                ..conditions()
            },
            "output mode changed from Shared, smallest buffer to Shared",
        ),
    ];
    for (what, now, expected) in cases {
        let reason = measurement()
            .stale_reason(&now)
            .unwrap_or_else(|| panic!("{what} did not mark the measurement stale"));
        assert!(
            reason.word().contains(expected),
            "{what}: expected {expected:?}, got {reason:?}"
        );
    }
}

#[test]
fn a_renamed_device_keeps_its_measurement() {
    let renamed = LatencyConditions {
        input_name: "Focusrite (renamed)".to_owned(),
        output_name: "Speakers 2".to_owned(),
        ..conditions()
    };
    assert_eq!(measurement().stale_reason(&renamed), None);
}

#[test]
fn an_impossible_measurement_is_dropped() {
    assert!(measurement().sanitized().is_some());
    for broken in [
        MeasuredLatency {
            latency_ms: f32::NAN,
            ..measurement()
        },
        MeasuredLatency {
            latency_ms: -1.0,
            ..measurement()
        },
        MeasuredLatency {
            latency_ms: 0.0,
            ..measurement()
        },
        MeasuredLatency {
            samples: 0,
            ..measurement()
        },
        MeasuredLatency {
            input_rate: 0,
            ..measurement()
        },
        MeasuredLatency {
            output_id: String::new(),
            ..measurement()
        },
    ] {
        assert_eq!(broken.sanitized(), None);
    }
}

#[test]
fn sanitizing_clamps_the_confidence() {
    let measured = MeasuredLatency {
        confidence: 2.5,
        ..measurement()
    }
    .sanitized()
    .expect("a plausible measurement");
    assert_eq!(measured.confidence, 1.0);
}

#[test]
fn the_summary_says_measured_and_names_the_stale_reason() {
    let text = measurement().summary_word(Some(&StaleReason::OutputRate {
        from: 48_000,
        to: 44_100,
    }));
    assert!(text.contains("22 ms"));
    assert!(text.contains("1032 smp"));
    assert!(
        text.contains("Output Speakers → cable → Input Focusrite USB"),
        "{text}"
    );
    assert!(text.contains("48 kHz"));
    assert!(text.contains("Shared, smallest buffer"), "{text}");
    assert!(!text.contains("real-style"), "{text}");
    assert!(text.contains("2023-11-14 22:13 UTC"));
    assert!(text.contains("stale: the output rate changed"));
}

#[test]
fn the_ui_line_reads_the_same_as_the_report_in_english() {
    let stale = StaleReason::OutputRate {
        from: 48_000,
        to: 44_100,
    };
    assert_eq!(
        measurement().summary_text(Some(&stale)),
        measurement().summary_word(Some(&stale))
    );
}

#[test]
fn an_unknown_stored_mode_reads_unknown_not_the_raw_token() {
    let text = MeasuredLatency {
        output_mode: "hand-edited".to_owned(),
        ..measurement()
    }
    .summary_word(None);
    assert!(text.contains("unknown"), "{text}");
    assert!(!text.contains("hand-edited"), "{text}");
}

#[test]
fn every_output_mode_keeps_its_stored_key() {
    // Saved measurements hold these strings: a renamed label must not
    // change one, or every stored measurement would read stale.
    let cases = [
        (OutputMode::Standard, "standard"),
        (OutputMode::LowLatency, "low-latency"),
        (OutputMode::Shared, "shared"),
        (OutputMode::RealStyle, "real-style"),
        (OutputMode::Exclusive, "exclusive"),
        (OutputMode::Asio, "asio"),
    ];
    for (mode, key) in cases {
        assert_eq!(output_mode_key(mode), key, "{mode:?}");
    }
}

#[test]
fn the_opened_mode_is_the_comparison_key() {
    let mut app = crate::app::blank_app();
    app.low_latency_output = true;
    app.wasapi_output_mode = rigwerk_audio::WasapiOutputMode::Exclusive;
    let requested = if cfg!(target_os = "windows") {
        "exclusive"
    } else {
        "low-latency"
    };
    // Stopped: the settings' request, whatever an old snapshot says.
    app.snapshot.opened_output_mode = Some(OutputMode::Shared);
    assert_eq!(app.output_mode_key(), requested);
    // Running: what the driver opened, so a refused attempt is the
    // fallback that runs, not the request.
    app.engine.state = EngineState::Running;
    assert_eq!(app.output_mode(), OutputMode::Shared);
    assert_eq!(app.output_mode_key(), "shared");
    app.snapshot.opened_output_mode = Some(OutputMode::Standard);
    assert_eq!(app.latency_conditions().output_mode, "standard");
    // Running, before the output has published: still the request.
    app.snapshot.opened_output_mode = None;
    assert_eq!(app.output_mode_key(), requested);
}

#[test]
fn unix_seconds_read_as_utc_dates() {
    assert_eq!(utc_stamp(0), "1970-01-01 00:00 UTC");
    assert_eq!(utc_stamp(1_700_000_000), "2023-11-14 22:13 UTC");
    // A leap day.
    assert_eq!(utc_stamp(951_782_400), "2000-02-29 00:00 UTC");
    assert_eq!(civil_from_days(0), (1970, 1, 1));
}
