//! The recogniser that comes with Windows (SAPI). It runs in this process and without a network, with a
//! grammar that holds nothing but the user's phrases.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc,
    },
    time::Duration,
};
use windows::{
    core::{Interface, Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        Media::Speech::{
            IEnumSpObjectTokens, ISpObjectToken, ISpObjectTokenCategory, ISpRecoContext,
            ISpRecoGrammar, ISpRecoResult, ISpRecognizer, SPRAF_Active, SPRAF_Dynamic,
            SPRAF_TopLevel, SpInprocRecognizer, SpObjectTokenCategory, SPEI_RECOGNITION, SPEVENT,
            SPPHRASE, SPRS_ACTIVE, SPSTATEHANDLE, SPWT_LEXICAL,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
            },
            Threading::WaitForSingleObject,
        },
    },
};

const MICROPHONES: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\AudioInput";
const RECOGNIZERS: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Recognizers";
/// How soon it notices that nobody wants it any more.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// Listens until it is dropped.
pub struct Listener {
    stop: Arc<AtomicBool>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

impl Listener {
    /// `heard` gets the place of the phrase in the list.
    pub fn start(
        phrases: Vec<String>,
        confidence: f32,
        device: Option<String>,
        heard: Box<dyn Fn(usize) + Send>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        crate::util::aside("voice", move || {
            let result = with_com(|| unsafe {
                let input = microphone(device.as_deref())?;
                let recognizer = Recognizer::new(&input, &phrases)?;
                while !stopped.load(SeqCst) {
                    for (phrase, sure) in recognizer.next(LOOK_EVERY)? {
                        if sure >= confidence {
                            heard(phrase);
                        }
                    }
                }
                Ok(())
            });
            if let Err(error) = result {
                eprintln!("voice: {error}");
            }
        });
        Self { stop }
    }
}

fn with_com<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = work();
        CoUninitialize();
        result
    }
}

/// Whether any language with a recogniser is installed.
pub fn is_supported() -> bool {
    use std::sync::OnceLock;
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        // The list has to be gone before COM is.
        let count = || with_com(|| unsafe { tokens(RECOGNIZERS) }.map(|all| all.len()));
        let find = move || count().is_ok_and(|count| count > 0);
        // Commands run on threads that may have their own idea of COM.
        std::thread::spawn(find).join().unwrap_or(false)
    })
}

unsafe fn tokens(category: &str) -> Result<Vec<ISpObjectToken>> {
    let list: ISpObjectTokenCategory =
        CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
    list.SetId(&HSTRING::from(category), false)?;
    let all: IEnumSpObjectTokens = list.EnumTokens(PCWSTR::null(), PCWSTR::null())?;
    let mut found = Vec::new();
    loop {
        let mut token = None;
        let mut count = 0;
        all.Next(1, &mut token, Some(&mut count))?;
        match token {
            Some(token) if count == 1 => found.push(token),
            _ => return Ok(found),
        }
    }
}

unsafe fn default_token(category: &str) -> Result<ISpObjectToken> {
    let list: ISpObjectTokenCategory =
        CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
    list.SetId(&HSTRING::from(category), false)?;
    let id = Text(list.GetDefaultTokenId()?);
    tokens(category)?
        .into_iter()
        .find(|token| token.GetId().is_ok_and(|own| Text(own).get() == id.get()))
        .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::ERROR_NOT_FOUND))
}

/// Text that Windows has allocated for us.
struct Text(PWSTR);

impl Text {
    fn get(&self) -> String {
        unsafe { self.0.to_string() }.unwrap_or_default()
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 .0.cast())) };
    }
}

/// The microphone with this id, or the one that the system uses.
unsafe fn microphone(device: Option<&str>) -> Result<ISpObjectToken> {
    if let Some(device) = device {
        for token in tokens(MICROPHONES)? {
            // The token carries the same id as the audio system in its name or its values.
            let id = token.GetId().map(Text)?.get();
            let own = token.GetStringValue(&HSTRING::from("DeviceId"));
            let own = own.map(Text).map(|own| own.get()).unwrap_or_default();
            if id.contains(device) || own.contains(device) {
                return Ok(token);
            }
        }
    }
    default_token(MICROPHONES)
}

struct Recognizer {
    context: ISpRecoContext,
    /// These only have to stay alive.
    _grammar: ISpRecoGrammar,
    _recognizer: ISpRecognizer,
    event: HANDLE,
}

