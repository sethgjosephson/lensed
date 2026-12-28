// lensed_gpu_log hands the GPU log lines of the process out once, and makes no GPU device.

use lensed_ffi::*;

#[test]
fn the_gpu_log_lines_are_taken_once() {
    let dir = std::env::temp_dir().join(format!("lensed-gpu-log-{}", std::process::id()));
    // SAFETY: the only test of this file, before anything reads the variable.
    unsafe { std::env::set_var(lensed_session::steps::LOG_DIR_VAR, &dir) };
    let steps = lensed_session::steps::process();
    steps.note("first");
    steps.note("second");
    let mut len = 0usize;
    let mut buf = [0u8; 32];
    unsafe {
        assert_eq!(lensed_gpu_log(std::ptr::null_mut(), 0, &mut len), LENSED_OK);
        assert_eq!(len, 12);
        assert_eq!(lensed_gpu_log(buf.as_mut_ptr() as *mut _, 12, &mut len), LENSED_BUFFER_TOO_SMALL);
        assert_eq!(lensed_gpu_log(buf.as_mut_ptr() as *mut _, 32, &mut len), LENSED_OK);
        assert_eq!(&buf[..=len], b"first\nsecond\0");
        assert_eq!(lensed_gpu_log(buf.as_mut_ptr() as *mut _, 32, &mut len), LENSED_OK);
        assert_eq!((len, buf[0]), (0, 0));
    }
    let log = std::fs::read_to_string(dir.join("gpu.log")).unwrap();
    assert!(log.lines().count() == 2 && log.contains(": second"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}
