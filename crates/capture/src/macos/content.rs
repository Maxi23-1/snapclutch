//! What can be recorded: displays, windows and programs.

use super::{
    plan::program_name,
    system::{describe, Anywhere},
};
use crate::{size::Rect, CaptureError};
use block2::RcBlock;
use objc2::{rc::Retained, AnyThread};
use objc2_core_foundation::{CFDictionary, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    kCGWindowBounds, CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode,
    CGMainDisplayID, CGPreflightScreenCaptureAccess, CGRectMakeWithDictionaryRepresentation,
    CGRequestScreenCaptureAccess, CGWindowListCopyWindowInfo, CGWindowListOption,
};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCRunningApplication, SCShareableContent, SCWindow,
};
use snapclutch_core::Target;
use std::{sync::mpsc::sync_channel, time::Duration};

/// The system asks the user the first time. An answer only counts after the program was started again.
pub fn ask_for_permission() -> Result<(), CaptureError> {
    if CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() {
        return Ok(());
    }
    Err(CaptureError::NotAllowed("screen".into()))
}

pub struct Content(Retained<SCShareableContent>);

impl Content {
    /// Asks the window server, which takes some milliseconds.
    pub fn now() -> Result<Self, CaptureError> {
        // A program without a window has no connection to the window server until it asks something. Without one
        // ScreenCaptureKit ends the whole program.
        CGMainDisplayID();
        let (send, answer) = sync_channel(1);
        let block = RcBlock::new(
            move |content: *mut SCShareableContent, error: *mut NSError| {
                let content = unsafe { Retained::retain(content) }.map(Anywhere);
                let answer = content.ok_or_else(|| match unsafe { error.as_ref() } {
                    Some(error) => describe(error),
                    None => {
                        CaptureError::Other("the system does not say what is on the screen".into())
                    }
                });
                let _ = send.send(answer);
            },
        );
        unsafe {
            SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
                true, false, &block,
            );
        }
        let answer = answer.recv_timeout(Duration::from_secs(10));
        let answer =
            answer.map_err(|_| CaptureError::Other("the window server does not answer".into()))?;
        Ok(Self(answer?.0))
    }

    fn display(&self, id: CGDirectDisplayID) -> Option<Retained<SCDisplay>> {
        let displays = unsafe { self.0.displays() };
        displays
            .iter()
            .find(|display| unsafe { display.displayID() } == id)
    }

    fn any_display(&self) -> Result<Retained<SCDisplay>, CaptureError> {
        let main = self.display(CGMainDisplayID());
        main.or_else(|| unsafe { self.0.displays() }.firstObject())
            .ok_or(CaptureError::TargetGone)
    }

    /// The programs that belong to these processes.
    fn programs(
        &self,
        is_wanted: impl Fn(&SCRunningApplication) -> bool,
    ) -> Vec<Retained<SCRunningApplication>> {
        unsafe { self.0.applications() }
            .iter()
            .filter(|program| is_wanted(program))
            .collect()
    }

    pub fn program(&self, process: u32) -> Vec<Retained<SCRunningApplication>> {
        self.programs(|program| unsafe { program.processID() } as u32 == process)
    }

    /// `name` can be what people see, the bundle's identifier or a file name.
    pub fn program_called(&self, name: &str) -> Vec<Retained<SCRunningApplication>> {
        let name = program_name(name);
        self.programs(|program| {
            let (own, bundle) = unsafe { (program.applicationName(), program.bundleIdentifier()) };
            own.to_string().eq_ignore_ascii_case(name)
                || bundle.to_string().eq_ignore_ascii_case(name)
        })
    }

    /// Only the sound of these programs.
    pub fn sound_of(
        &self,
        programs: &[Retained<SCRunningApplication>],
    ) -> Result<Filter, CaptureError> {
        let display = self.any_display()?;
        let filter = unsafe {
            SCContentFilter::initWithDisplay_includingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::from_retained_slice(programs),
                &NSArray::new(),
            )
        };
        Ok(Anywhere(filter))
    }

    /// The sound of everything else.
    pub fn sound_without(
        &self,
        programs: &[Retained<SCRunningApplication>],
    ) -> Result<Filter, CaptureError> {
        let display = self.any_display()?;
        let filter = unsafe {
            SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::from_retained_slice(programs),
                &NSArray::new(),
            )
        };
        Ok(Anywhere(filter))
    }

    pub fn find(&self, target: &Target) -> Result<Found, CaptureError> {
        match target {
            Target::PrimaryMonitor => self.of_display(self.any_display()?, &[]),
            Target::Monitor { id } => {
                let display = id.parse().ok().and_then(|id| self.display(id));
                self.of_display(display.ok_or(CaptureError::TargetGone)?, &[])
            }
            Target::Region {
                monitor,
                x,
                y,
                width,
                height,
            } => {
                let display = monitor.parse().ok().and_then(|id| self.display(id));
                let display = display.ok_or(CaptureError::TargetGone)?;
                let points = unsafe { display.width() }.max(1) as f64;
                let mut found = self.of_display(display, &self.own_marks())?;
                let part = Rect::part(*x, *y, *width, *height, found.size)
                    .ok_or(CaptureError::TargetGone)?;
                let scale = points / found.size.0 as f64;
                found.size = (part.width(), part.height());
                found.part = Some(CGRect {
                    origin: CGPoint {
                        x: part.left as f64 * scale,
                        y: part.top as f64 * scale,
                    },
                    size: CGSize {
                        width: part.width() as f64 * scale,
                        height: part.height() as f64 * scale,
                    },
                });
                Ok(found)
            }
            Target::Window { window, process } => {
                let window = self
                    .window(*window as u32, *process)
                    .ok_or(CaptureError::TargetGone)?;
                let filter = unsafe {
                    SCContentFilter::initWithDesktopIndependentWindow(
                        SCContentFilter::alloc(),
                        &window,
                    )
                };
                let id = unsafe { window.windowID() };
                let size = window_size(id).ok_or(CaptureError::TargetGone)?;
                Ok(Found {
                    filter: Anywhere(filter),
                    size,
                    part: None,
                    window: Some(id),
                })
            }
        }
    }

    /// Our own windows above all others, such as the frame around what is recorded. Since macOS 15 windows that
    /// do not want to be captured are captured all the same.
    fn own_marks(&self) -> Vec<Retained<SCWindow>> {
        let is_mark = |window: &Retained<SCWindow>| {
            let owner = unsafe { window.owningApplication() };
            owner.is_some_and(|owner| unsafe { owner.processID() } as u32 == std::process::id())
                && unsafe { window.windowLayer() } != 0
        };
        unsafe { self.0.windows() }.iter().filter(is_mark).collect()
    }

    fn of_display(
        &self,
        display: Retained<SCDisplay>,
        without: &[Retained<SCWindow>],
    ) -> Result<Found, CaptureError> {
        let filter = unsafe {
            SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::from_retained_slice(without),
            )
        };
        Ok(Found {
            filter: Anywhere(filter),
            size: display_size(unsafe { display.displayID() }).ok_or(CaptureError::TargetGone)?,
            part: None,
            window: None,
        })
    }

    /// The window with this number, or the largest one of the process.
    fn window(&self, id: u32, process: u32) -> Option<Retained<SCWindow>> {
        let windows = unsafe { self.0.windows() };
        if id != 0 {
            if let Some(window) = windows
                .iter()
                .find(|window| unsafe { window.windowID() } == id)
            {
                return Some(window);
            }
        }
        let area = |window: &Retained<SCWindow>| {
            let size = unsafe { window.frame() }.size;
            (size.width * size.height) as u64
        };
        windows
            .iter()
            .filter(|window| {
                let owner = unsafe { window.owningApplication() };
                // Other layers hold menus and the marks of the window server.
                owner.is_some_and(|owner| unsafe { owner.processID() } as u32 == process)
                    && unsafe { window.windowLayer() } == 0
            })
            .max_by_key(|window| (unsafe { window.isOnScreen() }, area(window)))
            .filter(|window| area(window) > 100 * 100)
    }
}