impl Recognizer {
    /// `input` is a token of a microphone, or a stream.
    unsafe fn new(input: &impl Interface, phrases: &[String]) -> Result<Self> {
        let recognizer: ISpRecognizer =
            CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_INPROC_SERVER)?;
        recognizer.SetRecognizer(&default_token(RECOGNIZERS)?)?;
        recognizer.SetInput(&input.cast::<windows::core::IUnknown>()?, true)?;
        let context = recognizer.CreateRecoContext()?;
        context.SetNotifyWin32Event()?;
        // Two bits are always set in a list of events.
        let events = 1u64 << SPEI_RECOGNITION.0 | 1 << 30 | 1 << 33;
        context.SetInterest(events, events)?;
        let grammar = context.CreateGrammar(1)?;
        for (at, phrase) in phrases.iter().enumerate() {
            let mut start = SPSTATEHANDLE::default();
            let attributes = (SPRAF_TopLevel.0 | SPRAF_Active.0 | SPRAF_Dynamic.0) as u32;
            grammar.GetRule(PCWSTR::null(), at as u32 + 1, attributes, true, &mut start)?;
            grammar.AddWordTransition(
                start,
                SPSTATEHANDLE::default(),
                &HSTRING::from(phrase.as_str()),
                &HSTRING::from(" "),
                SPWT_LEXICAL,
                1.0,
                std::ptr::null(),
            )?;
        }
        grammar.Commit(0)?;
        for at in 0..phrases.len() {
            grammar.SetRuleIdState(at as u32 + 1, SPRS_ACTIVE)?;
        }
        Ok(Self {
            event: context.GetNotifyEventHandle(),
            context,
            _grammar: grammar,
            _recognizer: recognizer,
        })
    }

    /// Phrases that were heard, and how sure that is, from 0 to 1.
    unsafe fn next(&self, wait: Duration) -> Result<Vec<(usize, f32)>> {
        if WaitForSingleObject(self.event, wait.as_millis() as u32) != WAIT_OBJECT_0 {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        loop {
            let mut event = SPEVENT::default();
            let mut count = 0;
            self.context.GetEvents(1, &mut event, &mut count)?;
            if count == 0 {
                return Ok(found);
            }
            // The lower half is the event, the upper one says what `lParam` is.
            let is_recognition = event._bitfield as u32 & 0xFFFF == SPEI_RECOGNITION.0 as u32;
            if event.lParam.0 == 0 || !is_recognition {
                continue;
            }
            let result = ISpRecoResult::from_raw(event.lParam.0 as *mut _);
            let phrase: *mut SPPHRASE = result.GetPhrase()?;
            if phrase.is_null() {
                continue;
            }
            let rule = (*phrase).Base.Rule;
            CoTaskMemFree(Some(phrase.cast()));
            if let Some(at) = (rule.ulId as usize).checked_sub(1) {
                // The engine gives 0 to 1 here, although nothing promises it.
                let sure = rule.SREngineConfidence.clamp(0.0, 1.0);
                found.push((at, sure));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        core::GUID,
        Win32::{
            Foundation::HGLOBAL,
            Media::{
                Audio::WAVEFORMATEX,
                Speech::{ISpStream, ISpVoice, SpStream, SpVoice},
            },
            System::Com::{StructuredStorage::CreateStreamOnHGlobal, STREAM_SEEK_SET},
        },
    };

    #[test]
    fn asking_for_a_recogniser_does_no_harm() {
        println!("a recogniser is installed: {}", is_supported());
    }

    /// A voice that speaks the language of the recogniser. The usual one may speak another.
    unsafe fn native_voice() -> Result<ISpObjectToken> {
        const VOICES: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices";
        let languages = |token: &ISpObjectToken| -> Result<String> {
            let about = token.OpenKey(&HSTRING::from("Attributes"))?;
            Ok(Text(about.GetStringValue(&HSTRING::from("Language"))?).get())
        };
        let known = languages(&default_token(RECOGNIZERS)?)?;
        for voice in tokens(VOICES)? {
            let own = languages(&voice)?;
            if known
                .split(';')
                .any(|known| own.split(';').any(|own| own == known))
            {
                return Ok(voice);
            }
        }
        Err(windows::Win32::Foundation::ERROR_NOT_FOUND.into())
    }

    /// Lets Windows say something into memory. Nobody hears it.
    unsafe fn spoken(text: &str) -> Result<ISpStream> {
        const WAVE_FORMAT: GUID = GUID::from_u128(0xC31ADBAE_527F_4FF5_A230_F62BB61FF70C);
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 1,
            nSamplesPerSec: 16_000,
            nAvgBytesPerSec: 32_000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
        let memory = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        stream.SetBaseStream(&memory, &WAVE_FORMAT, &format)?;
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
        voice.SetVoice(&native_voice()?)?;
        voice.SetOutput(&stream, false)?;
        // The recogniser needs to hear a quiet room first, as it does with a microphone.
        let hiss = |at: u32| (at.wrapping_mul(2_654_435_761) >> 27) as i16 - 16;
        let room: Vec<u8> = (0..16_000).flat_map(|at| hiss(at).to_le_bytes()).collect();
        memory
            .Write(room.as_ptr().cast(), room.len() as u32, None)
            .ok()?;
        voice.Speak(&HSTRING::from(text), 0, None)?;
        // Some silence, so that the end of the sentence is noticed.
        memory
            .Write([0u8; 32_000].as_ptr().cast(), 32_000, None)
            .ok()?;
        memory.Seek(0, STREAM_SEEK_SET, None)?;
        Ok(stream)
    }

    #[test]
    #[ignore = "needs a voice and a recogniser of the same language"]
    fn a_spoken_phrase_is_told_from_others() {
        let phrases = ["otra cosa", "guarda este momento", "abre la ventana"].map(str::to_owned);
        let hear = |text: &str| {
            with_com(|| unsafe {
                let recognizer = Recognizer::new(&spoken(text)?, &phrases)?;
                let mut heard = Vec::new();
                for _ in 0..20 {
                    heard.extend(recognizer.next(Duration::from_millis(250))?);
                }
                Ok(heard)
            })
            .unwrap()
        };
        let heard = hear("guarda este momento");
        println!("{heard:?}");
        assert!(heard
            .iter()
            .any(|(phrase, sure)| *phrase == 1 && *sure > 0.5));
        let chatter = hear("mañana vamos a comer pizza con mis amigos");
        println!("{chatter:?}");
        assert!(chatter.iter().all(|(_, sure)| *sure < 0.5));
    }
}
