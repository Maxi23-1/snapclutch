//! One running stream of ScreenCaptureKit.

use super::{
    content::Filter,
    system::{describe, moment, Anywhere},
};
use crate::CaptureError;
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr};
use objc2::{
    define_class, msg_send, rc::Retained, runtime::ProtocolObject, AnyThread, DefinedClass,
};
use objc2_core_media::CMSampleBuffer;
use objc2_foundation::{NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCStream, SCStreamConfiguration, SCStreamDelegate, SCStreamOutput, SCStreamOutputType,
};
use std::{sync::mpsc::sync_channel, time::Duration};

/// The window server should answer at once. A hang there must not become a hang here.
const PATIENCE: Duration = Duration::from_secs(10);

/// Settings with the smallest picture and almost none of them, for streams that are about sound.
pub fn smallest() -> Retained<SCStreamConfiguration> {
    unsafe {
        let settings = SCStreamConfiguration::new();
        settings.setWidth(2);
        settings.setHeight(2);
        settings.setMinimumFrameInterval(moment(60_000_000_000));
        settings
    }
}

struct Handlers {
    sample: Box<dyn Fn(&CMSampleBuffer) + Send + Sync>,
    stopped: Box<dyn Fn(CaptureError) + Send + Sync>,
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "SnapclutchStreamOutput"]
    #[ivars = Handlers]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn sample(&self, _: &SCStream, sample: &CMSampleBuffer, _: SCStreamOutputType) {
            (self.ivars().sample)(sample);
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            (self.ivars().stopped)(describe(error));
        }
    }
);

impl Output {
    fn new(handlers: Handlers) -> Retained<Self> {
        let this = Self::alloc().set_ivars(handlers);
        unsafe { msg_send![super(this), init] }
    }
}

/// Dropping it ends the stream. Afterwards nothing arrives any more.
pub struct Stream {
    stream: Anywhere<Retained<SCStream>>,
    _output: Anywhere<Retained<Output>>,
}

impl Stream {
    /// `sample` runs on a thread of the system, never twice at the same time. `stopped` runs when the system
    /// ends the stream by itself.
    pub fn open(
        filter: &Filter,
        config: &SCStreamConfiguration,
        kind: SCStreamOutputType,
        sample: impl Fn(&CMSampleBuffer) + Send + Sync + 'static,
        stopped: impl Fn(CaptureError) + Send + Sync + 'static,
    ) -> Result<Self, CaptureError> {
        let output = Output::new(Handlers {
            sample: Box::new(sample),
            stopped: Box::new(stopped),
        });
        let queue = DispatchQueue::new("snapclutch.capture", DispatchQueueAttr::SERIAL);
        let stream = unsafe {
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter.0,
                config,
                Some(ProtocolObject::from_ref(&*output)),
            );
            let output = ProtocolObject::from_ref(&*output);
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(output, kind, Some(&queue))
                .map_err(|error| describe(&error))?;
            stream
        };
        finish(|block| unsafe { stream.startCaptureWithCompletionHandler(Some(block)) })?;
        Ok(Self {
            stream: Anywhere(stream),
            _output: Anywhere(output),
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // It fails when the stream has already ended, and that is fine.
        let _ =
            finish(|block| unsafe { self.stream.0.stopCaptureWithCompletionHandler(Some(block)) });
    }
}

/// Starts something and waits until it is done.
fn finish(work: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Result<(), CaptureError> {
    let (send, answer) = sync_channel(1);
    let block = RcBlock::new(move |error: *mut NSError| {
        let _ = send.send(unsafe { error.as_ref() }.map(describe));
    });
    work(&block);
    match answer.recv_timeout(PATIENCE) {
        Ok(None) => Ok(()),
        Ok(Some(error)) => Err(error),
        Err(_) => Err(CaptureError::Other(
            "the window server does not answer".into(),
        )),
    }
}
