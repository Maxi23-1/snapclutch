//! The graphics card: shares and memory of each process from Windows' counters, and power from NVIDIA's library.

use crate::results::Card;
use std::{collections::HashMap, ffi::c_void};
use windows::{
    core::{s, w, Error, Result, PCSTR, PCWSTR},
    Win32::System::{
        LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
        Performance::*,
    },
};

/// Shares of the parts of the card between two calls of [`Counters::collect`].
pub struct Counters {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
}

/// Process, part of the card and percent.
pub type Shares = Vec<(u32, String, f64)>;

fn check(status: u32) -> Result<()> {
    match status {
        0 => Ok(()),
        status => Err(Error::from_hresult(windows::core::HRESULT(status as i32))),
    }
}

/// The process in a name such as `pid_1234_luid_0x0_0x1_phys_0_eng_3_engtype_VideoEncode`.
fn process_of(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("pid_")?;
    rest.split('_').next()?.parse().ok()
}

impl Counters {
    pub fn new() -> Result<Self> {
        let mut query = PDH_HQUERY::default();
        let (mut engines, mut memory) = (PDH_HCOUNTER::default(), PDH_HCOUNTER::default());
        unsafe {
            check(PdhOpenQueryW(None, 0, &mut query))?;
            // The English names work in every language of Windows.
            let path = w!(r"\GPU Engine(*)\Utilization Percentage");
            check(PdhAddEnglishCounterW(query, path, 0, &mut engines))?;
            let path = w!(r"\GPU Process Memory(*)\Dedicated Usage");
            check(PdhAddEnglishCounterW(query, path, 0, &mut memory))?;
        }
        Ok(Self {
            query,
            engines,
            memory,
        })
    }

    pub fn collect(&self) -> Result<()> {
        unsafe { check(PdhCollectQueryData(self.query)) }
    }

    fn values(&self, counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        let (mut size, mut count) = (0, 0);
        unsafe {
            let format = PDH_FMT_DOUBLE;
            PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, None);
            // The names are stored behind the items.
            let mut room = vec![0u64; size as usize / 8 + 1];
            let items = room.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let found =
                PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, Some(items));
            if found != 0 {
                return Vec::new();
            }
            let items = std::slice::from_raw_parts(items, count as usize);
            let usable = items.iter().filter(|item| item.FmtValue.CStatus <= 1);
            let read = |item: &PDH_FMT_COUNTERVALUE_ITEM_W| {
                let name = PCWSTR(item.szName.0).to_string().unwrap_or_default();
                (name, item.FmtValue.Anonymous.doubleValue)
            };
            usable.map(read).collect()
        }
    }

    pub fn shares(&self) -> Shares {
        let split = |(name, value): (String, f64)| {
            let (_, part) = name.split_once("engtype_")?;
            Some((process_of(&name)?, part.to_owned(), value))
        };
        let values = self.values(self.engines).into_iter();
        values
            .filter(|(_, value)| *value > 0.0)
            .filter_map(split)
            .collect()
    }

    /// Bytes on the card.
    pub fn memory(&self) -> HashMap<u32, f64> {
        let mut sums = HashMap::new();
        for (name, value) in self.values(self.memory) {
            if let Some(process) = process_of(&name) {
                *sums.entry(process).or_default() += value;
            }
        }
        sums
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

type Handle = *mut c_void;

/// NVIDIA's management library, which comes with the driver. Other cards go without the numbers in it.
pub struct Nvidia {
    device: Handle,
    energy: unsafe extern "C" fn(Handle, *mut u64) -> i32,
    power: unsafe extern "C" fn(Handle, *mut u32) -> i32,
    clock: unsafe extern "C" fn(Handle, u32, *mut u32) -> i32,
    temperature: unsafe extern "C" fn(Handle, u32, *mut u32) -> i32,
    reasons: unsafe extern "C" fn(Handle, *mut u64) -> i32,
}

/// Slowed by the hardware itself, by heat or by the power supply. The usual power limit is not in it, because a
/// card at full load is always at that.
const THROTTLED: u64 = 0x8 | 0x20 | 0x40 | 0x80;

impl Nvidia {
    // The types are written down once, in the fields.
    #[allow(clippy::missing_transmute_annotations)]
    pub fn new() -> Option<Self> {
        unsafe {
            let library =
                LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let find = |name: PCSTR| GetProcAddress(library, name);
            // The types are those of `nvml.h`.
            macro_rules! function {
                ($name:literal) => {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(find(s!($name))?)
                };
            }
            let begin: unsafe extern "C" fn() -> i32 = function!("nvmlInit_v2");
            let first: unsafe extern "C" fn(u32, *mut Handle) -> i32 =
                function!("nvmlDeviceGetHandleByIndex_v2");
            let mut device = std::ptr::null_mut();
            if begin() != 0 || first(0, &mut device) != 0 {
                return None;
            }
            Some(Self {
                device,
                energy: function!("nvmlDeviceGetTotalEnergyConsumption"),
                power: function!("nvmlDeviceGetPowerUsage"),
                clock: function!("nvmlDeviceGetClockInfo"),
                temperature: function!("nvmlDeviceGetTemperature"),
                reasons: function!("nvmlDeviceGetCurrentClocksThrottleReasons"),
            })
        }
    }

    /// Millijoules since the driver was loaded.
    pub fn energy(&self) -> Option<u64> {
        let mut value = 0;
        (unsafe { (self.energy)(self.device, &mut value) } == 0).then_some(value)
    }

    /// `joules` were used in the last `seconds`. Without them, the power is the one right now.
    pub fn look(&self, joules: Option<f64>, seconds: f64) -> Card {
        let (mut power, mut clock, mut temperature, mut reasons) = (0, 0, 0, 0);
        unsafe {
            (self.power)(self.device, &mut power);
            (self.clock)(self.device, 0, &mut clock);
            (self.temperature)(self.device, 0, &mut temperature);
            (self.reasons)(self.device, &mut reasons);
        }
        Card {
            watts: joules.map_or(f64::from(power) / 1000.0, |joules| joules / seconds),
            clock_mhz: clock,
            temperature,
            throttled: reasons & THROTTLED != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_are_found_in_names() {
        let name = "pid_1234_luid_0x00000000_0x0000F5D3_phys_0_eng_3_engtype_VideoEncode";
        assert_eq!(process_of(name), Some(1234));
        assert_eq!(process_of("luid_0x0"), None);
    }
}
