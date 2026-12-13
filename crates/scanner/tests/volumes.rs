//! Read-only checks against the real system.

use spacewise_scanner::strategy::{SystemProbe, select_strategy};
use spacewise_scanner::volumes::{VolumeClass, enumerate};

#[test]
fn enumerates_lettered_drives_c_first_with_capacity() {
    let vols = enumerate();
    assert!(!vols.is_empty(), "no drives found");
    assert_eq!(vols[0].letter, 'C');
    let rest: Vec<char> = vols[1..].iter().map(|v| v.letter).collect();
    let mut sorted = rest.clone();
    sorted.sort();
    assert_eq!(rest, sorted);
    for v in &vols {
        assert!(v.total_bytes > 0 && v.free_bytes <= v.total_bytes);
        assert_eq!(v.root, format!("{}:\\", v.letter));
        assert!(matches!(
            v.class,
            VolumeClass::Fixed | VolumeClass::Removable | VolumeClass::Network
        ));
    }
}

#[test]
fn strategy_query_on_system_drive_does_not_panic() {
    let _ = select_strategy(&SystemProbe, 'C');
}

#[test]
fn print_detected_drives() {
    for v in enumerate() {
        let strategy = select_strategy(&SystemProbe, v.letter);
        println!("{} {:?} {:?}", v.letter, v.class, strategy);
    }
}
