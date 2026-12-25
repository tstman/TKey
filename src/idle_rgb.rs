//! Smart AFK / Windows Workstation Lock (`Win + L`) idle RGB dimming controller.
//! Uses `GetLastInputInfo` + `OpenInputDesktop` passively (zero hooks) to dim or turn off keyboard
//! LEDs while locked/idle and immediately restore the active profile's lighting on wake.

use crate::config::profile::Lighting;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdleRgbState {
    pub sleeping: bool,
    pub saved_light: Option<Lighting>,
}

impl IdleRgbState {
    pub fn evaluate(
        &mut self,
        enabled: bool,
        timeout_mins: u16,
        off_mode: bool,
        workstation_locked: bool,
        idle_ms: u32,
        current_light: &Lighting,
    ) -> Option<Lighting> {
        let threshold_ms = (timeout_mins as u64).saturating_mul(60_000);
        let should_sleep = enabled
            && (workstation_locked || (threshold_ms > 0 && (idle_ms as u64) >= threshold_ms));

        if should_sleep && !self.sleeping {
            self.sleeping = true;
            self.saved_light = Some(current_light.clone());
            let mut dim = current_light.clone();
            if off_mode {
                dim.bright = 0;
            } else {
                dim.effect = 3; // Calm breathing at minimal brightness
                dim.speed = 0;
                dim.bright = 1;
            }
            Some(dim)
        } else if !should_sleep && self.sleeping {
            self.sleeping = false;
            self.saved_light.take()
        } else {
            None
        }
    }
}

#[cfg(windows)]
pub fn query_windows_idle_and_lock() -> (bool, u32) {
    use std::ffi::c_void;

    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetLastInputInfo(plii: *mut LastInputInfo) -> i32;
        fn OpenInputDesktop(dw_flags: u32, f_inherit: i32, dw_desired_access: u32) -> *mut c_void;
        fn CloseDesktop(h_desktop: *mut c_void) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount() -> u32;
    }

    unsafe {
        let desk = OpenInputDesktop(0, 0, 0x0001); // DESKTOP_READOBJECTS
        let locked = if desk.is_null() {
            true
        } else {
            CloseDesktop(desk);
            false
        };

        let mut lii = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        let idle_ms = if GetLastInputInfo(&mut lii) != 0 {
            GetTickCount().wrapping_sub(lii.dw_time)
        } else {
            0
        };
        (locked, idle_ms)
    }
}

#[cfg(not(windows))]
pub fn query_windows_idle_and_lock() -> (bool, u32) {
    (false, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_and_lock_dims_and_wakes_back_to_original_lighting() {
        let mut st = IdleRgbState::default();
        let orig = Lighting {
            effect: 6,
            speed: 3,
            bright: 4,
            rainbow: false,
            option: 0,
            rgb: [250, 204, 21],
        };
        // Still active
        assert!(st.evaluate(true, 5, false, false, 1000, &orig).is_none());
        // Win + L locked -> dims cleanly
        let dimmed = st
            .evaluate(true, 5, false, true, 1000, &orig)
            .expect("should dim on lock");
        assert!(st.sleeping);
        assert_eq!(dimmed.bright, 1);

        // User wakes/unlocks -> exact restore
        let restored = st
            .evaluate(true, 5, false, false, 10, &dimmed)
            .expect("should restore on wake");
        assert!(!st.sleeping);
        assert_eq!(restored, orig);
    }
}