pub type Filter = Anywhere<Retained<SCContentFilter>>;

pub struct Found {
    pub filter: Filter,
    /// In pixels, not in points.
    pub size: (u32, u32),
    /// The part of the display that is wanted, in points.
    pub part: Option<CGRect>,
    pub window: Option<u32>,
}

pub fn display_size(id: CGDirectDisplayID) -> Option<(u32, u32)> {
    let mode = CGDisplayCopyDisplayMode(id)?;
    let mode = Some(&*mode);
    let size = (
        CGDisplayMode::pixel_width(mode) as u32,
        CGDisplayMode::pixel_height(mode) as u32,
    );
    (size.0 > 0 && size.1 > 0).then_some(size)
}

fn window_frame(id: u32) -> Option<CGRect> {
    let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, id)?;
    let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    let frame = list.get(0)?.get(unsafe { kCGWindowBounds })?;
    let mut found = CGRect::default();
    let is_right = unsafe {
        CGRectMakeWithDictionaryRepresentation(frame.downcast_ref::<CFDictionary>(), &mut found)
    };
    is_right.then_some(found)
}

/// In pixels of the display that the window is on. `None` when it is gone.
pub fn window_size(id: u32) -> Option<(u32, u32)> {
    let frame = window_frame(id)?;
    let middle = CGPoint {
        x: frame.origin.x + frame.size.width / 2.0,
        y: frame.origin.y + frame.size.height / 2.0,
    };
    let holds = |display: &CGDirectDisplayID| {
        let bounds = CGDisplayBounds(*display);
        (bounds.origin.x..bounds.origin.x + bounds.size.width).contains(&middle.x)
            && (bounds.origin.y..bounds.origin.y + bounds.size.height).contains(&middle.y)
    };
    let display = displays()
        .into_iter()
        .find(holds)
        .unwrap_or(CGMainDisplayID());
    let points = CGDisplayBounds(display).size.width.max(1.0);
    let scale = display_size(display)?.0 as f64 / points;
    Some((
        (frame.size.width * scale) as u32,
        (frame.size.height * scale) as u32,
    ))
}

pub fn displays() -> Vec<CGDirectDisplayID> {
    let mut found = [0; 16];
    let mut count = 0;
    unsafe { objc2_core_graphics::CGGetActiveDisplayList(16, found.as_mut_ptr(), &mut count) };
    found[..count as usize].to_vec()
}
