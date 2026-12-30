//! The voices that come with Windows. They read Thai, which the Piper voice can't.
use anyhow::{anyhow, ensure, Result};
use windows::core::HSTRING;
use windows::Media::SpeechSynthesis::{SpeechAppendedSilence, SpeechSynthesizer, VoiceInformation};
use windows::Storage::Streams::DataReader;

const RATE: usize = 16_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpokenLanguage {
    Thai,
    English,
    /// Whatever language Windows is set to.
    Default,
}

pub struct WindowsVoices {
    synthesizer: SpeechSynthesizer,
    thai: Option<VoiceInformation>,
    english: Option<VoiceInformation>,
}

impl WindowsVoices {
    pub fn installed() -> Result<Self> {
        let all: Vec<VoiceInformation> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
        let speaks = |v: &VoiceInformation, language: &str| v.Language().is_ok_and(|l| l.to_string().to_ascii_lowercase().starts_with(language));
        let thai = all.iter().find(|v| speaks(v, "th")).cloned();
        // English words in a Thai sentence need a voice much like the Thai one. Mark is as high as Pattara,
        // and David far lower.
        let gender = thai.as_ref().and_then(|v| v.Gender().ok());
        let english = all.iter().filter(|v| speaks(v, "en")).rev()
            .max_by_key(|v| (gender.is_some() && v.Gender().ok() == gender, name(v).ends_with("Mark"), speaks(v, "en-us"))).cloned();
        let synthesizer = SpeechSynthesizer::new()?;
        // Windows adds almost a second after every piece. What is left is cut off in `trimmed`.
        let _ = synthesizer.Options().and_then(|o| o.SetAppendedSilence(SpeechAppendedSilence::Min));
        Ok(Self { synthesizer, thai, english })
    }

    /// What the voice is called, such as "Pattara". `None` if Windows has none for that language.
    pub fn name(&self, language: SpokenLanguage) -> Option<String> {
        self.voice(language).as_ref().map(name)
    }

    fn voice(&self, language: SpokenLanguage) -> Option<VoiceInformation> {
        match language {
            SpokenLanguage::Thai => self.thai.clone(),
            SpokenLanguage::English => self.english.clone(),
            SpokenLanguage::Default => SpeechSynthesizer::DefaultVoice().ok(),
        }
    }

    /// 16 kHz mono sound without the silence around it. This takes about 10 ms, and 0.1 s the first time.
    pub fn read(&self, text: &str, language: SpokenLanguage) -> Result<Vec<i16>> {
        let voice = self.voice(language).ok_or_else(|| anyhow!("Windows has no voice for {language:?}"))?;
        self.synthesizer.SetVoice(&voice)?;
        let stream = self.synthesizer.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.get()?;
        let size = u32::try_from(stream.Size()?)?;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        let mut wav = vec![0; reader.LoadAsync(size)?.get()? as usize];
        reader.ReadBytes(&mut wav)?;
        Ok(trimmed(samples(&wav)?))
    }
}

fn name(voice: &VoiceInformation) -> String {
    let name = voice.DisplayName().map(|n| n.to_string()).unwrap_or_default();
    name.trim_start_matches("Microsoft ").to_owned()
}

/// The 16-bit samples of a WAV file as one channel at 16 kHz.
fn samples(wav: &[u8]) -> Result<Vec<i16>> {
    ensure!(wav.len() > 12 && &wav[..4] == b"RIFF" && &wav[8..12] == b"WAVE", "not a WAV file");
    let number = |b: &[u8], at: usize| usize::from(u16::from_le_bytes([b[at], b[at + 1]]));
    let (mut rest, mut channels, mut rate) = (&wav[12..], 1, RATE);
    while rest.len() >= 8 {
        let (kind, size) = (&rest[..4], number(rest, 4) | number(rest, 6) << 16);
        let body = &rest[8..rest.len().min(8 + size)];
        if kind == b"fmt " && body.len() >= 16 {
            (channels, rate) = (number(body, 2), number(body, 4) | number(body, 6) << 16);
            ensure!(number(body, 14) == 16 && channels > 0 && rate > 0, "unknown sound format");
        } else if kind == b"data" {
            let first: Vec<i16> = body.chunks_exact(2 * channels).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
            return Ok(if rate == RATE { first } else { resampled(&first, rate) });
        }
        rest = &rest[(8 + size + size % 2).min(rest.len())..];
    }
    Err(anyhow!("no sound in the WAV file"))
}

fn resampled(from: &[i16], rate: usize) -> Vec<i16> {
    let Some(last) = from.len().checked_sub(1) else { return Vec::new() };
    (0..from.len() * RATE / rate).map(|i| {
        let at = i as f32 * rate as f32 / RATE as f32;
        let (left, right) = (from[(at as usize).min(last)], from[(at as usize + 1).min(last)]);
        (f32::from(left) + (f32::from(right) - f32::from(left)) * at.fract()) as i16
    }).collect()
}

fn trimmed(mut sound: Vec<i16>) -> Vec<i16> {
    const STEP: usize = RATE / 100;
    let loud = |s: &[i16]| s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() > 131f64.powi(2) * s.len() as f64;
    let Some(first) = sound.chunks(STEP).position(loud) else { return Vec::new() };
    let last = sound.chunks(STEP).rposition(loud).unwrap_or(first);
    sound.truncate((last + 3) * STEP);
    sound.drain(..first.saturating_sub(1) * STEP);
    sound
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(channels: u16, rate: u32, sound: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend([0; 4]);
        out.extend([0, 0, 16, 0]);
        out.extend(b"LIST\x03\0\0\0abc\0data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn sound_comes_out_of_wav_files_of_any_rate() {
        assert_eq!(samples(&wav(1, 16_000, &[1, -2, 3])).unwrap(), [1, -2, 3]);
        assert_eq!(samples(&wav(2, 16_000, &[1, 9, 2, 9])).unwrap(), [1, 2]);
        assert_eq!(samples(&wav(1, 32_000, &[0, 10, 20, 30])).unwrap(), [0, 20]);
        assert_eq!(samples(&wav(1, 8_000, &[0, 10])).unwrap(), [0, 5, 10, 10]);
        assert!(samples(b"RIFF").is_err() && samples(&wav(1, 16_000, &[])).unwrap().is_empty());
    }

    #[test]
    fn silence_around_a_word_is_cut_and_the_word_stays_whole() {
        let sound = [vec![0; 1600], vec![4000; 800], vec![0; 12_000]].concat();
        let cut = trimmed(sound);
        assert_eq!(cut.len(), 160 + 800 + 320);
        assert_eq!(cut.iter().filter(|s| **s == 4000).count(), 800);
        assert!(trimmed(vec![0; 5000]).is_empty() && trimmed(Vec::new()).is_empty());
    }

    #[test]
    #[ignore = "needs a Windows with a Thai and an English voice"]
    fn windows_reads_thai_and_english() {
        let voices = WindowsVoices::installed().unwrap();
        for (text, language) in [("สวัสดีครับ", SpokenLanguage::Thai), ("Settings", SpokenLanguage::English), ("กดปุ่มนี้", SpokenLanguage::Thai)] {
            let start = std::time::Instant::now();
            let sound = voices.read(text, language).unwrap();
            println!("{:?} reads {text:?} in {:?}: {:.2} s", voices.name(language), start.elapsed(), sound.len() as f32 / RATE as f32);
            assert!(sound.len() > RATE / 4 && sound.iter().any(|s| s.unsigned_abs() > 2000));
        }
    }
}
