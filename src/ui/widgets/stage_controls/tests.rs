use super::{ratio_label, reduction_fraction, StageUnit};

#[test]
fn the_meter_fills_against_its_full_scale() {
    assert_eq!(reduction_fraction(0.0, -60.0), 0.0);
    assert_eq!(reduction_fraction(30.0, -60.0), 0.5);
    assert_eq!(reduction_fraction(90.0, -60.0), 1.0);
    assert_eq!(reduction_fraction(f32::NAN, -60.0), 0.0);
    assert_eq!(reduction_fraction(12.0, 24.0), 0.5);
    assert_eq!(reduction_fraction(48.0, 24.0), 1.0);
    assert_eq!(
        reduction_fraction(0.5, 0.0),
        0.5,
        "a 0 dB range cannot divide by zero"
    );
}

#[test]
fn values_read_like_the_rest_of_the_ui() {
    assert_eq!(StageUnit::Db.format(-48.0), "−48.0 dB");
    assert_eq!(StageUnit::Db.format(-6.0), "−6.0 dB");
    assert_eq!(StageUnit::Db.format(6.0), "+6.0 dB");
    assert_eq!(StageUnit::Db.format(-0.01), "0.0 dB");
    assert_eq!(StageUnit::Ms.format(0.1), "0.1 ms");
    assert_eq!(StageUnit::Ms.format(1.2), "1.2 ms");
    assert_eq!(StageUnit::Ms.format(120.0), "120 ms");
    assert_eq!(StageUnit::Ratio.format(4.0), "4:1");
    assert_eq!(StageUnit::Ratio.format(2.5), "2.5:1");
    assert_eq!(ratio_label(1.0), "1:1");
}
