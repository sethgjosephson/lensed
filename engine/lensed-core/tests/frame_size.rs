// The sensor a frame sets (frame_size, docs/schema/sensor.md, Frame): a landscape frame keeps the sensor width, and with sensor.turn absent or true a portrait frame turns the sensor of a spherical lens.

use lensed_core::sensor::{frame_size, plate_sensor_height};

#[test]
fn a_landscape_frame_keeps_the_width_and_the_height_of_before() {
    for (cols, rows) in [(1920.0, 1080.0), (1920.0, 1280.0), (4096.0, 1716.0), (1000.0, 1000.0)] {
        for desqueezed in [false, true] {
            let before = plate_sensor_height(36.0, cols, rows, 1.0, desqueezed);
            for turn in [None, Some(true), Some(false)] {
                assert_eq!(frame_size(36.0, 24.0, 1920.0, 1280.0, turn, 1.0, desqueezed, cols, rows), [36.0, before]);
            }
            // A sensor a version without sensor.turn wrote on a portrait frame keeps its width on a landscape frame too.
            assert_eq!(frame_size(36.0, 54.0, 4000.0, 6000.0, None, 1.0, desqueezed, cols, rows), [36.0, before]);
        }
    }
    // An anamorphic lens keeps the width on any frame.
    assert_eq!(frame_size(21.3, 17.82, 1920.0, 1606.0, None, 2.0, true, 1920.0, 1080.0), [21.3, plate_sensor_height(21.3, 1920.0, 1080.0, 2.0, true)]);
    assert_eq!(frame_size(21.3, 17.82, 1920.0, 1606.0, None, 2.0, true, 1080.0, 1920.0), [21.3, plate_sensor_height(21.3, 1080.0, 1920.0, 2.0, true)]);
}

#[test]
fn a_portrait_frame_turns_the_sensor_and_turns_it_back() {
    // A 36 by 24 mm sensor on a 2:3 portrait frame is the camera on its side: 24 wide, 36 high.
    let turned = frame_size(36.0, 24.0, 1920.0, 1280.0, None, 1.0, true, 4000.0, 6000.0);
    assert_eq!(turned, [24.0, 36.0]);
    assert_eq!(frame_size(36.0, 24.0, 1920.0, 1280.0, Some(true), 1.0, true, 4000.0, 6000.0), turned);
    // From the sensor written turned on its portrait frame (sensor.turn true), a landscape frame takes the long side back as the width.
    assert_eq!(frame_size(turned[0], turned[1], 4000.0, 6000.0, Some(true), 1.0, true, 6000.0, 4000.0), [36.0, 24.0]);
    assert_eq!(frame_size(turned[0], turned[1], 4000.0, 6000.0, Some(true), 1.0, true, 1920.0, 1080.0), [36.0, 36.0 * 1080.0 / 1920.0]);
    // A portrait frame of another aspect keeps the long side along the frame's long side.
    assert_eq!(frame_size(36.0, 24.0, 1920.0, 1280.0, None, 1.0, true, 1080.0, 1920.0), [36.0 * 1080.0 / 1920.0, 36.0]);
    // A sensor a version without sensor.turn wrote on a portrait frame (36 by 54 mm) turns from its width.
    assert_eq!(frame_size(36.0, 54.0, 4000.0, 6000.0, None, 1.0, true, 4000.0, 6000.0), [24.0, 36.0]);
    // With sensor.turn false the width is the horizontal side as set.
    assert_eq!(frame_size(36.0, 24.0, 1920.0, 1280.0, Some(false), 1.0, true, 4000.0, 6000.0), [36.0, 54.0]);
}
