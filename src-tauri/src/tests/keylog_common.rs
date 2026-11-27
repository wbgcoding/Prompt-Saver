use crate::keylog::*;

pub(super) fn make_raw_key(t_ms: u64) -> RawKey {
    RawKey {
        vk: 0x41,
        scan: 0,
        extended: false,
        down: true,
        t_ms,
        injected: false,
        ctrl: false,
        alt: false,
        win: false,
        forced_gap: false,
    }
}
