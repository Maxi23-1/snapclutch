//! The date and time that a person sees on their clock.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Clock {
    #[cfg(windows)]
    pub fn now() -> Self {
        let mut now = unsafe { std::mem::zeroed() };
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut now) };
        Self {
            year: now.wYear.into(),
            month: now.wMonth.into(),
            day: now.wDay.into(),
            hour: now.wHour.into(),
            minute: now.wMinute.into(),
            second: now.wSecond.into(),
        }
    }

    #[cfg(not(windows))]
    pub fn now() -> Self {
        let mut now: libc::tm = unsafe { std::mem::zeroed() };
        unsafe {
            let seconds = libc::time(std::ptr::null_mut());
            libc::localtime_r(&seconds, &mut now);
        }
        Self {
            year: (now.tm_year + 1900) as u32,
            month: (now.tm_mon + 1) as u32,
            day: now.tm_mday as u32,
            hour: now.tm_hour as u32,
            minute: now.tm_min as u32,
            second: now.tm_sec as u32,
        }
    }

    pub fn date(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// With dashes, because no file system takes colons everywhere.
    pub fn time(self) -> String {
        format!("{:02}-{:02}-{:02}", self.hour, self.minute, self.second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_makes_sense() {
        let now = Clock::now();
        assert!(now.year >= 2026 && (1..=12).contains(&now.month) && now.hour < 24);
        let early = Clock {
            year: 2027,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        };
        assert_eq!(
            (early.date().as_str(), early.time().as_str()),
            ("2027-01-02", "03-04-05")
        );
    }
}
